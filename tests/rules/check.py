#!/usr/bin/env python3
"""Builds the crates of cases.toml with Rattle, and compares with what each rule says.

    python3 tests/rules/check.py --rattle ~/rattle/rattle --rattleify target/release/rattleify

It needs x86-64 Linux, a compiler in RATTLE/build/rattle, and Bazelisk as `bazel`.
With --no-build it stops after the scan and `rattleify init`, which run on any system.

For each case it checks three things:

  scan    `rattleify scan` reports the case's rule, or for a control doesn't
  build   Rattle builds or refuses the crate, as the rule says
  run     the program of a "bin" case prints what the rule says

It exits with 0 if Rattle agrees with every rule, 1 if not, and 2 if it couldn't run.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUILDS = ("plain", "bare", "init", "proved")
STD = "@rattle//library/std"
# The steps of Rattle's rules, in the order that a build runs them.
STEPS = ("interface", "bodies", "mir", "object", "shims", "test-list", "build", "imports", "link",
         "contracts", "typing", "theorem", "verdict")
PLACE = re.compile(r"^\s*--> (.+?):(\d+):(\d+)$")


def fail(message):
    print(f"check.py: {message}", file=sys.stderr)
    sys.exit(2)


def run(command, cwd=None, env=None, timeout=None):
    return subprocess.run(
        [str(word) for word in command],
        cwd=cwd,
        env=env,
        timeout=timeout,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        errors="replace",
    )


def crate_of(case):
    return case.get("crate", case["name"])


def root_of(case):
    return case.get("root", "src/main.rs" if case.get("kind") == "bin" else "src/lib.rs")


def write_sources(case, folder):
    """The crate's own files, without a manifest or a rule."""
    files = {root_of(case): case["src"].lstrip("\n")} | case.get("files", {})
    for path, text in files.items():
        target = folder / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8", newline="\n")


def write_cargo_workspace(cases, folder):
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    (folder / "Cargo.toml").write_text(
        '[workspace]\nresolver = "2"\nmembers = ["c/*"]\n', encoding="utf-8", newline="\n"
    )
    for case in cases:
        crate = folder / "c" / case["name"]
        write_sources(case, crate)
        manifest = (
            "[package]\n"
            f'name = "{crate_of(case)}"\n'
            'version = "0.1.0"\n'
            f'edition = "{case.get("edition", "2024")}"\n'
            "publish = false\n" + case.get("cargo", "")
        )
        (crate / "Cargo.toml").write_text(manifest, encoding="utf-8", newline="\n")


def scan(rattleify, workspace):
    """What the scan reports for each case, by the case's name: the rules, and each finding with its place."""
    done = run([rattleify, "scan", workspace, "--json"])
    if done.returncode not in (0, 1):
        fail(f"`rattleify scan` failed:\n{done.stderr}")
    found, placed = {}, {}
    for crate in json.loads(done.stdout)["crates"]:
        name = Path(crate["path"].replace("\\", "/")).name
        found[name] = sorted({finding["rule"] for finding in crate["findings"]})
        placed[name] = [
            {"rule": finding["rule"], "file": (finding.get("file") or "").replace("\\", "/") or None, "line": finding.get("line")}
            | ({"within": finding["within"]} if finding.get("within") else {})
            for finding in crate["findings"]
        ]
    return found, placed


def init_rules(rattleify, workspace, rattle, proved):
    """The BUILD.bazel that `rattleify init` would write for each case."""
    command = [rattleify, "init", workspace, "--rattle", rattle, "--dry-run", "--json"]
    if not proved:
        command.append("--unproved")
    done = run(command)
    if done.returncode != 0:
        fail(f"`rattleify init` failed:\n{done.stderr}")
    rules = {}
    for file in json.loads(done.stdout)["files"]:
        path = Path(file["path"].replace("\\", "/"))
        if path.name == "BUILD.bazel" and path.parent.parent.name == "c":
            rules[path.parent.name] = file["content"]
    return rules


