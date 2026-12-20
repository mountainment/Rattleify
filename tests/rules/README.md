# The rules, checked against Rattle

rattleify's rules were read from Rattle's documentation. This folder checks them against the compiler itself.

- `cases.toml`: a crate of a few lines for each rule that such a crate can show, and what the rule says Rattle does with it
- `check.py`: writes the crates out, scans them, builds each one with Rattle, runs the programs, and compares
- `RESULTS.md`: what the last run found

`cargo test` runs the first half on any system: the scan has to report each case's rule, and for a control it mustn't (`tests/rules.rs`).

The second half needs x86-64 Linux with Rattle's compiler built, Bazelisk as `bazel`, and Python 3.11 or later:

```sh
cargo build --release
python3 tests/rules/check.py --rattle ~/rattle/rattle --rattleify target/release/rattleify --write tests/rules/RESULTS.md
```

It exits with 1 if Rattle differs from a rule anywhere. The first run also checks Rattle's own library, which takes a few minutes. After that a run takes about a minute.

## The four builds

A case names what its rule says for up to four builds of the same crate:

| Build | The crate's Bazel rule |
|---|---|
| `plain` | nothing but the name and `std`, with `proved = False` |
| `bare` | the same, with proofs |
| `init` | what `rattleify init --unproved` writes |
| `proved` | what `rattleify init` writes, with proofs |

So a rule about a setting is tested twice: Rattle refuses the crate without the setting, and builds it with the rule that `init` writes.

## What isn't covered

13 rules need more than one small crate, and no case tests them:

- dependencies: R003, R004, R005
- build scripts: R002, R013, R014
- a library built for foreign callers: R010
- files outside `src/`: R012
- files that rattleify can't read: R605, R606
- ports: R701, R702, R703
