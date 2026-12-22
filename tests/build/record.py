#!/usr/bin/env python3
"""Records what Bazel writes when `rattleify build` builds `sample/` with Rattle.

It needs what the build needs: x86-64 Linux, Bazel, and a checkout of anthropics/rattle
with its compiler built. `tests/build.rs` plays the recordings back through the fake
Bazel beside this file, so the tests need none of that.

    python3 tests/build/record.py --rattle ~/rattle/rattle --rattleify target/release/rattleify

It builds the sample five times, and takes out before each run the crate that stopped
the run before it:

    refused     all six crates. Rattle refuses `counter`, so the first pass stops the build.
    untestable  without `counter`. Every crate compiles, but Rattle refuses the tests of `checks`.
    unproved    without `checks`. Everything compiles, and the proof of `raw` fails.
    failing     without `raw`. Everything is proved, and a test of `wrong` fails.
    clean       without `wrong`. Nothing is wrong.

For each run it keeps, in `recorded/NAME/`: what `bazel query` listed, the events of each
pass, what a failed step or a test printed, and the report that `rattleify build` made
of it all, as JSON and as text. The lists and the events are cut down to what rattleify
reads, and the folders of the machine are taken out of them.
"""

import argparse
import atexit
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRATES = ["good", "app", "raw", "checks", "counter", "wrong"]
# Each run, and the crate that is taken out before it.
RUNS = [("refused", None), ("untestable", "counter"), ("unproved", "checks"), ("failing", "raw"), ("clean", "wrong")]
# The attributes of a rule that rattleify reads.
ATTRIBUTES = ("generator_function", "generator_name", "proved", "tags", "crate")
HEADINGS = ("Without proofs (", "With proofs (", "The whole build, which proves nothing (", "Tests (")


def fail(message):
    print(f"record.py: {message}", file=sys.stderr)
    sys.exit(2)


def run(command, cwd, check=True):
    done = subprocess.run([str(word) for word in command], cwd=cwd, capture_output=True, text=True)
    if check and done.returncode != 0:
        fail(f"`{' '.join(str(word) for word in command)}` failed:\n{done.stderr[-3000:]}")
    return done


def write_workspace(module, crates):
    members = ", ".join(f'"{name}"' for name in crates)
    (module / "Cargo.toml").write_text(f'[workspace]\nmembers = [{members}]\nresolver = "3"\n', encoding="utf-8")


def cut_query(text):
    """The rules that Bazel listed, with only what rattleify reads of each."""
    lines = []
    for line in text.splitlines():
        rule = json.loads(line).get("rule")
        if not rule:
            continue
        attributes = []
        for attribute in rule["attribute"]:
            if attribute["name"] in ATTRIBUTES:
                kept = {"name": attribute["name"], "type": attribute["type"]}
                for key in ("stringValue", "booleanValue", "stringListValue"):
                    if key in attribute:
                        kept[key] = attribute[key]
                attributes.append(kept)
        small = {"name": rule["name"], "ruleClass": rule["ruleClass"], "attribute": attributes}
        lines.append(json.dumps({"type": "RULE", "rule": small}))
    return "\n".join(lines) + "\n"


def kept_name(name, uri):
    """The name that `rattleify build --keep-events` gives the file that an event names."""
    return f"{name}-{'-'.join(Path(uri.removeprefix('file://')).parts[-2:])}"


def cut_events(name, kept, out, clean):
    """One pass's events, with only the ones that rattleify reads, and only what it reads of each."""
    lines = []

    def output_of(stream):
        file = kept_name(name, stream["uri"])
        if not (kept / file).is_file():
            return None
        (out / file).write_text(clean((kept / file).read_text(encoding="utf-8")), encoding="utf-8")
        return {"name": stream["name"], "uri": f"file://@RECORDED@/{file}"}

    for line in (kept / f"{name}.json").read_text(encoding="utf-8").splitlines():
        event = json.loads(line)
        ((kind, key),) = event["id"].items()
        if kind == "targetCompleted":
            small = {"id": {kind: {"label": key["label"]}}}
            if event.get("completed", {}).get("success"):
                small["completed"] = {"success": True}
            elif "completed" in event:
                small["completed"] = {"failureDetail": {"message": "a step of it failed"}}
            else:
                small["aborted"] = {"reason": event.get("aborted", {}).get("reason", "UNKNOWN")}
        elif kind == "actionCompleted":
            action = event["action"]
            if action.get("success"):
                continue
            small_action = {"exitCode": action.get("exitCode"), "label": action.get("label"), "type": action.get("type")}
            for stream in ("stderr", "stdout"):
                if "uri" in action.get(stream, {}):
                    said = output_of(action[stream])
                    if said:
                        small_action[stream] = said
            small = {"id": {kind: {"label": key.get("label")}}, "action": small_action}
        elif kind == "testSummary":
            summary = event["testSummary"]
            small = {
                "id": {kind: {"label": key["label"]}},
                "testSummary": {"overallStatus": summary.get("overallStatus"), "totalRunCount": summary.get("totalRunCount")},
            }
        elif kind == "testResult":
            outputs = [output_of(one) for one in event["testResult"].get("testActionOutput", []) if one["name"] == "test.log"]
            small = {
                "id": {kind: {"label": key["label"], "run": key.get("run"), "shard": key.get("shard"), "attempt": key.get("attempt")}},
                "testResult": {"status": event["testResult"].get("status"), "testActionOutput": [one for one in outputs if one]},
            }
        elif kind == "progress" and "ERROR:" in event["progress"].get("stderr", ""):
            small = {"id": {kind: {}}, "progress": {"stderr": clean(event["progress"]["stderr"])}}
        else:
            continue
        lines.append(json.dumps(small))
    return "\n".join(lines) + "\n"


