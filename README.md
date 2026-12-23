# rattleify

**Check how ready a Rust crate is for Rattle, and set up its build.**

Unofficial. Not affiliated with or endorsed by Anthropic.

[Rattle](https://github.com/anthropics/rattle) is Anthropic's Rust-like language for verified programs. Its Rust dialect builds ordinary `.rs` files and can prove them memory safe, but it doesn't accept all of Rust, and it builds with Bazel instead of Cargo.

- **`rattleify scan`** reads a crate and tells you what stands in the way, before you install anything. With `--deps` it reads the crates that it depends on as well.
- **`rattleify init`** writes the Bazel files that the crate needs to build with Rattle.
- **`rattleify build`** runs Rattle on what `init` wrote: without proofs, then with them, then the tests. It says which crates were proved, and which of the scan's rules each of Rattle's errors falls under.
- **For a port that [Rust Anything](https://github.com/erkamyaman/rust-anything) made** from TypeScript, Python, Go, C or eight other languages, `scan` and `init` work on the port's logic, and `init` turns the recording of the original program into tests that Rattle runs. See [Ports made with Rust Anything](#ports-made-with-rust-anything).

`scan` and `init` need only a Rust toolchain. They don't need Rattle, Bazel or Linux, and they never run your code. `build` needs all three, and runs your tests.

## Status

Version 0.5 has five commands: `scan`, `init`, `build`, `port-rules` and `rules` ([what's new](CHANGELOG.md)). A comparison for crates that have no recording, and help with proofs are [planned](#roadmap), not written.

The files that `init` writes follow Rattle's documentation and its own example of an outside project. GitHub checks them whenever the code changes, with a [build of Rattle made by the community](https://github.com/rattle-tools/rattle-toolchain), not by Anthropic. From what `init` wrote, Rattle there:

- builds one small crate, without proofs and with them, and runs its test
- builds the logic of two sample ports, of C and of TypeScript, without proofs and with them, and runs the replays of their recordings. The second uses the stand-in for `serde_json`
- runs the sample port of C as a whole, joined under a C program
- builds the logic of 34 of the 49 example ports in Rust Anything's own repository, with proofs, and runs their replays ([what came of it](#what-rattle-made-of-real-ports))

`build` was run with a Rattle built from Anthropic's source, on small modules and on the published crates below, one of them large: six crates of a few lines each, taken out one by one (one that Rattle refuses, one whose tests it refuses, one whose proof fails, one with a failing test), a single crate, and the sample port of C. The tests play [recordings of the six-crate runs](tests/build/README.md) back, and check `build` against every error that Rattle gave in the [rule check](tests/rules/README.md).

**One large crate has been built**: `clap_builder` 4.6 with the three crates that it depends on, 32,750 lines in all. After changes to 20 of their 66 files, Rattle proved all four memory safe and ran their 178 unit tests. [What it took](#what-rattle-made-of-a-large-crate) is below. That is one family of crates with one set of features, and the result is no longer a drop-in `clap_builder`. None of this makes a port correct beyond the cases in its recording. For any other crate the first build is the check.

**The scan has been measured twice on crates that its rules weren't written from**: 3 crates with 19,775 lines, then 13 crates with 66,898. Before Rattle had proved them all, it stopped at 21 places in the first run and at 68 in the second. The scan had named 5 of the 21 and 18 of the 68, about a quarter each time, with no false blocker. [The count](#how-much-the-scan-predicted-on-crates-it-had-never-seen) is below. So on unfamiliar code, expect the scan to save some build rounds, not most.

Rattle itself is a research preview that Anthropic doesn't maintain. Don't use it, or a port made with this tool, in production.

## Install

```sh
cargo install --git https://github.com/mountainment/Rattleify rattleify
```

It needs Rust 1.88 or later. The name at the end is needed, because the repository also holds the small crates that the tests scan. In a clone of this repository, `cargo install --path .` does the same.

## Scan a crate

```sh
rattleify scan path/to/crate      # a package, or a workspace
rattleify scan . --all            # list every place, not the first five per rule
rattleify scan . --json           # the same report, for scripts and agents
rattleify scan . --deps           # scan the crates that it depends on as well
rattleify rules                   # list the rules
rattleify rules R115              # explain one, with a link to Rattle's docs
```

A scan reports:

- what Rattle **refuses** (procedural macros, build scripts, `static mut`, `union`, `asm!`, ...)
- what will **run differently** than under rustc
- what needs **proof work** before the crate can get a verdict (`unsafe`, foreign code)
- the **Bazel rules** that it will need

```text
blocked_crate (edition 2021) in blocked
  BLOCKED: 6 kinds of blocker in 6 places
  Scanned 8 files with 37 lines.

  Blockers (Rattle refuses these)
    R101  `static mut`  (2 places)
          src/state.rs:1:5  `static mut COUNTER`
          src/tests.rs:1:1  `static mut SEEN`  [tests only]
          why: Rattle has no `static mut`.
          fix: Use an atomic, a `Mutex`, or a `thread_local!` with a `Cell`.
    R108  Derive needs a procedural macro
          src/lib.rs:14:17  `#[derive(serde::Serialize)]`
          why: This derive isn't a standard one, and Rattle has no procedural macros.
          fix: Write the impl by hand, or define the derive with macro rules in this crate.
  ...
  Dependencies: 5 direct, 1 for tests only
    serde    blocker  its `derive` feature is a procedural macro
    libc     proof    it calls C or the system directly
    itoa     setup    bring it in by hand, or call it as Rust
  ...
  Its Bazel rules, which `rattleify init` writes
    rattle_library(
        name = "blocked_crate",
        crate_edition = "2021",
        crate_features = ["default", "fast"],
        ...
    )
```

### Verdicts and exit codes

| Verdict | In `--json` | Meaning | Exit code |
|---|---|---|---|
| `BLOCKED` | `blocked` | Something in the crate can't be built by Rattle as it is. | 1 |
| `NEEDS WORK` | `needs-work` | No blocker was found, but there are dependencies to bring in, settings to add or code to review. | 0 |
| `NO KNOWN BLOCKERS` | `no-known-blockers` | Nothing was found. | 0 |

Exit code 2 means the scan couldn't run, for example because there is no `Cargo.toml`. For a workspace, the exit code is 1 if any of its crates is `BLOCKED`. With `--deps`, it is 1 if a dependency is `BLOCKED` too.

A finding marked `[tests only]` or `[only with feature = ".."]` doesn't make a crate `BLOCKED`, since the crate builds without it.

A crate goes by the name that Rust code uses for it, so the package `my-crate` is reported as `my_crate`. A target can have a name of its own, as a binary often does.

### Dependencies

Rattle has no package manager, so every dependency has to be brought in by hand, and a dependency that Rattle can't build stops your crate. A plain scan judges each direct dependency by a built-in list of well-known crates. `--deps` reads the dependencies themselves, however deep:

```sh
rattleify scan . --deps
```

```text
Dependencies that a build for x86-64 Linux needs: 33 crates
  BLOCKED            17
  NEEDS WORK         16
  NO KNOWN BLOCKERS  0
  ...
  itoa 1.0.19  BLOCKED  (needed by rattleify > serde_json)
    R128  `str`, a slice or a `dyn` where Rattle needs a type with a size  (2 places)
          src/lib.rs:252:53  `*const [MaybeUninit<u8>]`
    in ~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/itoa-1.0.19
  ...
  Need work, with no blocker found
    anstyle 1.0.15, anstyle-query 1.1.6, clap 4.6.10, colorchoice 1.0.6, ...
```

- **It asks Cargo.** `cargo metadata` gives the crates that Cargo resolves for x86-64 Linux, so `--deps` needs Cargo, and Cargo downloads the ones that it doesn't have yet.
- **It needs a `Cargo.lock`.** Cargo would otherwise write one into your folder, and a scan writes nothing. `cargo generate-lockfile` makes one.
- **It scans what a build needs.** That leaves out what only tests or build scripts need, and everything below a procedural macro, which Rattle can't build anyway.
- **A blocked dependency makes the exit code 1.** The crate's own verdict stays what its own code earns.
- **Of a [port](#ports-made-with-rust-anything), it follows the logic alone.** Rattle builds a port's logic and Cargo its bindings, so only the outside crates that the logic names are read, and what they need in turn. The report lists what it left out: the crates that only the bindings use, such as `napi`, and the ones that a [stand-in](#stand-ins-for-serde_json-and-serde) replaces. `--whole` follows them all.

`rattleify scan <folder>` gives the full report for one dependency. `--all` and `--json` list each one's folder.

### For scripts and agents

`--json` prints the whole report. Each entry of `crates` has the crate's `name`, its `verdict` and its `findings`. A [port](#ports-made-with-rust-anything) also has a `port` object: its `language`, `original` and `bridge`, the `modules`, `files` and `lines` of its logic, the `outside_crates` that the logic names (each with `stand_in` if rattleify writes one for it), the `shared_types` that it takes from `src/lib.rs`, the verdict on its `bindings`, and its `recording` with the number of `cases`, how many are `replayed` in how many `tests`, and why the others are `skipped`. A finding has its `rule`, `severity` and `message`, the `file`, `line` and `column` where it has them, `test_only`, `when` if it depends on a condition such as a feature, and `within`, the line of the `fn` that it is inside. The JSON always lists every place, as `--all` does.

With `--deps` the report also has a `dependency_tree`. It has the counts `blocked`, `needs_work` and `no_known_blockers`, and its `crates`. Each of those has its `name`, `version`, `source` and `verdict`, its `blockers` (each `rule` with the number of `places` and the `first` one), the chain of crates that it is `needed_by`, and the `path` of its source. For a port, `left_out` has the crates that weren't followed, each with its `name`, the `port` that depends on it, and `why`: `bindings-only` or `stand-in`.

Output can be cut short, as in `rattleify scan . --json | head`. The exit code is the same either way.

The repository has an [Agent Skill](skills/rattleify/SKILL.md) that teaches an agent to use all of this. To install it, copy the `skills/rattleify` folder into `~/.claude/skills/`, or into a project's `.claude/skills/`.

For code that isn't Rust, the skill sends the agent to [Rust Anything's own skill](https://github.com/erkamyaman/rust-anything/blob/main/docs/install.md#agents) for the port, after it has added rattleify's [port rules](#rules-for-whoever-writes-the-port), and takes over again when the port passes Rust Anything's gate. That skill and its command-line tool are installed separately.

### What it checks

| Rules | About |
|---|---|
| R001 to R014 | The package: procedural macro crates, build scripts, dependencies, edition, features, targets |
| R101 to R136 | Language features that Rattle lacks or refuses, among them what it does with `str`, slices and other types that have no size |
| R201 to R211 | Parts of `std` that Rattle's library lacks, or has with a difference |
| R301 to R304 | Code that builds but runs differently |
| R401 to R414 | Code that needs proof work, or can't get a verdict |
| R501 to R503 | Settings for the crate's Bazel rule |
| R601 to R611 | `#![feature]`, things to review by hand, and notes |
| R701 to R703 | Ports made with Rust Anything: what keeps the logic from being built alone, and the crates that rattleify stands in for |

Every rule states one fact from Rattle's own documentation and links to it. The rules were read from [anthropics/rattle at commit `3237c14`](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56) (17 December 2026). Rattle will change, and this list has to follow it.

82 of the 95 rules are also checked against the compiler itself. [`tests/rules`](tests/rules/README.md) has a crate of a few lines for each, builds it with Rattle, and compares what Rattle does with what the rule says: [the results](tests/rules/RESULTS.md). The other 13 need more than one small crate, so they rest on the documentation alone.

What Rattle's library lacks was asked of the compiler too. A crate that imports about 900 stable names of `std` showed which ones Rattle doesn't have, and some 6,000 pairs of a type and a method were tried the same way. The names are in R113, R114, R201 and R208, and the methods that only one kind of type has are in R209.

The scan follows `mod` declarations from each target's root, as rustc does. It leaves out whatever a `cfg` erases on Rattle's only target, x86-64 Linux, so code for Windows, macOS or a `target_feature` isn't reported.

Rattle never runs a build script, so the scan reads `build.rs` to see what the crate loses without it. A script that only sets `cfg` flags doesn't block the crate, since the code is whole with each flag off (R013). One that builds or links foreign code, or writes code that the crate includes, does (R002).

## Set up the build

```sh
rattleify init path/to/crate --dry-run             # show the files, and write nothing
rattleify init path/to/crate                       # write them
rattleify init . --rattle ~/code/rattle            # say where your checkout of Rattle is
rattleify init . --features cli,json               # turn on features besides Cargo's defaults
rattleify init . --unproved                        # a first build that skips the proofs
rattleify init . --replace crates/app/BUILD.bazel  # write one file again, and keep the rest
```

`--rattle` takes the folder of your checkout of anthropics/rattle, or the `rattle/` folder inside it. Without it, `init` expects a checkout named `rattle` beside the module's folder.

```text
Bazel module in shop
  wrote  MODULE.bazel
  wrote  .bazelversion
  wrote  .bazelrc
  wrote  .gitignore
  wrote  crates/first/BUILD.bazel   first
  wrote  crates/second/BUILD.bazel  second
  wrote  crates/third/BUILD.bazel   third, third_test

Left for you
  - first: 1 dependency has no label yet: serde. Make it a Rattle crate and add its label, or
    keep it in Rust and import what you call with an `extern "Rust"` block and `rust_deps`.
  - third_crate: `crate_env` has no value for OUT_DIR, which Cargo or a build script would set.
```

### What it writes

| File | Where | What |
|---|---|---|
| `MODULE.bazel` | The Cargo workspace's folder, or the package's | Names Rattle as a dependency, and where your checkout of it is |
| `.bazelversion` | The same folder | The Bazel version that Rattle uses, copied from your checkout if it is found |
| `.bazelrc` | The same folder | Takes the options that you set in Rattle's folder |
| `.gitignore` | The same folder | Gets `/bazel-*` and `/MODULE.bazel.lock`, if it lacks them |
| `BUILD.bazel` | Beside each `Cargo.toml` | A `rattle_library` or `rattle_binary` for each target, and a `rattle_test` for each one that has tests |

If a folder above the crate already has a `MODULE.bazel`, that folder is the module, and its file is kept.

A `BUILD.bazel` looks like this:

```python
load("@rattle//bazel:rules.bzl", "rattle_binary", "rattle_test")

rattle_binary(
    name = "third",
    srcs = glob(["app/**"]),
    const_eval = True,
    crate_env = {
        "CARGO_BIN_NAME": "third",
        "CARGO_PKG_VERSION": "1.2.3-beta.1",
        # TODO: "OUT_DIR": "..."
    },
    crate_features = ["default", "extra", "std"],
    root = "app/main.rs",
    test_deps = ["//crates/second:second"],
    deps = ["//crates/first:first", "@rattle//library/std"],
)

rattle_test(
    name = "third_test",
    crate = ":third",
)
```

It takes each setting from the manifest and the code:

- **`crate_edition`** is the package's edition, unless that is 2024.
- **`crate_features`** has the features that Cargo would turn on: the defaults and the ones you pass, with everything that they turn on in turn.
- **`crate_env`** has a value for each `CARGO_PKG_*` variable that the code reads with `env!`. A variable that only a build script or your shell would set gets a `TODO`.
- **`const_eval`** is set if a constant or a static calls a function, or the crate has a `thread_local!`.
- **`root`** and **`srcs`** are set if the target's root isn't `src/lib.rs` or `src/main.rs`.
- **`deps`** has Rattle's `std`, the package's own library for a binary, and a label for each path dependency inside the module. Every other dependency gets a `TODO`, since Rattle has no package manager.
- **`test_deps`** has the dev-dependencies, in the same way.

### What it leaves to you

- **Nothing is overwritten.** A file that is already there with other contents is kept, and `init` says so. `--replace FILE` replaces that one file, named as `init` prints it or as your shell would. `--force` replaces every such file, your own edits included. Running `init` twice changes nothing.
- **Blockers stay blockers.** `init` writes the files for a crate that a scan finds `BLOCKED`, and tells you. The build fails until the scan is clean.
- **Dependencies from crates.io have no label.** Each one has to become a Rattle crate of its own, or stay in Rust behind an `extern "Rust"` block and `rust_deps`.
- **A binary may get another name.** A package's library and binary share a name in Cargo. Two Bazel rules can't, so the binary becomes `NAME_bin`.
- **`tests/`, `benches/` and `examples/` get no rules.** Only `#[test]` functions inside the crate do.
- **Foreign code needs more.** A crate with `extern` blocks needs `cc_deps` or `rust_deps`, and `init` only reminds you.

`init` exits with 0 if it ran, and with 2 if it couldn't. `--json` prints each file with what was done to it: `wrote`, `replaced`, `extended`, `kept` or `unchanged`. With `--dry-run` nothing is done, and the first three read `would-write`, `would-replace` and `would-extend`.

## Build with Rattle

```sh
rattleify build                 # in a module that `init` set up
rattleify build crates/core     # only what is at and below a folder
rattleify build --no-proofs     # stop after the quick first pass
rattleify build --no-tests      # build and prove, and run no test
rattleify build --json          # for scripts and agents
rattleify build -- --jobs=8     # what follows `--` goes to Bazel
```

This is the one command that needs Rattle: x86-64 Linux, Bazel or Bazelisk on the `PATH`, and a checkout of anthropics/rattle with its compiler built. It is also the one that runs your code, in the tests. Anywhere else it says so and exits with 2.

It runs Bazel in the module's folder up to three times. Each pass runs only if the one before it found nothing wrong.

1. **Without proofs.** Every crate is compiled, with its tests, and nothing is proved. An error in the code shows here in seconds, not behind minutes of proofs. No file changes for this pass: Rattle's rules can build a crate's code alone.
2. **With proofs.** The module is built as its rules say. That proves every crate whose rule doesn't say `proved = False`, and the programs that run the tests.
3. **The tests.** A port's replay of its recording is among them.

This is a module of four small crates, one of them with an `unsafe` block. The second error of `raw` is left out here:

```text
rattleify 0.5.0 (unofficial). Built `//...` with Rattle in /home/you/shop

Without proofs (1 s)
  compiles   //app:app
  compiles   //good:good
  compiles   //raw:raw
  compiles   //wrong:wrong

With proofs (3 min 5 s)
  proved     //app:app
  proved     //good:good
  FAILED     //raw:raw
      error: no rule proves this statement: this makes or follows a raw pointer
       --> raw/src/lib.rs:5:15
        |
      5 |     unsafe { *items.as_ptr() }
        |               ^^^^^^^^^^^^^^
          prove it by hand: give `first-read-as_ptr {𝓁} : first-read-as_ptr-given {𝓁, _}` in proofs/Invariants.antt
      This is R401, Unsafe code. Where you can, use indices, `split_at_mut`, `Simd` or the
      library's collections. Otherwise see `rattle/docs/BY_HAND.md`.
  proved     //wrong:wrong

The build failed, so no test ran.
For a `.rs` file, proved means memory safe and no more: the code may still panic, run forever or
give a wrong answer.
```

### What it reports

| Word | Meaning |
|---|---|
| `compiles` | Rattle accepts the crate's code. Nothing is proved by that. |
| `proved` | The crate built, and its rule asks for proofs. For a `.rs` file that is memory safety and no more. |
| `built` | The crate built, but its rule says `proved = False`, so Rattle proved nothing about it. |
| `FAILED` | Rattle's own errors follow: the first three, cut to twelve lines each. `--all` shows every one in full. |
| `FAILED`, for `NAME.tests` | The errors that follow are in the code of the crate's tests, not in the crate itself. |
| `not built` | Nothing of its own failed. It waited for a crate that did. |
| `passed`, for a test target | Every `#[test]` in it passed. The count is beside it. |

A test target that fails lists each `#[test]` that failed, with what it printed, such as the message of its panic.

**Under an error, "This is R401" names the scan's rule that the error falls under**, with the rule's fix. `build` looks first for a finding of the scan on the same file and line. For a proof that failed, it then looks for proof work that the scan found inside the same function, such as an `unsafe`, since Rattle reports the function. A name that Rattle doesn't know falls under R004 if one of the crate's dependencies goes by it. Failing those, it goes by Rattle's wording, for the rules whose messages are known. An error with no rule beside it is one that the scan has no rule for: Rattle's own text is all there is.

Bazel's own output goes to standard error while it runs, and the report to standard output at the end.

`build` exits with 0 if every pass that ran found nothing wrong, with 1 if one did, and with 2 if it couldn't run: no `MODULE.bazel`, no Bazel, or not x86-64 Linux. `--json` has the same result: `ok`, the `passes` with each Bazel command and its exit code, and for each of the `crates` its `compiled` and `built` states (`passed`, `failed`, `not-built` or `not-run`), whether it is `proved`, and its `errors`, each with `message`, `file`, `line`, `column`, `rule`, and Rattle's full `text`. `tests_compiled` is the state of the crate with its tests, and an error in the code of the tests alone has `tests_only: true`. Each of the `tests` has its `state`, the counts `passed` and `failed`, and its `failures`.

### What it leaves to you

- **Rattle has to be there.** `build` doesn't install Bazel or build Rattle's compiler. Rattle's own `bootstrap.sh` does the second, and takes hours.
- **The first build of a module is slow.** It builds Rattle's standard library, and with proofs it checks the library's proofs too. On a 16-core machine with `--jobs=8` that took about three minutes. Later builds reuse it.
- **`--no-proofs` proves nothing**, and neither does a crate whose rule says `proved = False`. The report says `compiles` or `built` for those, never `proved`.
- **Proved isn't correct.** The proof of a `.rs` file says that it is memory safe. It may still panic, run forever or give a wrong answer.
- **A fix is yours to make.** `build` reports, and changes no file.

### What Rattle made of a large crate

`clap_builder` 4.6.10 is the library under `clap`'s command-line parsing: 57 files with 28,985 lines. It was built with the three crates that it needs without its default features, `strsim` 0.11.1, `anstyle` 1.0.15 and `clap_lex` 1.1.2, and with the features `std`, `help`, `usage`, `error-context` and `suggestions`. Rattle was built from Anthropic's source at commit `3237c14`, on a 16-core machine. None of the four crates' code is in this repository.

| Crate | Lines | Changed for Rattle | Rattle's result | Unit tests |
|---|---|---|---|---|
| `strsim` | 1,307 | nothing | proved | 88 pass |
| `anstyle` | 1,648 | 1 file of 6: 3 lines in place of 5 | proved | 8 pass |
| `clap_lex` | 810 | 1 file of 2: 24 lines in place of 22 | proved | none in `src/` |
| `clap_builder` | 28,985 | 18 files of 57: 104 lines in place of 248 | proved | 82 pass |

On the finished module, `rattleify build` takes 2 seconds without proofs and 66 seconds with them, and exits with 0.

What had to change:

- **Impls that Rattle has no place for came out**: 14 in `clap_builder`, such as `impl PartialEq<str> for Str`, a `Deref` to an `OsStr`, and `AsRef<Path>`. Code that went through them now compares with a `&str`, or calls a method.
- **`clap_lex`'s extension trait for `OsStr` became one for `&OsStr`**, and its five `from_encoded_bytes_unchecked` became `OsStr::from_bytes`, which needs no `unsafe` on Linux.
- **One `unsafe` block in `anstyle`** became a checked conversion.
- **Look-ups by a `?Sized` key** take a sized one, and six written `Flatten` types got the second argument that Rattle's has.
- **`Arc::downcast` became `downcast_ref` and a clone.** Rattle's library has no proof of the first, so a program that reaches it gets no verdict.
- **Five tests came out or changed**, since they use crates that weren't brought in.

What that does and doesn't show:

- **It took 13 rounds of building and fixing.** Rattle reports errors a stage at a time, so each round showed the next batch.
- **The result isn't `clap_builder` any more.** The impls that came out are part of its public interface, so `clap` wasn't built on top of it, and a crate that uses them wouldn't build either.
- **Three of the four still build with rustc as changed**, and pass the same tests. `clap_builder` doesn't, because Rust's `Flatten` takes one argument. With those six places put back, rustc builds it and the same 82 tests pass.
- **The proofs are of memory safety.** No contract about what a function computes was written or proved.
- **Only the unit tests in `src/` ran.** The crates' `tests/` folders get no rules, and no program that parses a command line with the result was built.
- **One set of features was built.** `color`, which is on by default, needs `anstream` and five more crates, and wasn't tried.

**What the scan learned from it.** Version 0.4's scan found no blocker in any of the four crates. Fourteen rules came out of the run (R118 to R124, R206, R207, R405, R406, R607 to R609), each checked against Rattle with a crate of its own. With them the scan of the original `clap_lex` finds 2 kinds of blocker in 7 places, and that of `clap_builder` 8 kinds in 21 places. Of the 119 places that changed in the four crates:

| Places | The scan, as it is now |
|---|---|
| 56 | has a finding there |
| 45 | has a finding at their cause: they are part of an impl or a function that it reports, or they use one |
| 5 | none: tests that use a crate which wasn't brought in. `init` lists those crates |
| 13 | none: a borrow that Rattle keeps shorter than rustc does (2), a call that two traits could answer (1), and bounds such as `T: Any` or `T: 'static` that Rattle wants written out (10) |

Three of the new rules are for review, since rattleify knows no types. `as_deref` was refused in 13 of the 27 places that R607 lists.

## Ports made with Rust Anything

[Rust Anything](https://github.com/erkamyaman/rust-anything) has an agent port a program to Rust from TypeScript, JavaScript, Python, Go, Ruby, Java, C, PHP, C#, Kotlin, PowerShell or Swift, and checks the port against a recording of the original. That makes its ports a way into Rattle from each of those languages: rattleify takes the port the rest of the way.

A port is one crate with two halves:

- **The logic**, in `src/port.rs`, is what the agent writes: plain Rust.
- **The bindings**, in `src/lib.rs`, tie the logic to the original language. Rust Anything writes them itself, and for every language but C they need procedural macros or foreign code, which Rattle refuses.

So rattleify judges and sets up the logic alone, and leaves the bindings to Cargo.

```text
labels_rs (edition 2021) in port-js
  A port of `src/labels.ts` (TypeScript) that Rust Anything made. Rattle is to build its logic,
  and the verdict is on that.
  Logic: 3 files with 71 lines (src/js.rs, src/port.rs, src/port/words.rs). It names 1 outside
    crate: serde_json (`rattleify init` writes a stand-in).
  Bindings: BLOCKED, with 5 blockers. They stay with Cargo, and `--whole` judges the crate as
    one.
  Recording: `cases.jsonl` has 15 cases, and `rattleify init` writes 11 of them as 6 tests.
      1 case not replayed: `countLabels`: a marker in the value isn't whole, so only Rust
        Anything's bridge knows what the port gets
      1 case not replayed: `countLabels`: the call changed an argument or printed, which a check
        of its result doesn't show
      1 case not replayed: `countLabels`: the original's language refused the call before the
        function ran, which is the bindings' to do
      1 case not replayed: `describe`: `src/port.rs` has no `pub fn describe` whose types a
        literal can have
  NEEDS WORK: no blocker found, but there is work below
```

- **What counts as a port.** A crate with a `src/port.rs` and either a `rust-anything.json` or a description that names rust-anything.
- **What counts as its logic.** The module `port`, and each of the crate's own modules that it names, such as a `js` or `utf16` helper. The rest is bindings.
- **Plain types come along.** A port of C often keeps a C struct in `src/lib.rs` that both halves use. A struct, enum, type alias or constant there goes with the logic if it has only built-in derives, nothing implemented for it in `src/lib.rs`, and no other root item in it than such types. `scan` names them, and `init` repeats them in the logic's root.
- **The verdict and the exit code are the logic's.** The report still lists what was found in the bindings, in a short form, and says what they come to alone. In `--json`, the crate has a `port` object, and each finding has a `part` that is `logic` or `bindings`.
- **Three rules are only for ports.** R701 is a blocker: the logic uses something else that `src/lib.rs` defines, such as a function or a type with code of its own, so it can't be built alone. R702 is setup: the logic names an outside crate, which Rattle would have to build too. R703 is for review: the logic names a crate that rattleify [stands in for](#stand-ins-for-serde_json-and-serde).
- **`--whole`** takes the port as any other crate, with `scan` and with `init`.

### What `init` writes for a port

Besides the Bazel files, `init` writes two source files into the port's `src/`. Cargo doesn't read either of them.

| File | What |
|---|---|
| `src/rattle_port.rs` | The root of the logic's own crate. It declares `port` and the helper modules as `src/lib.rs` does, and repeats its re-exports of them and the plain types that the logic takes from it. |
| `src/rattle_replay.rs` | The recording, as tests. Each recorded call becomes a call of the port's function with the same arguments and a check of what comes back. |

`rattleify build`, or `bazel test //...` by hand, then builds the logic with Rattle and runs the replay, so Rattle's build is checked against the original program, not only against rustc's build of the port. Rattle panics on overflow where a release build of Rust wraps, so the two can differ.

`init` writes both files again whenever `src/lib.rs` or the recording has changed. A file of the same name that you wrote yourself is kept.

**What the replay covers.** A case is replayed if the function is a `pub fn` in `src/port.rs` whose arguments and result are numbers, `bool`, `String`, `&str`, bytes, `Option`, `Vec`, tuples, or `serde_json::Value`. `scan` counts the rest and says why each is left out:

- cases of a class, of an `async fn`, or of a function with another type, such as a struct of the port's own
- calls that printed or changed an argument, since only the result is checked
- calls where the C original crashed, where its behavior was undefined
- calls that PHP refused for an argument's type before the function ran, which the bindings answer for
- JSON values with a marker that isn't whole, such as `{"$num": "x", "y": 1}`: Rust Anything's bridge decides what the port gets for those
- more than the first 1,000 cases of one function

Floats have to match bit for bit, with any NaN equal to any other. A port that was recorded with a float tolerance can fail here and pass Rust Anything's own gate. An error that the original raised has to come back as an `Err`, or as a panic if the function has no `Result`; its message isn't compared.

JSON results are compared with their keys in any order. Where the original's language has one kind of number (TypeScript, JavaScript, Go, C#, Swift, or a language that the port doesn't name), 2 and 2.0 are one result, since its JSON can't tell them apart. JSON arguments keep the order of their keys from the recording.

### Stand-ins for `serde_json` and `serde`

More than half of Rust Anything's example ports pass JSON values around in their logic, as `serde_json::Value`. Rattle has no package manager and no procedural macros, so it can't build the real `serde_json`. For such a port `init` writes a stand-in into the module:

| Folder | What |
|---|---|
| `rattle_stand_ins/serde_json/` | A crate named `serde_json`, in safe Rust on `std` alone. It has `Value`, `Map`, `Number`, `json!`, `from_str`, `from_value`, `to_value`, `to_string` and `to_string_pretty`. |
| `rattle_stand_ins/serde/` | A crate named `serde` that gives the names `Serialize` and `de::DeserializeOwned` to the JSON stand-in's two traits. It is written only if the logic names `serde`, as the helper module that Rust Anything generates for JavaScript ports does. |

The port's source isn't changed. Cargo builds it against the real crates, and Rattle against these.

- **They are not the real crates.** What a stand-in lacks doesn't compile: there are no derives, no `Serializer`, and a type of your own goes through JSON only if you implement the stand-in's trait for it by hand. What is there is compared with `serde_json` 1.0.157 by the tests in `tests/shim`: the texts it accepts and refuses with their error messages, the text it writes, floats included, and `Value`, `Map` and `json!`. It can still differ where those tests don't look, and its `README.md` lists the differences that are known, such as how an `f32` is printed.
- **The replay is the check.** It builds JSON arguments and results with the stand-in and compares them with what the original program gave.
- **Features follow the port's `Cargo.toml`.** If it asks the real `serde_json` for `preserve_order`, the stand-in's rule gets that feature, and objects keep their keys in the order in which they were added. Other features change nothing in it.
- **Proofs follow the port.** A proved crate can't depend on one that isn't, so the stand-ins are built with proofs unless you pass `--unproved`.
- **`init` owns those folders.** It writes their files again on each run, so don't edit them there. `--no-stand-ins` writes none, and the crate is then yours to bring in.

Any other outside crate is still yours to bring in (R702). `rattleify scan <port> --deps` reads those crates and the ones below them, and says which of them Rattle couldn't build.

### Joining a port of C under a C program

C's bindings are plain exported functions, so Rattle can build that whole port, and the result can go under a C program:

```sh
rattleify init path/to/port --join check.c --unproved
bazel run //:check
```

`--join` takes a C file in the port's folder. `init` then also writes:

- a rule for the whole port (`NAME_abi`), without proofs, since the bindings have `unsafe` code
- `src/rattle_allocator.rs` and a rule for it (`NAME_allocator`). Rattle gives its default allocator only to a crate with a `main`, so this small crate marks Rattle's own heap as the port's allocator
- a C library of what the port exports, a `cc_binary` of your file, and a `rattle_join` that puts the two together
- `rules_cc` in `MODULE.bazel`

No verdict covers a joined program, and none of it is proved. Rattle on GitHub joins rattleify's sample port of C this way and runs the result; no real port has been joined.

### Rules for whoever writes the port

```sh
rattleify port-rules                    # the rules, as lines
rattleify port-rules --commands .       # a `rust-anything rules . --add '..'` command for each
```

Rust Anything keeps a repository's port rules in `rust/RULES.md` and gives them to every agent that ports a unit. `port-rules` prints a set that keeps the logic inside what Rattle builds: no outside crates but the two with stand-ins, no code from `src/lib.rs`, no `unsafe`, overflow spelled out, and so on. Each names the `scan` rules that check it.

### What Rattle made of real ports

Rust Anything's own repository has 49 example ports, from TypeScript, C, Go, Ruby, Java, PHP, Python and C#. On GitHub, [a workflow](.github/workflows/ports.yml) fetches them at a fixed commit, runs `scan` and `init` on each, and has Rattle build and test what `init` wrote. None of their code is in this repository. With version 0.4:

| What happened | Ports |
|---|---|
| Rattle built the logic, without proofs and with them | 34 |
| Not tried: the logic names an outside crate that rattleify has no stand-in for, such as `regex`, `rayon`, `indexmap` or another port | 12 |
| Not tried: the logic has an attribute that needs a procedural macro | 2 |
| Failed: the logic needs a type with code of its own from the bindings (R701), and Rattle refuses those bindings | 1 |

Of the 34 that build:

- **15 use the stand-ins** for `serde_json` or `serde`, which Rattle builds with proofs as well.
- **24 have a recording that `init` turned into tests.** In all of them every test passes under the proved build, and under rustc alike: 32,556 recorded cases.
- **10 have nothing to replay.** Nine ports of ffmpeg functions come without recorded cases, and one port of Python takes a type of its own in every function.

What that does and doesn't show:

- **The proofs are of memory safety.** No contract about what a function computes was written or proved.
- **The replay is as wide as the recording.** It has the cases that could be written as literals, up to 1,000 for each function.
- **Only the logic ran under Rattle.** The bindings of these ports were never built by it, so none of them ran as a whole.
- **These are small crates.** The logic of the largest has about 1,600 lines. The first build with proofs in a fresh checkout takes 8 to 13 minutes on GitHub's machines, mostly for the standard library, and each one after it takes seconds.

### How much the scan predicted on crates it had never seen

The large crate above is where many rules came from, so it says little about the next crate. Two runs measured that. In both, the scan's report on the untouched crates was saved before Rattle saw any of them, and none of their code is in this repository.

| | Crates | Lines | Places where Rattle stopped | Predicted | Kinds | Predicted | False blockers |
|---|---|---|---|---|---|---|---|
| First run | 3 | 19,775 | 21 | 5 (24%) | 9 | 3 | none |
| Second run | 13 | 66,898 | 68 | 18 (26%) | 13 | 3 | none |

There were 69 rules for the first run and 82 for the second. The share didn't move: each new crate brought kinds of its own.

#### The first run

`num-traits` 0.2.19, `num-integer` 0.1.47 and `num-bigint` 0.4.6 are 49 files with 19,775 lines, built with their default features. Rattle built them round by round, with the same setup as above.

| Crate | Lines | The scan said beforehand | Changed for Rattle | Rattle's result | Unit tests |
|---|---|---|---|---|---|
| `num-traits` | 7,815 | no blocker, 1 `unsafe` to prove | 3 files of 19: 3 lines in place of 39 | proved | 49 pass |
| `num-integer` | 1,888 | no blocker | nothing | proved | 136 pass |
| `num-bigint` | 10,072 | blocked: 2 kinds in 3 places, and 8 `unsafe` to prove | 6 files of 27: 2 lines in place of 164 | proved | 15 pass |

It took 11 rounds. Rattle gave 18 errors over them. Three more iterator methods of the kind that it had just refused came out with those, since it reports one per impl at a time. That makes 21 places of 9 kinds:

| Places | Kind | The scan beforehand |
|---|---|---|
| 3 | `core::arch` intrinsics and `asm!` | found, as R106 and R105 |
| 2 | `unsafe { String::from_utf8_unchecked(..) }`, whose proof fails | found, as R401 |
| 2 | `const ZERO: Self = Wrapping(T::ZERO)`: a constant that depends on a parameter | missed |
| 3 | `F::from(2.0)`: a number with no suffix, where a bound could suggest its type | missed |
| 2 | `for<'a> &'a T: RefNum<T>` on a function, whose statement a proved build can't check | missed |
| 2 | `type Bytes = [u8]` in an impl | missed |
| 2 | a written `clone_from` | missed |
| 5 | an iterator's own `count`, `last` or `nth`, which owes a proof | missed: the scan had the rule, but the impls are inside a call of the crate's own macro |

- **5 of the 21 places were predicted**, and 3 of the 9 kinds. Of the 12 places where Rattle refused to compile, 3. Of the 9 where a proof failed, 2.
- **No blocker was false.** Everything that the scan called a blocker, Rattle refused.
- **One warning wasn't needed.** An `unsafe { x.to_int_unchecked() }` in `num-traits` was proved as it stood. Of the other six `unsafe` findings, all in `num-bigint`, five were inside the code that came out for the intrinsics, and one is under a feature that wasn't built.
- **One verdict was wrong.** `num-traits` had "no blocker", and Rattle refused it twice before it compiled.
- **The changed crates still pass their own tests under rustc**: 200 unit tests, 292 integration tests and 242 doc tests, the same as before but for two unit tests that came out and four lines that called an impl which came out. Rattle itself ran the 200 unit tests.
- **The result isn't a drop-in `num-bigint`**: its `FromBytes` impls and the `ConstZero` and `ConstOne` impls for `Wrapping<T>` are public, and came out.

**What the scan learned from it.** The cause of each missed kind was pinned down with 155 crates of a few lines, each built with Rattle, and for the numbers with no suffix by reading the compiler's source. Out of that came:

- **Four rules**: R125 (a constant that depends on a parameter), R126 (`str`, a slice or a `dyn` as an associated type), R127 (a number with no suffix that reaches a generic function under a bound which could suggest its type) and R407 (the `for<'a>` bound).
- **R115 covers every method that Rattle's library has as `final`**, not only an iterator's: `clone_from`, `ne`, `lt`, `max`, `write_fmt` and the rest.
- **The scan reads items inside a call of the crate's own macro**, as in `cfg_digit!(impl Iterator for .. {} impl Iterator for .. {})`.
- **R401 leaves `to_int_unchecked` alone**, and R503 no longer counts a call inside an item that a constant's block holds.

Each is checked against Rattle with crates of its own, 31 more cases. With them, the scan of the untouched crates has a finding at all 21 places. That is no second measurement: these rules were written from these very crates, as the fourteen above were from `clap_builder`.

Two checks say that the new rules don't cry wolf. They find nothing in the 136 Rust files of Rattle's own dialect tests (7,573 lines), all of which Rattle builds. And they add nothing to the scan of the four `clap` crates, changed or not. One known excess: in `num-bigint` the scan now also reports the five iterator methods in the 32-bit halves of `cfg_digit!`, which Rattle never compiles on a 64-bit target.

#### The second run

`regex-syntax` 0.8.12 has 58,506 lines, more than half of them Unicode tables. The other twelve are small: every crate in one computer's Cargo cache with no dependencies and fewer than 5,000 lines that isn't a procedural macro or for Windows, and that Rattle had never built. That choice was fixed before the first result. All were built with their default features, and Rattle proved all 13 after 10 rounds.

| Crate | Lines | Changed for Rattle |
|---|---|---|
| `regex-syntax` 0.8.12 | 58,506 | 2 files of 33: 3 lines in place of 3, and `const_eval = True` in its Bazel rule |
| `zmij` 1.0.23 | 2,043 | 2 files of 4: 221 lines in place of 460 |
| `toml_writer` 1.2.0 | 1,170 | 3 files of 6: 24 lines in place of 17 |
| `foldhash` 0.2.0 | 1,128 | 3 files of 5: 14 lines in place of 76 |
| `unicode-ident` 1.0.27 | 976 | 1 file of 2: 2 lines in place of 2 |
| `heck` 0.5.0 | 864 | 4 files of 9: 4 lines in place of 4 |
| `utf8parse` 0.2.2 | 232 | 1 file of 2: 1 line in place of 1 |
| `once_cell_polyfill` 1.70.2 | 51 | 1 file of 2: 9 lines in place of 1 |
| `toml_datetime` 1.1.3, `anstyle-query` 1.1.6, `equivalent` 1.0.3, `colorchoice` 1.0.6, `is_terminal_polyfill` 1.70.2 | 1,928 | nothing |

A proof that failed counts once for its function. These are the 68 places, 13 kinds:

| Places | Kind | The scan beforehand |
|---|---|---|
| 12 | functions with `unsafe` in them, whose proof fails | found, as R401 |
| 5 | constants that depend on a parameter | found, as R125, a rule from the first run |
| 1 | `core::arch::asm` | found, as R105 |
| 25 | methods of two traits whose generic methods need each other, all in `toml_writer` | missed |
| 9 | tables that name other tables, as in `&[("digit", DIGIT)]`, which need `const_eval = True` | missed |
| 4 | `Self::Owned` in an impl for `str` | missed |
| 4 | a type with a const argument of more than 32 bits | missed |
| 3 | `char::try_from(byte)` | missed |
| 1 each | a `thread_local!` whose type only the function imports, a derive over a `OnceLock`, a cast of a variable that holds a function, a static with an `UnsafeCell`, and `addr_of!` | missed |

- **Verdicts are weaker than places.** Rattle refused to compile five of the 13 crates, and the scan had called only `zmij` blocked.
- **One cause can be many places.** Without the 25 methods in `toml_writer`, the scan predicted 18 of 43.
- **The changed crates still do the same.** Under Rattle, 149 unit tests of `regex-syntax` pass and 117 of the others. Under rustc, both copies of `regex-syntax` pass the same 149 unit tests and 48 doc tests, `zmij` prints 5,987,376 random floats as before, and `foldhash` gives the same hash of them.
- **One is no drop-in**: a user of `toml_writer` has to import one more trait.

**What the scan learned from it**, from 355 crates of a few lines that were built with Rattle to find where each kind begins and ends:

- **Thirteen rules**: R134 to R136, R210, R211, R408 to R414 and R611. Four of them are about things that no crate here had, and that came out on the way: a const parameter of 128 bits (R136), a constant that holds a raw pointer (R410), a thread local that holds a file or a function pointer (R412) and a repeat of a constant that owns something (R413).
- **R130 covers a variable that holds a function**, and R503 a table that names other tables.

With them the scan of the untouched crates finds 47 of the 50 places that it had missed. As before, that is no measurement. On the 355 small crates it never contradicts the compiler, and it misses 17 that Rattle refuses, all of which depend on types that it can't see. The new rules find nothing in the 13 crates as changed, nor in any part of Rattle's own repository that Rattle proves.

## What rattleify can't see

It reads syntax. It knows no types and runs no compiler, so **passing a scan doesn't mean the crate compiles in Rattle**. In particular:

- **Rattle's finer limits.** The Rust dialect's README has [a list of 101 cases](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/tests/dialect/README.md#limits) that Rattle refuses. 17 of them have a rule here, some for a part of the case. Most of the others depend on types or on borrows, such as some moves out of a `Box` and some trait lookups, and a few are so rare that no rule looks for them.
- **Method lookup.** Rattle can pick another method than rustc does, with no warning. Only a build shows that.
- **What only a type checker sees.** In [the large crate](#what-rattle-made-of-a-large-crate) these were a borrow that Rattle keeps shorter than rustc does, a call that two traits could answer, and bounds such as `T: Any` or `T: 'static` that Rattle wants written out. The rules about `as_deref`, `?Sized` parameters, paths to a trait's method and `.map(ToOwned::to_owned)` are for review for the same reason: they list every place that could be refused, and some of those build.
- **Dependencies, without `--deps`.** A dependency is then sorted by a built-in list of well-known crates. A crate that isn't on the list counts as plain, even if it uses a procedural macro or calls C. `--deps` scans its source instead.
- **Which features a dependency gets.** Each dependency is scanned as any crate is, with its features left open. So what stands under a feature of a dependency doesn't count as a blocker, even if your crate turns that feature on.
- **What a build script does when it runs.** Only its text and its build dependencies are read. A script that prints its lines for Cargo through a helper of its own can't be judged, and counts as a blocker.
- **Function-like procedural macros.** `sqlx::query!(..)` looks like any `macro_rules!` call. Only derives and attributes are recognized.
- **Code that a macro writes.** Arguments that parse as expressions are checked, and so are whole items given to a macro that the crate itself defines. All of them are: a macro that keeps one item of two, by the target's word size say, gets findings for both. Anything else in a macro is checked token by token, which finds less.
- **A dependency's traits.** R127 needs to know which traits have a blanket impl behind them and which functions are generic, and the scan knows that only for the crate's own. A crate that writes `F::from(2.0)` under `F: num_traits::Float` is refused by Rattle like `num-traits` itself, and the scan doesn't say so. `build` names the rule when Rattle's error comes.
- **Methods that are missing on one type alone.** Rattle's `Box<str>` has no `leak`, its `io::Error` no `get_ref` and its `NonNull` no `offset`, while other types have methods by those names. The scan can't see the type, so it doesn't report them.
- **Names.** Some rules match a name, such as `.wait_timeout(..)`. A method of your own with that name is reported too. `OsStr`, `Path`, `CStr` and `Flatten` count as the library's only if the file imports them from it, or the path says so.
- **Which target uses what.** A package's settings go to each of its rules, so a library can get a `crate_env` entry that only its binary reads.
- **How a port's logic reaches its bindings, beyond paths.** The split follows paths that start with `crate::` or `super::`. A macro that `src/lib.rs` defines above `mod port;` is in reach of the logic without one, and isn't seen.
- **Types in a replay.** A recorded value is written for the type that the port's function declares, by that type's name. A type alias of the port's own isn't followed, so its cases are left out.

## Roadmap

`scan` and `init` are the first steps of a path from a Rust crate to a proved Rattle crate. With Rust Anything in front, the path starts in any language that it ports from.

1. `rattleify scan`: what stands in the way (done)
2. `rattleify init`: write the Bazel files (done)
3. Ports made with Rust Anything: judge and set up the logic, replay the recording under Rattle, join a port of C under a C program (done)
4. Stand-ins for `serde_json` and `serde`, for the ports whose logic passes JSON values around (done)
5. A way through for the other outside crates that ports name, such as `regex`, `indexmap` and `rayon`, and for a port that depends on another port
6. `rattleify build`: build without proofs, then with them, run the tests, and report which crates are proved safe (done)
7. `rattleify diff`: for a crate with no recording, run the rustc build and the Rattle build on the same inputs and compare, since overflow and panics behave differently
8. `rattleify prove`: help an agent move chosen functions to plain Rattle and prove contracts for them

`build` and the steps after it need Rattle itself, which runs only on x86-64 Linux.

## Development

```sh
cargo test       # unit tests, and the built binary on the crates in tests/fixtures
cargo clippy --all-targets -- -D warnings
cargo test --manifest-path tests/shim/Cargo.toml    # the serde_json stand-in against the real crate
```

To add a scan rule, give it an entry in `src/rules.rs` that cites Rattle's docs, report it from `src/source.rs`, `src/manifest.rs` or `src/build_script.rs`, and add a case to the tests. The Bazel rules that `scan` shows and `init` writes both come from `src/bazel.rs`. `build` is in `src/build.rs`: it reads Bazel's build event file, and `tests/build` has recordings of real ones for its tests. A port is told from another crate and split in `src/port.rs`, and its recording becomes tests in `src/replay.rs`. The stand-ins are in `shims/`, and `src/standin.rs` lists their files for `init`.

GitHub runs the tests on Linux and Windows for every push, with the newest stable Rust and with the oldest that `Cargo.toml` allows, and compares the stand-in with the real `serde_json`. The workflows are in `.github/workflows`.

## License

Copyright 2026 mountainment.

Licensed under the [Apache License, Version 2.0](LICENSE).

rattleify's rules summarize the documentation of [Rattle](https://github.com/anthropics/rattle), and the module files that `init` writes follow Rattle's example in `rattle/tests/outside`. Rattle is copyright Anthropic PBC and is licensed under the Apache License, Version 2.0 as well.
