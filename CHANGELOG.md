# Changelog

## 0.5.0 (2026-12-23)

The first release since 0.3.0. There was no release 0.4.0: what it was going to have is in here.

### New

- **`rattleify build`** runs Rattle on what `init` wrote: without proofs, then with them, then the tests. It says which crates Rattle proved memory safe, and beside each of Rattle's errors which rule it falls under, with the fix. It needs x86-64 Linux, Bazel and a checkout of Rattle with its compiler built.
- **Ports from other languages.** `scan` and `init` work on the logic of a port that [Rust Anything](https://github.com/erkamyaman/rust-anything) made. `init` turns the recording of the original program into tests that Rattle runs, writes stand-ins for `serde_json` and `serde`, and with `--join` puts a port of C under a C program. `rattleify port-rules` prints rules for whoever writes the port.
- **43 more rules**, 95 in all. 82 of them are checked against Rattle's compiler with 232 small crates.
- **`init` sees more.** It writes a test target for a crate whose own macro makes its tests, and leaves test-only dependencies out for a crate that has no tests.
- **The Agent Skill** covers `build`, and hands code in other languages to Rust Anything's skill first.

### What was measured

- On 16 published crates that the rules weren't written from, Rattle stopped at 89 places, and the scan had named 23 of them beforehand. **So expect it to find about a quarter of the problems in a new crate**, and the build to find the rest. Every blocker that it named was real.
- Rattle proved 20 published crates memory safe, `clap_builder`, `num-bigint` and `regex-syntax` among them. Some built as they were, and most needed changes, which the README counts.

### Changed, if you have scripts

- R203 (a timed wait on a `Condvar`) and R205 (`Ref::map`) no longer block a crate: Rattle builds both. R601 (`#![feature(..)]`) now does.
- A port that Rust Anything made is judged by its logic alone. `--whole` judges it with its bindings, as 0.3.0 did.
- The JSON has new fields, such as `within` on a finding and `port` on a crate. None is gone.

### Limits

- The scan reads syntax and knows no types. A scan with no blocker doesn't mean that Rattle accepts the crate.
- For a `.rs` file, proved means memory safe and no more. The code may still panic, run forever or give a wrong answer.
- Rattle is a research preview that Anthropic doesn't maintain. Don't use it, or code made with this tool, in production.

## 0.3.0 (2026-12-20)

`scan`, with `--deps` for the crates that a crate depends on, `init` and `rules`, with 52 rules.
