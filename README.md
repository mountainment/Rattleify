# rattleify

**Check how ready a Rust crate is for Rattle, and set up its build.**

Unofficial. Not affiliated with or endorsed by Anthropic.

[Rattle](https://github.com/anthropics/rattle) is Anthropic's Rust-like language for verified programs. Its Rust dialect builds ordinary `.rs` files and can prove them memory safe, but it doesn't accept all of Rust, and it builds with Bazel instead of Cargo.

- **`rattleify scan`** reads a crate and tells you what stands in the way, before you install anything.
- **`rattleify init`** writes the Bazel files that the crate needs to build with Rattle.

Both need only a Rust toolchain. They don't need Rattle, Bazel or Linux, and they never run your code.

## Status

Version 0.2 has three commands: `scan`, `init` and `rules`. Building, comparing and proving are [planned](#roadmap), not written.

The files that `init` writes follow Rattle's documentation and its own example of an outside project. They pass a check of their syntax and attribute names against Rattle's rule definitions, but **no Rattle build has run on them yet**.

Rattle itself is a research preview that Anthropic doesn't maintain. Don't use it, or a port made with this tool, in production.

## Install

```sh
git clone <this repository>
cd rattleify
cargo install --path .
```

## Scan a crate

```sh
rattleify scan path/to/crate      # a package, or a workspace
rattleify scan . --all            # list every place, not the first five per rule
rattleify scan . --json           # the same report, for scripts and agents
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

Exit code 2 means the scan couldn't run, for example because there is no `Cargo.toml`. For a workspace, the exit code is 1 if any of its crates is `BLOCKED`.

A finding marked `[tests only]` or `[only with feature = ".."]` doesn't make a crate `BLOCKED`, since the crate builds without it.

A crate goes by the name that Rust code uses for it, so the package `my-crate` is reported as `my_crate`. A target can have a name of its own, as a binary often does.

### For scripts and agents

`--json` prints the whole report. Each entry of `crates` has the crate's `name`, its `verdict` and its `findings`. A finding has its `rule`, `severity` and `message`, the `file`, `line` and `column` where it has them, `test_only`, and `when` if it depends on a condition such as a feature. The JSON always lists every place, as `--all` does.

Output can be cut short, as in `rattleify scan . --json | head`. The exit code is the same either way.

### What it checks

| Rules | About |
|---|---|
| R001 to R012 | The package: procedural macro crates, build scripts, dependencies, edition, features, targets |
| R101 to R116 | Language features that Rattle lacks or refuses |
| R201 to R205 | Parts of `std` that Rattle's library lacks |
| R301 to R304 | Code that builds but runs differently |
| R401 to R404 | Code that needs proof work, or can't get a verdict |
| R501 to R503 | Settings for the crate's Bazel rule |
| R601 to R606 | Things to review by hand, and notes |

Every rule states one fact from Rattle's own documentation and links to it. The rules were read from [anthropics/rattle at commit `3237c14`](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56) (17 December 2026). Rattle will change, and this list has to follow it.

The scan follows `mod` declarations from each target's root, as rustc does. It leaves out whatever a `cfg` erases on Rattle's only target, x86-64 Linux, so code for Windows, macOS or a `target_feature` isn't reported.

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

## What rattleify can't see

It reads syntax. It knows no types and runs no compiler, so **passing a scan doesn't mean the crate compiles in Rattle**. In particular:

- **Rattle's finer limits.** The Rust dialect's README lists about a hundred cases that depend on types, such as some moves out of a `Box` and some trait lookups. None of them is checked.
- **Method lookup.** Rattle can pick another method than rustc does, with no warning. Only a build shows that.
- **Dependencies.** A dependency is sorted by a built-in list of well-known crates. A crate that isn't on the list counts as plain, even if it uses a procedural macro or calls C. Scan a dependency's source to be sure.
- **Function-like procedural macros.** `sqlx::query!(..)` looks like any `macro_rules!` call. Only derives and attributes are recognized.
- **Code that a macro writes.** Arguments that parse as expressions are checked. Anything else in a macro is checked token by token, which finds less.
- **The standard library.** Only the gaps that Rattle's docs name are checked. Its library lacks other, rarer methods too.
- **Names.** Some rules match a name, such as `.wait_timeout(..)`. A method of your own with that name is reported too.
- **Which target uses what.** A package's settings go to each of its rules, so a library can get a `crate_env` entry that only its binary reads.

## Roadmap

`scan` and `init` are the first steps of a path from a Rust crate to a proved Rattle crate:

1. `rattleify scan`: what stands in the way (done)
2. `rattleify init`: write the Bazel files (done, and waiting for its first real build)
3. `rattleify build`: build without proofs, then with them, and report which modules are proved safe
4. `rattleify diff`: run the rustc build and the Rattle build on the same inputs and compare, since overflow and panics behave differently
5. `rattleify prove`: help an agent move chosen functions to plain Rattle and prove contracts for them

Steps 3 to 5 need Rattle itself, which runs only on x86-64 Linux.

## Development

```sh
cargo test       # unit tests, and the built binary on the crates in tests/fixtures
cargo clippy --all-targets -- -D warnings
```

To add a scan rule, give it an entry in `src/rules.rs` that cites Rattle's docs, report it from `src/source.rs` or `src/manifest.rs`, and add a case to the tests. The Bazel rules that `scan` shows and `init` writes both come from `src/bazel.rs`.

## License

Copyright 2026 mountainment.

Licensed under the [Apache License, Version 2.0](LICENSE).

rattleify's rules summarize the documentation of [Rattle](https://github.com/anthropics/rattle), and the module files that `init` writes follow Rattle's example in `rattle/tests/outside`. Rattle is copyright Anthropic PBC and is licensed under the Apache License, Version 2.0 as well.
