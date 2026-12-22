# `rattleify build`, tested without Rattle

`rattleify build` reads what Bazel writes while Rattle builds a module. Rattle runs only on x86-64 Linux and takes hours to build, so the tests can't run it. They play back recordings of real builds instead.

- `sample/`: six crates of a few lines each. `good` and `app` are clean, Rattle refuses `counter` (a `static mut`) and the tests of `checks` (another), the proof of `raw` fails (an `unsafe` block), and a test of `wrong` fails.
- `record.py`: sets the sample up with `rattleify init`, builds it five times with `rattleify build`, and keeps what Bazel wrote each time
- `recorded/`: the five runs
- `bazel`: a shell script that stands in for Bazel in the tests, and plays one recorded run back

| Run | Crates | What happens |
|---|---|---|
| `refused` | all six | Rattle refuses `counter`, so the first pass stops the build |
| `untestable` | without `counter` | every crate compiles, and Rattle refuses the tests of `checks` |
| `unproved` | without `checks` | everything compiles, and the proof of `raw` fails |
| `failing` | without `raw` | everything is proved, and a test of `wrong` fails |
| `clean` | without `wrong` | nothing is wrong |

Each run's folder has what `bazel query` listed (`query.jsonl`), the build events of each pass (`compile.json`, `build.json`, `test.json`) with the exit code beside each, what a failed step or a test printed, and the report that `rattleify build` made of the real run, as JSON and as text. The lists and the events are cut down to what rattleify reads, and the machine's folders are taken out of them.

`tests/build.rs` gives `rattleify build` the fake Bazel on x86-64 Linux, and the report has to come out as it did for the real run. On other systems it checks that the command says where it runs, and that the recordings are whole.

## Recording again

After a change to what `build` reports, or for another version of Rattle. It needs x86-64 Linux, Rattle's compiler built, Bazelisk as `bazel`, and Python 3.9 or later:

```sh
cargo build --release
python3 tests/build/record.py --rattle ~/rattle/rattle --rattleify target/release/rattleify
```

The first run builds Rattle's standard library and checks its proofs, which takes a few minutes. `about.json` says which rattleify, Rattle and Bazel made the recordings.