def plain_report(report):
    """A report without what differs from one machine or one run to the next."""
    report["module_root"] = "/module"
    for one in report["passes"]:
        one["command"] = ""
        one["seconds"] = 0
    return report


def plain_text(text, module, version):
    text = text.replace(str(module), "/module").replace(f"rattleify {version}", "rattleify VERSION", 1)
    lines = text.splitlines()
    for at, line in enumerate(lines):
        if line.startswith(HEADINGS):
            lines[at] = re.sub(r" \((\d+ min )?\d+ s\)$", "", line)
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rattle", required=True, type=Path, help="the `rattle/` folder of a checkout of anthropics/rattle")
    parser.add_argument("--rattleify", default="rattleify", help="the rattleify to record [default: the one on PATH]")
    parser.add_argument("--bazel", default="bazel", help="the Bazel to run")
    parser.add_argument("--work", type=Path, default=HERE / "work", help="where the sample is built")
    parser.add_argument("--module", type=Path, help="the folder to build the sample in, which is emptied first [default: WORK/module]")
    parser.add_argument("--out", type=Path, default=HERE / "recorded", help="where the recordings go")
    parser.add_argument("--jobs", type=int, default=8)
    options = parser.parse_args()
    if not (options.rattle / "bazel" / "rules.bzl").is_file():
        fail(f"{options.rattle} isn't the `rattle/` folder of a checkout of anthropics/rattle")
    rattleify = shutil.which(options.rattleify) or fail(f"no `{options.rattleify}`")
    rattleify = Path(rattleify).resolve()

    module = (options.module or options.work / "module").resolve()
    kept_root = (options.work / "kept").resolve()
    for folder in (module, kept_root, options.out):
        shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(HERE / "sample", module)
    crates = list(CRATES)
    write_workspace(module, crates)
    run([rattleify, "init", ".", "--rattle", options.rattle.resolve()], module)
    # Bazel leaves a server running. Stop it however this ends.
    atexit.register(lambda: run([options.bazel, "shutdown"], module, check=False))

    def clean(text):
        """Text without the names of this machine's folders."""
        text = text.replace(str(module), "/module")
        return re.sub(r"(?<![\w.+-])/[^\s:'\"]*/(external|execroot)/", r"/bazel/\1/", text)

    build = [rattleify, "build", ".", "--bazel", options.bazel]
    for name, removed in RUNS:
        if removed:
            shutil.rmtree(module / removed)
            crates.remove(removed)
            write_workspace(module, crates)
        out, kept = options.out / name, kept_root / name
        out.mkdir(parents=True)
        print(f"{name}: {', '.join(crates)}", file=sys.stderr)

        listed = run([options.bazel, "query", "//...", "--output=streamed_jsonproto"], module)
        (out / "query.jsonl").write_text(cut_query(listed.stdout), encoding="utf-8")

        as_json = run([*build, "--json", "--keep-events", kept, "--", f"--jobs={options.jobs}"], module, check=False)
        if as_json.returncode not in (0, 1):
            fail(f"`rattleify build` couldn't run:\n{as_json.stderr[-3000:]}")
        report = json.loads(as_json.stdout)
        for one in report["passes"]:
            (out / f"{one['name']}.json").write_text(cut_events(one["name"], kept, out, clean), encoding="utf-8")
            (out / f"{one['name']}.exit").write_text(f"{one['exit_code']}\n", encoding="utf-8")
        (out / "report.json").write_text(json.dumps(plain_report(report), indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
        (out / "report.exit").write_text(f"{as_json.returncode}\n", encoding="utf-8")

        # Everything is built by now, so this run only prints.
        as_text = run([*build, "--", f"--jobs={options.jobs}"], module, check=False)
        if as_text.returncode != as_json.returncode:
            fail(f"{name}: the second run exited with {as_text.returncode}, and the first with {as_json.returncode}")
        (out / "report.txt").write_text(plain_text(as_text.stdout, module, report["rattleify"]), encoding="utf-8")
        print(f"  exit {as_json.returncode}, passes: {', '.join(one['name'] for one in report['passes'])}", file=sys.stderr)

    # `init` wrote the version of Bazel that Rattle names, and Bazelisk runs that one.
    version = (module / ".bazelversion").read_text(encoding="utf-8").strip()
    about = {"rattleify": report["rattleify"], "rattle_commit": report["rattle_commit"], "bazel": version}
    (options.out / "about.json").write_text(json.dumps(about, indent=1) + "\n", encoding="utf-8")

    # Nothing of this machine may be left in what goes into the repository.
    private = [str(Path.home()), str(options.work.resolve()), str(module)]
    for file in sorted(options.out.rglob("*")):
        if file.is_file() and any(word in file.read_text(encoding="utf-8") for word in private):
            fail(f"{file} names a folder of this machine")
    print(f"recorded {len(RUNS)} runs in {options.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