def bare_rule(case, proved):
    """A rule with nothing but the crate's name and `std`."""
    kind = "rattle_binary" if case.get("kind") == "bin" else "rattle_library"
    return (
        f'load("@rattle//bazel:rules.bzl", "{kind}")\n\n'
        f"{kind}(\n"
        f'    name = "{crate_of(case)}",\n'
        + ("" if proved else "    proved = False,\n")
        + f'    deps = ["{STD}"],\n'
        ")\n"
    )


def write_module(cases, rules, folder, rattle):
    """One Bazel module with a package for each build of each case."""
    folder.mkdir(parents=True, exist_ok=True)
    for build in BUILDS:
        if (folder / build).exists():
            shutil.rmtree(folder / build)
    (folder / "MODULE.bazel").write_text(
        'bazel_dep(name = "rattle")\n'
        f'local_path_override(module_name = "rattle", path = "{rattle.as_posix()}")\n',
        encoding="utf-8",
        newline="\n",
    )
    version = rattle / ".bazelversion"
    if version.is_file():
        shutil.copyfile(version, folder / ".bazelversion")
    for case in cases:
        for build in BUILDS:
            if build not in case:
                continue
            package = folder / build / case["name"]
            write_sources(case, package)
            if build in ("plain", "bare"):
                text = bare_rule(case, proved=build == "bare")
            else:
                text = rules[build].get(case["name"])
            if text is None:
                fail(f"`rattleify init` wrote no rule for {case['name']}")
            (package / "BUILD.bazel").write_text(text, encoding="utf-8", newline="\n")


def bazel(arguments, module, options):
    command = ["bazel"]
    if options.bazel_root:
        command.append(f"--output_user_root={options.bazel_root}")
    command += arguments + ["--color=no", "--curses=no"]
    return run(command, cwd=module, timeout=options.timeout)


def errors_of(output, module):
    """The lines of a failed build that say why: the compiler's, or else a rule's, or else Bazel's."""
    compiler, rule, other = [], [], []
    for line in output.splitlines():
        text = line.strip().replace(f"{module.as_posix()}/", "")
        if text.startswith("error:"):
            compiler.append(text)
        elif text.startswith("Error in fail:"):
            rule.append(text.removeprefix("Error in fail:").strip())
        elif text.startswith("ERROR:") and "Build did NOT complete" not in text:
            other.append(text)
    lines = compiler or rule or other
    return list(dict.fromkeys(lines))[:4]


def places_of(output, module, folder):
    """Each error of a failed build, with the place that Rattle gives for it inside the case's folder."""
    errors = []
    lines = output.splitlines()
    for at, line in enumerate(lines):
        text = line.strip()
        if text.startswith("error: "):
            error = {"message": text.removeprefix("error: ")}
            place = PLACE.match(lines[at + 1]) if at + 1 < len(lines) else None
            if place:
                error["file"] = place[1].removeprefix(f"{folder}/")
                error["line"] = int(place[2])
        elif text.startswith("Error in fail:"):
            error = {"message": text.removeprefix("Error in fail:").strip().replace(f"{module.as_posix()}/", "")}
        else:
            continue
        if error not in errors:
            errors.append(error)
    return errors


def step_of(output):
    """The first of Rattle's steps that failed, or `analysis` if a rule refused the crate before any ran."""
    failed = {name.lower() for name in re.findall(r"error executing Rattle([\w-]+) command", output)}
    for step in STEPS:
        if step in failed:
            return step
    return "analysis" if "Error in fail:" in output else None


def check_build(case, build, module, options):
    target = f"//{build}/{case['name']}:{crate_of(case)}"
    try:
        done = bazel(["build", target, f"--jobs={options.jobs}"], module, options)
    except subprocess.TimeoutExpired:
        return {"check": "build", "build": build, "says": case[build], "agrees": False,
                "got": f"no answer in {options.timeout} seconds", "errors": []}
    output = done.stdout + done.stderr
    (options.work / "logs").mkdir(exist_ok=True)
    (options.work / "logs" / f"{build}-{case['name']}.log").write_text(output, encoding="utf-8")
    got = "builds" if done.returncode == 0 else "refused"
    says = case[build]
    check = {
        "check": "build",
        "build": build,
        "says": says,
        "got": got,
        "agrees": says in (got, "either"),
        "errors": [] if got == "builds" else errors_of(output, module),
    }
    if got == "refused":
        check["step"] = step_of(output)
        check["places"] = places_of(output, module, f"{build}/{case['name']}")
    return check


