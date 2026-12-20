---
name: rattleify
description: Check whether a Rust crate can be built with Rattle, Anthropic's verified Rust-like language, find what stops it, and write its Bazel build files, with the `rattleify` command-line tool. Use when asked to port, move or convert a Rust crate to Rattle, to judge how ready a crate or its dependencies are for Rattle, to set up a Rattle build for a crate, or to take a port that Rust Anything made from another language (TypeScript, Python, Go, C and others) on to Rattle.
---

# rattleify

`rattleify` reads a Rust crate and reports what Rattle refuses, what runs differently and what its build needs. It also writes the crate's Bazel files. It reads source only: it runs no code and needs no Rattle, Bazel or Linux. It is unofficial.

Check that it is installed with `rattleify --version`. If it isn't:

```sh
cargo install --git https://github.com/mountainment/Rattleify rattleify
```

## The steps

1. **Scan.** `rattleify scan <folder> --json`, where the folder has a `Cargo.toml` (a package or a workspace).
2. **Read the verdict** of each entry in `crates`, and the exit code.
3. **Fix the blockers.** For each rule in the findings, `rattleify rules <ID>` gives the reason, the fix and a link to Rattle's docs. Change the code, then scan again. Repeat until the exit code is 0.
4. **Scan the dependencies.** `rattleify scan <folder> --deps --json`. A blocked dependency stops the crate just as its own code would.
5. **Write the build files.** `rattleify init <folder> --dry-run` shows them. Without `--dry-run` it writes them.
6. **Build**, on x86-64 Linux with Rattle and Bazel, in the folder that got `MODULE.bazel`: `bazel build //...`, then `bazel test //...`. Only this step shows that the crate compiles.

## Reading a scan

| Exit code | Meaning |
|---|---|
| 0 | No crate is blocked. With `--deps`, no dependency is either. |
| 1 | A crate is blocked, or with `--deps` a dependency is. |
| 2 | The scan couldn't run. The reason is on standard error. |

| `verdict` | Meaning |
|---|---|
| `blocked` | Rattle can't build the crate as it is. |
| `needs-work` | No blocker was found, but there are settings to add, dependencies to bring in or code to review. |
| `no-known-blockers` | Nothing was found. |

Each finding has `rule`, `severity`, `message`, and where it applies `file`, `line` and `column`. Only a finding with `"severity": "blocker"`, `"test_only": false` and no `when` blocks the crate:

- `test_only: true` means that it is in test code.
- `when` names a condition, such as a feature, that it depends on.

The other severities are `behavior` (builds, but runs differently than under rustc), `proof` (needs proof work before it can be called safe), `setup` (a setting for the Bazel rule), `review` (a person has to look) and `info`. They don't stop a build. Report them, and change code for them only if the user asks.

Each crate also has its `dependencies`, each with a note on how Rattle can get it. A crate with a dependency is `needs-work` at best, even with no findings, because every dependency has to be brought in by hand.

The JSON always lists every place. The text form (without `--json`) shows five per rule unless you add `--all`. A package named `my-crate` is reported as `my_crate`.

## Dependencies

`--deps` needs Cargo and a `Cargo.lock`. If the folder has no lock file, run `cargo generate-lockfile` first. Cargo downloads what it doesn't have yet.

The report gets a `dependency_tree`, with `blocked`, `needs_work` and `no_known_blockers` counts and a list of `crates`. Each one has:

- `name`, `version` and `source` (`registry`, `git` or `path`)
- `verdict`, and its `blockers`: each `rule`, the number of `places` and the `first` place
- `needed_by`: the chain of crates from the scanned one down to the one that asks for it
- `path`: the folder with its source, which `rattleify scan <path>` takes for the full report

It covers what a build for x86-64 Linux needs. It leaves out what only tests or build scripts need, and it doesn't look below a procedural macro. Rattle has no package manager, so each remaining dependency has to be brought into the repository as a Rattle crate or kept in Rust behind an `extern "Rust"` block.

## Writing the build files

```sh
rattleify init <folder> --dry-run                     # show the files, write nothing
rattleify init <folder> --rattle <checkout-of-rattle> # write them
rattleify init <folder> --unproved                    # a first build that skips the proofs
rattleify init <folder> --features a,b                # features besides Cargo's defaults
rattleify init <folder> --replace <file>              # write one file again, keep the rest
```

