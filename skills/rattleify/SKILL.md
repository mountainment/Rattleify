---
name: rattleify
description: Check whether a Rust crate can be built with Rattle, Anthropic's verified Rust-like language, find what stops it, write its Bazel build files, and build it with Rattle where Rattle is installed, with the `rattleify` command-line tool. Use when asked to port, move or convert a Rust crate to Rattle, to judge how ready a crate or its dependencies are for Rattle, to set up a Rattle build for a crate, to build or prove a crate with Rattle and read what Rattle says of it, to take a port that Rust Anything made from another language on to Rattle, or to bring code in another language (TypeScript, JavaScript, Python, Go, Ruby, Java, Kotlin, C, PHP, C#, PowerShell or Swift) to Rattle, which goes through the skill `rust-anything` first.
---

# rattleify

`rattleify` reads a Rust crate and reports what Rattle refuses, what runs differently and what its build needs. It also writes the crate's Bazel files. For those two it reads source only: it runs no code and needs no Rattle, Bazel or Linux. Its third command, `build`, runs Rattle itself, where Rattle is installed. It is unofficial.

Check that it is installed with `rattleify --version`. If it isn't:

```sh
cargo install --git https://github.com/mountainment/Rattleify rattleify
```

## The steps

These are for a Rust crate. If the code is in another language and the folder has no `Cargo.toml` yet, start at [Code that isn't Rust](#code-that-isnt-rust).

1. **Scan.** `rattleify scan <folder> --json`, where the folder has a `Cargo.toml` (a package or a workspace).
2. **Read the verdict** of each entry in `crates`, and the exit code.
3. **Fix the blockers.** For each rule in the findings, `rattleify rules <ID>` gives the reason, the fix and a link to Rattle's docs. Change the code, then scan again. Repeat until the exit code is 0.
4. **Scan the dependencies.** `rattleify scan <folder> --deps --json`. A blocked dependency stops the crate just as its own code would.
5. **Write the build files.** `rattleify init <folder> --dry-run` shows them. Without `--dry-run` it writes them.
6. **Build**, on x86-64 Linux with Rattle and Bazel: `rattleify build <folder> --json`. Only this step shows that the crate compiles, and only its second pass proves anything. See [Building](#building).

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

A `review` finding can still be where a build stops. rattleify knows no types, so R607 (`as_deref`), R608 (a `?Sized` parameter), R609 (a path to a trait's method), R610 (`.map(ToOwned::to_owned)` and its like) and R611 (`char::try_from`) list every place that Rattle could refuse, and only some of them are refused. Don't change those ahead of a build. When `rattleify build` names one of these rules under an error, that place is one to change.

A scan with no blocker doesn't mean that the crate compiles. On 16 crates that the rules weren't written from, the scan named 23 of the 89 places where Rattle then stopped. Every blocker that it named was real. So fix what the scan lists, and expect the build to show more. Never tell the user that a crate is ready for Rattle from a scan alone.

A finding inside a call of the crate's own macro, such as `cfg_digit!(impl .. {} impl .. {})`, may be in an item that the macro drops on this target. If the build doesn't complain there, leave it.

Each crate also has its `dependencies`, each with a note on how Rattle can get it. A crate with a dependency is `needs-work` at best, even with no findings, because every dependency has to be brought in by hand.

The JSON always lists every place. The text form (without `--json`) shows five per rule unless you add `--all`. A package named `my-crate` is reported as `my_crate`.

## Dependencies

`--deps` needs Cargo and a `Cargo.lock`. If the folder has no lock file, run `cargo generate-lockfile` first. Cargo downloads what it doesn't have yet.

The report gets a `dependency_tree`, with `blocked`, `needs_work` and `no_known_blockers` counts and a list of `crates`. Each one has:

- `name`, `version` and `source` (`registry`, `git` or `path`)
- `verdict`, and its `blockers`: each `rule`, the number of `places` and the `first` place
- `needed_by`: the chain of crates from the scanned one down to the one that asks for it
- `path`: the folder with its source, which `rattleify scan <path>` takes for the full report

It covers what a build for x86-64 Linux needs. It leaves out what only tests or build scripts need, and it doesn't look below a procedural macro. Of [a port](#a-port-made-with-rust-anything) it follows the logic alone. Rattle has no package manager, so each remaining dependency has to be brought into the repository as a Rattle crate or kept in Rust behind an `extern "Rust"` block.

## Writing the build files

```sh
rattleify init <folder> --dry-run                     # show the files, write nothing
rattleify init <folder> --rattle <checkout-of-rattle> # write them
rattleify init <folder> --unproved                    # a first build that skips the proofs
rattleify init <folder> --features a,b                # features besides Cargo's defaults
rattleify init <folder> --replace <file>              # write one file again, keep the rest
```

`init` writes `MODULE.bazel`, `.bazelversion` and `.bazelrc` where the workspace starts, adds lines to `.gitignore`, and writes a `BUILD.bazel` beside each `Cargo.toml`. It ends with a "Left for you" list, which is `notes` in the JSON: do what it says.

`--rattle` names the `rattle/` folder of a checkout of anthropics/rattle. Without it, the files look for Rattle at `../rattle/rattle`, beside the module. `init` writes the files whether or not that folder is there yet, and says so in its notes if it isn't: only the build needs it. If a `MODULE.bazel` that was written by hand is kept, the other files take Rattle's folder from it.

- A file that is already there with other contents is kept. Use `--replace <file>` for the one file you mean. Don't use `--force` unless the user asks, since it replaces every file, hand edits included.
- `init` exits with 0 even for a crate that a scan finds blocked. Its build fails until the scan is clean.
- `--json` lists each file with what was done: `wrote`, `replaced`, `extended`, `kept` or `unchanged`, or with `--dry-run` `would-write`, `would-replace` and `would-extend`.

## Building

```sh
rattleify build <folder> --json              # without proofs, then with them, then the tests
rattleify build <folder> --json --no-proofs  # the first pass alone, which takes seconds
rattleify build <folder> --json -- --jobs=8  # what follows `--` goes to Bazel
```

`build` needs x86-64 Linux, Bazel or Bazelisk on the `PATH` (or `--bazel <program>`), and the checkout of anthropics/rattle that `init` was given, with its compiler built. Don't install any of that unasked: building Rattle takes hours. If the machine lacks it, say so, and stop at step 5. On another system `build` exits with 2 and says where it runs.

It runs Bazel up to three times, and a pass runs only if the one before it found nothing wrong:

1. `compile`: every crate, by itself and with its tests, without proofs. Errors in the code show here.
2. `build`: the module as its rules say, which proves each crate whose rule doesn't say `proved = False`.
3. `test`: the tests, a port's replay among them. This runs the crate's code.

Bazel's own output goes to standard error, and can be long. The JSON on standard output is the result.

| Exit code | Meaning |
|---|---|
| 0 | Every pass that ran found nothing wrong. |
| 1 | A crate failed to compile or to build, a proof failed, or a test failed. |
| 2 | The build couldn't run. The reason is on standard error. |

- **`ok`** is the same answer as the exit code. **`passes`** lists the passes that ran, each with its Bazel `command` and `exit_code`.
- **Each of `crates`** has `label`, `compiled` and `built` (`passed`, `failed`, `not-built` or `not-run`), and `proved`. Only `"proved": true` means that Rattle proved the crate. `"built": "passed"` with `"proved": false` is a crate whose rule says `proved = False`: nothing is proved about it. `tests_compiled` is the state of the crate with its tests: if it says `failed` and `compiled` says `passed`, only the test code is wrong.
- **`errors`** of a crate or a test are Rattle's own, each with `message`, `file` (from the module's folder), `line`, `column` and the full `text`. Where `rule` is set, the error falls under that scan rule, and `rattleify rules <ID>` gives the fix. With no `rule`, go by Rattle's text. `tests_only: true` means that the error is in the code of the tests alone.
- **Each of `tests`** has `state`, the counts `passed` and `failed`, and `failures`: each failed `#[test]` with its `name`, `reason` and `output`.
- **`not-built`** means that the crate waited for another one that failed. Fix the ones that say `failed` first.

Work from the first pass on: fix what stops `compile`, then the proofs, then the tests. Expect rounds: Rattle checks a crate a stage at a time, so a build shows only the errors of the first stage that fails, and the fix uncovers the next batch. A crate of 29,000 lines took 13 rounds, and three crates of 20,000 lines took 11. Build again after each one, and don't report a crate as building before a pass comes back clean. A failed proof of a `.rs` file is usually about `unsafe` code (R401) or foreign code (R402): change the code so that it needs neither, or tell the user that the crate needs proofs by hand, which is their decision. Don't make a proof pass by setting `proved = False` or by running `init --unproved` unless the user asks, and say so if you do.

## Code that isn't Rust

rattleify reads only Rust. Code in TypeScript, JavaScript, Python, Go, Ruby, Java, Kotlin, C, PHP, C#, PowerShell or Swift reaches Rattle in two hops, and the first hop belongs to another skill:

1. **To Rust, with the skill `rust-anything`.** [Rust Anything](https://github.com/erkamyaman/rust-anything) ports one unit at a time, such as one source file, and checks the port against a recording of the original program. Its `bridge` step makes the unit's crate, names it and prints its folder, `<repo>/rust/<name>`.
2. **To Rattle, with this skill.** rattleify takes that crate's logic on, as [the next section](#a-port-made-with-rust-anything) says.

**A unit that is already ported needs only the second hop.** If its crate is there, a folder with a `Cargo.toml` and a `src/port.rs` that is usually under `<repo>/rust/`, go straight to [the next section](#a-port-made-with-rust-anything): scan it and set it up now, whether or not Rust Anything is installed. The other skill is for a unit that isn't ported yet, and for running `gate` again after you change a port's logic.

Don't write the Rust yourself in place of the first hop. A crate that was ported by hand has no recording, so nothing checks it against the original, under rustc or under Rattle.

In your first message about it, tell the user where the two hops end: the port's logic is built by Rattle, and with proofs it is shown memory safe. Its bindings are still built by Cargo, and the original program still calls the port the way Rust Anything set it up.

For each unit that isn't ported yet:

- **Find the other skill.** It is there if your list of skills has one named `rust-anything` and `rust-anything --version` runs. If either is missing, stop and show the user how to get it. Install it only if they agree. It needs a Rust toolchain: if `cargo --version` fails too, say so, and leave it to the user whether Rust gets installed:

  ```sh
  cargo install rust-anything
  rust-anything setup     # registers its MCP server, and copies its skill for the agents it finds
  ```

  For Claude Code it is also a plugin: `claude plugin marketplace add erkamyaman/rust-anything`, then `claude plugin install rust-anything@rust-anything`. If the skill still isn't in your list, read its `SKILL.md` where `setup` copied it, which for Claude Code is `~/.claude/skills/rust-anything/`.
- **Add the port rules first.** `rattleify port-rules --commands <repo>` prints a `rust-anything rules <repo> --add ..` command for each rule. `<repo>` is the root of the original program's repository, the folder that has or gets `rust/`. Printing them needs only rattleify. Show them to the user, and run them if they agree, once Rust Anything is installed. They go into `rust/RULES.md`, which the other skill reads before it writes any code, so the port comes out inside what Rattle builds.
- **Hand over.** Load the skill `rust-anything` and follow it as it stands: its plan, the user's approval of that plan, `bridge`, `record`, the port, `gate`. Nothing here replaces one of its steps or loosens one of its verdicts.
- **Where the two disagree, ask.** Rust Anything may plan an outside crate for a unit, and it limits how long a port may be. Rattle takes no outside crate in the logic but `serde_json` and `serde`. The user decides: write that part with `std`, or leave the unit in Rust.
- **Come back when `gate` passes** for the unit. Then `rattleify scan <repo>/rust/<name> --json`, and go on as the next section says.
- **Take one unit through both hops** before you start the next.

Ports from TypeScript, C, Go, Ruby, Java, PHP, C# and Python have been through the second hop, on Rust Anything's own examples. Nothing from JavaScript, Kotlin, PowerShell or Swift has been tried.

## A port made with Rust Anything

Rust Anything ports a program from another language to a Rust crate with two halves: the logic in `src/port.rs`, and bindings in `src/lib.rs` that tie it to the original language. rattleify sees such a crate by its `src/port.rs`, together with a `rust-anything.json` beside `Cargo.toml` or a description in `Cargo.toml` that names rust-anything. If the scan's JSON has a `port` object for the crate, it was seen. rattleify works on the logic alone, since the bindings need macros or foreign code that Rattle refuses.

- **In a scan**, the crate has a `port` object, and its `verdict` and the exit code are the logic's. Each finding has a `part`: `logic` or `bindings`. Fix only the ones in the logic. `port.bindings` is the verdict on the rest, which stays with Cargo: blockers there don't count against the port, and aren't yours to fix.
- **`--deps` follows a port from its logic.** It reads only the crates in `port.outside_crates` and what they need in turn. What only the bindings use, such as `napi` or `pyo3`, and what has a stand-in are listed in `dependency_tree.left_out`, each with its `port` and `why` (`bindings-only` or `stand-in`). They aren't scanned and don't count.
- **After every change to the logic, run Rust Anything's gate again**: `rust-anything gate <repo>/rust/<name>`, with the crate's folder. A fix for Rattle can change what the port does. If Rust Anything isn't installed, say that the changed port is unchecked, and how to get it.
- **R701** (blocker): the logic uses a function, a static or a type with code of its own that `src/lib.rs` defines. Move it into a module of its own that both halves use. A plain type there (a struct, enum, alias or constant with built-in derives and no `impl`) is no finding: it is listed in `port.shared_types`, and `init` repeats it in the logic's root.
- **R702** (setup): the logic names an outside crate. Rattle has to build that crate too, or the logic has to do without it.
- **R703** (review): the logic names `serde_json` or `serde`. `init` writes a stand-in for each into `rattle_stand_ins/` in the module: a small crate of the same name with the part that ports use (`Value`, `Map`, `json!`, `from_str`, `to_string`), and no derives. Tell the user that it isn't the real crate. If the build fails inside the logic on something that the stand-in lacks, change the logic, not the stand-in: `init` writes those folders again on each run.
- **`init` writes two more files** into the port's `src/`: `rattle_port.rs`, the root of the logic's crate, and `rattle_replay.rs`, the recording in `cases.jsonl` as tests. `rattleify build` then checks Rattle's build against the original program, in its third pass. Those tests are run, not proved. The logic itself is built with proofs unless you pass `--unproved`. Don't edit either file: run `init` again after `src/lib.rs` or the recording changes.
- **`port.recording`** says how many cases are `replayed` and why the others are `skipped`. Tell the user the two numbers. A replay that passes covers only the cases it has.
- **A replay that fails** names the line of `cases.jsonl`. Run the same tests under rustc before blaming Rattle: `rustc --edition <edition> --test src/rattle_port.rs`, with `--extern serde_json=<an rlib of the stand-in>` if the logic uses it. If rustc fails too, the port, the recording or the stand-in is at fault. If only Rattle fails, look for overflow, which panics under Rattle.
- **`rattleify init <folder> --join <file.c>`**, for a port of C only, also builds the whole port without proofs and joins it under that C program: `bazel run //:<file>` runs it. It writes `src/rattle_allocator.rs`, a small crate that gives the joined port Rattle's heap as its allocator. No verdict covers a joined program, and none of it is proved.
- **`--whole`** treats the port as any other crate.
- **Before the port is written**, add the port rules, as [Code that isn't Rust](#code-that-isnt-rust) says. For a port that is already written, they keep the next units inside what Rattle builds.

## What to tell the user

- **A clean scan isn't a build.** rattleify reads syntax and knows no types, so a crate with no findings can still fail to compile in Rattle. Say "no known blockers", not "ready" or "compatible".
- **Nothing is proved by scanning or by `init`.** Only a Rattle build with proofs shows memory safety, and a build with `--unproved` guarantees nothing. From `rattleify build`, report a crate as proved only if its `proved` is `true`.
- **Proved means memory safe, and no more.** A proved `.rs` crate can still panic, run forever or give a wrong answer. Its tests passing says only what the tests cover.
- **Rattle changes how some code runs.** Integer overflow always panics, and a panic ends the process at once with no unwinding. Mention this when the crate relies on wrapping arithmetic or on `catch_unwind`.
- **Two hops give two answers.** Rust Anything's `gate` says that the Rust port matches the recording of the original. Rattle's proofs say that the port's logic is memory safe. Report each as what it is, for each unit, and don't let one stand for the other.
- **Rattle is a research preview** that Anthropic doesn't maintain. It runs only on x86-64 Linux.