def check_run(case, spec, module):
    program = module / "bazel-bin" / spec["build"] / case["name"] / crate_of(case)
    arguments = spec.get("args", [])
    problems = []
    outputs = []
    result = None
    for _ in range(spec.get("same_each_time", 1)):
        try:
            result = run([program] + arguments, timeout=30)
        except (OSError, subprocess.TimeoutExpired) as error:
            return {"check": "run", "build": spec["build"], "args": arguments, "agrees": False,
                    "got": f"didn't run: {error}", "says": spec.get("note", "")}
        outputs.append(result.stdout)
    killed = result.returncode < 0
    if "killed" in spec and spec["killed"] != killed:
        problems.append(f"exit status {result.returncode}")
    if "stdout" in spec and result.stdout != spec["stdout"]:
        problems.append(f"printed {result.stdout!r}")
    if "stdout_lacks" in spec and spec["stdout_lacks"] in result.stdout:
        problems.append(f"printed {spec['stdout_lacks']!r}")
    if "stderr_has" in spec and spec["stderr_has"] not in result.stderr:
        problems.append(f"no {spec['stderr_has']!r} on standard error")
    if "stderr_lacks" in spec and spec["stderr_lacks"] in result.stderr:
        problems.append(f"{spec['stderr_lacks']!r} on standard error")
    if len(set(outputs)) > 1:
        problems.append("its output changed from run to run")
    return {
        "check": "run",
        "build": spec["build"],
        "args": arguments,
        "says": spec.get("note", ""),
        "agrees": not problems,
        "got": "; ".join(problems) if problems else "as the rule says",
        "status": result.returncode,
        "stdout": result.stdout[-400:],
        "stderr": result.stderr[-400:],
    }


def check_scan(case, found):
    rule = case.get("rule")
    if rule is None:
        return None
    reported = rule in found.get(case["name"], [])
    wanted = not case.get("control", False)
    return {
        "check": "scan",
        "says": "reports it" if wanted else "doesn't report it",
        "got": "reports it" if reported else "doesn't report it",
        "agrees": reported == wanted,
        "rules": found.get(case["name"], []),
    }