`init` writes `MODULE.bazel`, `.bazelversion` and `.bazelrc` where the workspace starts, adds lines to `.gitignore`, and writes a `BUILD.bazel` beside each `Cargo.toml`. It ends with a "Left for you" list, which is `notes` in the JSON: do what it says.

`--rattle` names the `rattle/` folder of a checkout of anthropics/rattle. Without it, the files look for Rattle at `../rattle/rattle`, beside the module. If a `MODULE.bazel` that was written by hand is kept, the other files take Rattle's folder from it.

- A file that is already there with other contents is kept. Use `--replace <file>` for the one file you mean. Don't use `--force` unless the user asks, since it replaces every file, hand edits included.
- `init` exits with 0 even for a crate that a scan finds blocked. Its build fails until the scan is clean.
- `--json` lists each file with what was done: `wrote`, `replaced`, `extended`, `kept` or `unchanged`, or with `--dry-run` `would-write`, `would-replace` and `would-extend`.

## A port made with Rust Anything

Rust Anything ports a program from another language to a Rust crate with two halves: the logic in `src/port.rs`, and bindings in `src/lib.rs` that tie it to the original language. rattleify sees such a crate by its `src/port.rs` and its `rust-anything.json`, and works on the logic alone, since the bindings need macros or foreign code that Rattle refuses.

- **In a scan**, the crate has a `port` object, and its `verdict` and the exit code are the logic's. Each finding has a `part`: `logic` or `bindings`. Fix only the ones in the logic. `port.bindings` is the verdict on the rest, which stays with Cargo.
- **R701** (blocker): the logic uses a function, a static or a type with code of its own that `src/lib.rs` defines. Move it into a module of its own that both halves use. A plain type there (a struct, enum, alias or constant with built-in derives and no `impl`) is no finding: it is listed in `port.shared_types`, and `init` repeats it in the logic's root.
- **R702** (setup): the logic names an outside crate. Rattle has to build that crate too, or the logic has to do without it.
- **R703** (review): the logic names `serde_json` or `serde`. `init` writes a stand-in for each into `rattle_stand_ins/` in the module: a small crate of the same name with the part that ports use (`Value`, `Map`, `json!`, `from_str`, `to_string`), and no derives. Tell the user that it isn't the real crate. If the build fails inside the logic on something that the stand-in lacks, change the logic, not the stand-in: `init` writes those folders again on each run.
- **`init` writes two more files** into the port's `src/`: `rattle_port.rs`, the root of the logic's crate, and `rattle_replay.rs`, the recording in `cases.jsonl` as tests. `bazel test //...` then checks Rattle's build against the original program. Don't edit either file: run `init` again after `src/lib.rs` or the recording changes.
- **`port.recording`** says how many cases are `replayed` and why the others are `skipped`. Tell the user the two numbers. A replay that passes covers only the cases it has.
- **A replay that fails** names the line of `cases.jsonl`. Run the same tests under rustc before blaming Rattle: `rustc --edition <edition> --test src/rattle_port.rs`, with `--extern serde_json=<an rlib of the stand-in>` if the logic uses it. If rustc fails too, the port, the recording or the stand-in is at fault. If only Rattle fails, look for overflow, which panics under Rattle.
- **`rattleify init <folder> --join <file.c>`**, for a port of C only, also builds the whole port without proofs and joins it under that C program: `bazel run //:<file>` runs it. It writes `src/rattle_allocator.rs`, a small crate that gives the joined port Rattle's heap as its allocator. No verdict covers a joined program, and none of it is proved.
- **`--whole`** treats the port as any other crate.
- **Before the port is written**, `rattleify port-rules --commands <repo>` prints `rust-anything rules` commands. Show them to the user, and run them only if the user agrees: they add rules that keep every later port's logic inside what Rattle builds.

## What to tell the user

- **A clean scan isn't a build.** rattleify reads syntax and knows no types, so a crate with no findings can still fail to compile in Rattle. Say "no known blockers", not "ready" or "compatible".
- **Nothing is proved by scanning or by `init`.** Only a Rattle build with proofs shows memory safety, and a build with `--unproved` guarantees nothing.
- **Rattle changes how some code runs.** Integer overflow always panics, and a panic ends the process at once with no unwinding. Mention this when the crate relies on wrapping arithmetic or on `catch_unwind`.
- **Rattle is a research preview** that Anthropic doesn't maintain. It runs only on x86-64 Linux.