def table(results, heading):
    lines = [f"# {heading}", "", "Written by `tests/rules/check.py --write`. The cases are in `cases.toml`.", ""]
    counts = {"agree": 0, "differ": 0}
    rows = []
    differing = []
    for case in results:
        for check in case["checks"]:
            counts["agree" if check["agrees"] else "differ"] += 1
            what = check["check"]
            if what == "build":
                what = f"{check['build']} build"
            elif what == "run":
                what = "run " + " ".join(check["args"]) if check["args"] else "run"
                what = f"{what.strip()} ({check['build']})"
            mark = "yes" if check["agrees"] else "**no**"
            rows.append(
                f"| {case.get('rule', '')} | `{case['name']}` | {what} | {check['says']} | {check['got']} | {mark} |"
            )
            if not check["agrees"]:
                differing.append((case, check, what))
    lines.append(f"{counts['agree']} checks agree and {counts['differ']} differ.")
    lines.append("")
    if differing:
        lines += ["## Where Rattle differs", ""]
        for case, check, what in differing:
            lines.append(f"- `{case['name']}` ({case.get('rule', 'no rule')}), {what}: the rule says "
                         f"\"{check['says']}\", Rattle: \"{check['got']}\".")
            for error in check.get("errors", []):
                lines.append(f"  - `{error}`")
        lines.append("")
    lines += ["## Every check", "", "| Rule | Case | Check | Rule says | Rattle | Agrees |",
              "|---|---|---|---|---|---|"] + rows + [""]
    lines += ["## Why Rattle refused", ""]
    for case in results:
        for check in case["checks"]:
            if check["check"] == "build" and check["got"] == "refused":
                first = check["errors"][0] if check["errors"] else "(no error line found)"
                lines.append(f"- `{case['name']}`, {check['build']}: `{first}`")
    lines.append("")
    return "\n".join(lines), counts


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rattle", required=True, type=Path, help="the `rattle/` folder of a checkout of anthropics/rattle")
    parser.add_argument("--rattleify", default="rattleify", help="the rattleify to test [default: the one on PATH]")
    parser.add_argument("--work", type=Path, default=HERE / "work", help="where the crates and the module are written")
    parser.add_argument("--bazel-root", help="Bazel's --output_user_root")
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--timeout", type=int, default=3600, help="seconds that one build may take")
    parser.add_argument("--only", help="names of cases, with commas between them")
    parser.add_argument("--no-build", action="store_true", help="stop after the scan and `rattleify init`")
    parser.add_argument("--write", type=Path, help="write the table to this file as Markdown")
    parser.add_argument("--refusals", type=Path, help="write each refusal to this file as JSON, with Rattle's errors and the scan's findings")
    options = parser.parse_args()
    options.work = options.work.resolve()
    rattle = options.rattle.expanduser().resolve()

    with open(HERE / "cases.toml", "rb") as file:
        cases = tomllib.load(file)["case"]
    if options.only:
        names = set(options.only.split(","))
        cases = [case for case in cases if case["name"] in names]
    if not cases:
        fail("no case to check")

    workspace = options.work / "crates"
    write_cargo_workspace(cases, workspace)
    found, placed = scan(options.rattleify, workspace)
    rules = {
        "init": init_rules(options.rattleify, workspace, rattle, proved=False),
        "proved": init_rules(options.rattleify, workspace, rattle, proved=True),
    }
    module = options.work / "module"
    write_module(cases, rules, module, rattle)

    results = []
    for case in cases:
        entry = {key: case[key] for key in ("name", "rule", "note") if key in case}
        entry["checks"] = []
        scanned = check_scan(case, found)
        if scanned:
            entry["checks"].append(scanned)
        built = {}
        if not options.no_build:
            for build in BUILDS:
                if build in case:
                    check = check_build(case, build, module, options)
                    built[build] = check["got"]
                    entry["checks"].append(check)
                    print(f"{case['name']:28} {build:7} {check['got']:8}"
                          f"{'' if check['agrees'] else '   <-- the rule says ' + check['says']}", flush=True)
            for spec in case.get("run", []):
                if built.get(spec["build"]) == "builds":
                    entry["checks"].append(check_run(case, spec, module))
        results.append(entry)

    version = run([options.rattleify, "--version"]).stdout.strip()
    commit = run(["git", "-C", rattle, "rev-parse", "--short=7", "HEAD"]).stdout.strip() or "unknown"
    heading = f"What Rattle at {commit} does with the cases, by {version}"
    if options.no_build:
        heading = f"What the scan of {version} reports for the cases"
    text, counts = table(results, heading)
    (options.work / "results.json").write_text(json.dumps(results, indent=1), encoding="utf-8")
    if options.write:
        options.write.write_text(text, encoding="utf-8", newline="\n")
    if options.refusals:
        # What `rattleify build` has to tie to a rule: Rattle's errors for each case that it refused,
        # beside what the scan found in the same crate. `src/build/tests.rs` reads this.
        refusals = [
            {"case": entry["name"], "rule": entry["rule"], "build": check["build"], "step": check["step"],
             "errors": check["places"], "findings": placed.get(entry["name"], [])}
            for entry in results if "rule" in entry
            for check in entry["checks"] if check["check"] == "build" and check["got"] == "refused"
        ]
        written = json.dumps(refusals, indent=1, ensure_ascii=False) + "\n"
        if str(Path.home()) in written:
            fail("a refusal names a folder of this machine")
        options.refusals.write_text(written, encoding="utf-8", newline="\n")
    print()
    print(text.split("## Every check")[0].strip())
    sys.exit(1 if counts["differ"] else 0)


if __name__ == "__main__":
    main()
