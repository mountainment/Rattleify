//! `rattleify build`, from the command line.
//!
//! The command needs Rattle, which runs only on x86-64 Linux, so anywhere else it can
//! only say so. On x86-64 Linux these tests give it the fake Bazel of `tests/build`,
//! which plays back what the real Bazel wrote when Rattle built `tests/build/sample`.
//! `tests/build/record.py` made those recordings, and `rattleify build` has to make of
//! each one the report that it made of the real run.

use std::path::Path;
use std::process::{Command, Output};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/build");

fn rattleify() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rattleify"))
}

fn printed(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn elsewhere_it_says_that_rattle_needs_linux() {
    let output = rattleify()
        .args(["build", "tests/fixtures/clean"])
        .output()
        .expect("rattleify runs");
    let (out, error) = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{error}");
    assert_eq!(out, "");
    assert!(
        error.contains("Rattle builds only on x86-64 Linux"),
        "{error}"
    );
    assert!(error.contains("`scan` and `init` work anywhere"), "{error}");
}

#[test]
fn every_recording_is_whole() {
    // This runs everywhere, so a recording that lost a file is noticed on any machine.
    for run in ["refused", "untestable", "unproved", "failing", "clean"] {
        let folder = Path::new(HERE).join("recorded").join(run);
        let report = std::fs::read_to_string(folder.join("report.json"))
            .unwrap_or_else(|error| panic!("{run}/report.json: {error}"));
        let report: serde_json::Value = serde_json::from_str(&report).expect("JSON");
        for pass in report["passes"].as_array().expect("passes") {
            let name = pass["name"].as_str().unwrap();
            let events = std::fs::read_to_string(folder.join(format!("{name}.json")))
                .unwrap_or_else(|error| panic!("{run}/{name}.json: {error}"));
            // Each file that an event names is beside it.
            for (at, _) in events.match_indices("file://@RECORDED@/") {
                let rest = &events[at + "file://@RECORDED@/".len()..];
                let file = &rest[..rest.find('"').expect("the end of the address")];
                assert!(
                    folder.join(file).is_file(),
                    "{run}/{name}.json names {file}"
                );
            }
            assert!(
                folder.join(format!("{name}.exit")).is_file(),
                "{run}/{name}.exit"
            );
        }
        for file in ["query.jsonl", "report.txt", "report.exit"] {
            assert!(folder.join(file).is_file(), "{run}/{file}");
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod with_the_fake_bazel {
    use super::*;
    use serde_json::Value;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    fn recorded(run: &str, file: &str) -> String {
        let path = Path::new(HERE).join("recorded").join(run).join(file);
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// A folder with the fake Bazel and what it plays back.
    fn fake(root: &Path, recording: Option<&str>) -> PathBuf {
        let folder = root.join("fake");
        match recording {
            Some(run) => copy(&Path::new(HERE).join("recorded").join(run), &folder),
            None => {
                // Bazel finds nothing here.
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join("query.jsonl"), "").unwrap();
            }
        }
        let program = folder.join("bazel");
        fs::copy(Path::new(HERE).join("bazel"), &program).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// A module with the crates of the sample that a recorded run had, as `init` would
    /// have left it, and the fake Bazel for that run.
    fn staged(test: &str, run: &str) -> (PathBuf, PathBuf) {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("build-{test}"));
        let _ = fs::remove_dir_all(&root);
        let module = root.join("module");
        fs::create_dir_all(&module).unwrap();
        let report: Value = serde_json::from_str(&recorded(run, "report.json")).unwrap();
        let mut members = Vec::new();
        for one in report["crates"].as_array().unwrap() {
            let name = one["name"].as_str().unwrap();
            copy(
                &Path::new(HERE).join("sample").join(name),
                &module.join(name),
            );
            members.push(format!("\"{name}\""));
        }
        fs::write(
            module.join("Cargo.toml"),
            format!(
                "[workspace]\nmembers = [{}]\nresolver = \"3\"\n",
                members.join(", ")
            ),
        )
        .unwrap();
        fs::write(
            module.join("MODULE.bazel"),
            "bazel_dep(name = \"rattle\")\n",
        )
        .unwrap();
        let program = fake(&root, Some(run));
        (module, program)
    }

    fn build(module: &Path, program: &Path, more: &[&str]) -> Output {
        rattleify()
            .arg("build")
            .arg(module)
            .arg("--bazel")
            .arg(program)
            .args(more)
            .output()
            .expect("rattleify runs")
    }

    /// A report without what differs from one machine or one run to the next, as
    /// `record.py` leaves it.
    fn plain_report(text: &str) -> Value {
        let mut report: Value = serde_json::from_str(text)
            .unwrap_or_else(|error| panic!("standard output isn't JSON alone: {error}\n{text}"));
        report["module_root"] = "/module".into();
        for pass in report["passes"].as_array_mut().unwrap() {
            pass["command"] = "".into();
            pass["seconds"] = 0.into();
        }
        report
    }

    fn plain_text(text: &str, module: &Path) -> String {
        let module = fs::canonicalize(module).unwrap();
        let text = text
            .replace(&*module.to_string_lossy(), "/module")
            .replacen(
                concat!("rattleify ", env!("CARGO_PKG_VERSION")),
                "rattleify VERSION",
                1,
            );
        let mut out = String::new();
        for line in text.lines() {
            let heading = [
                "Without proofs (",
                "With proofs (",
                "The whole build",
                "Tests (",
            ]
            .iter()
            .any(|start| line.starts_with(start));
            match line.rfind(" (") {
                Some(at) if heading && line.ends_with(" s)") => out.push_str(&line[..at]),
                _ => out.push_str(line),
            }
            out.push('\n');
        }
        out
    }

    /// Plays a recorded run back, and compares the report with the one of the real run.
    fn replay(run: &str) -> (Value, String) {
        let (module, program) = staged(run, run);
        let exit: i32 = recorded(run, "report.exit").trim().parse().unwrap();

        let output = build(&module, &program, &["--json"]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(exit), "{error}");
        let mut report = plain_report(&out);
        let expected: Value = serde_json::from_str(&recorded(run, "report.json")).unwrap();
        // The recording keeps the version that made it.
        report["rattleify"] = expected["rattleify"].clone();
        assert_eq!(report, expected, "the report of `{run}` as JSON");
        // What Bazel prints goes to standard error, from both of its streams.
        for line in [
            "the fake Bazel plays the compile pass back",
            "INFO: the fake Bazel plays the compile pass back",
        ] {
            assert!(error.lines().any(|one| one == line), "{error}");
        }

        let output = build(&module, &program, &[]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(exit), "{error}");
        let text = plain_text(&out, &module);
        assert_eq!(
            text,
            recorded(run, "report.txt"),
            "the report of `{run}` as text"
        );
        (report, text)
    }

    #[test]
    fn a_crate_that_rattle_refuses_stops_the_build_at_the_first_pass() {
        let (report, text) = replay("refused");
        assert_eq!(report["ok"], false);
        assert_eq!(report["passes"].as_array().unwrap().len(), 1);
        let counter = report["crates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["name"] == "counter")
            .expect("counter");
        assert_eq!(counter["compiled"], "failed");
        assert_eq!(counter["errors"][0]["rule"], "R101");
        assert_eq!(counter["errors"][0]["file"], "counter/src/lib.rs");
        assert!(text.contains("This is R101, `static mut`."), "{text}");
        assert!(text.contains("Not everything compiles"), "{text}");
    }

    #[test]
    fn a_crate_whose_tests_alone_are_refused_still_compiles() {
        let (report, text) = replay("untestable");
        assert_eq!(report["ok"], false);
        assert_eq!(report["passes"].as_array().unwrap().len(), 1);
        for one in report["crates"].as_array().unwrap() {
            assert_eq!(one["compiled"], "passed", "{one}");
            let of_tests = if one["name"] == "checks" {
                "failed"
            } else {
                "passed"
            };
            assert_eq!(one["tests_compiled"], of_tests, "{one}");
        }
        assert!(text.contains("  compiles   //checks:checks\n"), "{text}");
        assert!(
            text.contains("  FAILED     //checks:checks.tests"),
            "{text}"
        );
        assert!(text.contains("Every crate compiles, but"), "{text}");
    }

    #[test]
    fn a_proof_that_fails_stops_it_at_the_second() {
        let (report, text) = replay("unproved");
        assert_eq!(report["ok"], false);
        assert_eq!(report["passes"].as_array().unwrap().len(), 2);
        let crates = report["crates"].as_array().unwrap();
        let raw = crates.iter().find(|one| one["name"] == "raw").expect("raw");
        assert_eq!(
            (&raw["compiled"], &raw["built"]),
            (&"passed".into(), &"failed".into())
        );
        assert_eq!(raw["proved"], false);
        assert_eq!(raw["errors"][0]["step"], "theorem");
        assert_eq!(raw["errors"][0]["rule"], "R401");
        // The others were proved all the same.
        let good = crates
            .iter()
            .find(|one| one["name"] == "good")
            .expect("good");
        assert_eq!(good["proved"], true);
        assert!(text.contains("The build failed, so no test ran."), "{text}");
    }

    #[test]
    fn a_test_that_fails_is_named_with_what_it_printed() {
        let (report, text) = replay("failing");
        assert_eq!(report["ok"], false);
        assert_eq!(report["passes"].as_array().unwrap().len(), 3);
        let tests = report["tests"].as_array().unwrap();
        let wrong = tests
            .iter()
            .find(|test| test["label"] == "//wrong:wrong_test")
            .expect("wrong_test");
        assert_eq!(wrong["state"], "failed");
        assert_eq!((&wrong["passed"], &wrong["failed"]), (&1.into(), &1.into()));
        assert_eq!(wrong["failures"][0]["name"], "wrong::tests::doubles");
        assert_eq!(wrong["failures"][0]["reason"], "panicked");
        let output = wrong["failures"][0]["output"].as_str().unwrap();
        assert!(
            output.contains("assertion `left == right` failed"),
            "{output}"
        );
        assert!(text.ends_with("give a wrong answer.\n"), "{text}");
        assert!(text.contains("\nA test failed.\n"), "{text}");
    }

    #[test]
    fn a_clean_build_is_proved_and_tested() {
        let (report, text) = replay("clean");
        assert_eq!(report["ok"], true);
        for one in report["crates"].as_array().unwrap() {
            assert_eq!(one["proved"], true, "{one}");
        }
        assert_eq!(report["tests"][0]["state"], "passed");
        assert!(
            text.contains("Rattle proved each. The tests pass."),
            "{text}"
        );
    }

    #[test]
    fn the_first_pass_can_run_alone() {
        let (module, program) = staged("no-proofs", "clean");
        let output = build(&module, &program, &["--no-proofs"]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(0), "{error}");
        assert!(out.contains("\nWithout proofs ("), "{out}");
        assert!(!out.contains("With proofs"), "{out}");
        assert!(
            out.ends_with("Everything compiles. Nothing was proved, and no test ran.\n"),
            "{out}"
        );
        assert!(!error.contains("the build pass"), "{error}");
        assert!(!error.contains("the test pass"), "{error}");
    }

    #[test]
    fn the_tests_can_be_left_out() {
        // One of this run's tests fails. Left out, it can't.
        let (module, program) = staged("no-tests", "failing");
        let output = build(&module, &program, &["--no-tests", "--json"]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(0), "{error}");
        let report: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["tests"][0]["state"], "not-run");
        assert!(!error.contains("the test pass"), "{error}");
    }

    #[test]
    fn a_folder_below_the_module_and_bazels_options_reach_bazel() {
        let (module, program) = staged("below", "clean");
        let output = build(
            &module.join("good"),
            &program,
            &["--json", "--no-proofs", "--", "--jobs=3"],
        );
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(0), "{error}");
        let report: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["pattern"], "//good/...");
        let command = report["passes"][0]["command"].as_str().unwrap();
        assert!(
            command.ends_with("bazel build --keep_going --output_groups=code --jobs=3 -- //app:app //app:app.tests //good:good //good:good.tests"),
            "{command}"
        );
    }

    #[test]
    fn a_folder_that_init_hasnt_set_up_is_an_error() {
        let (module, program) = staged("no-module", "clean");
        fs::remove_file(module.join("MODULE.bazel")).unwrap();
        let output = build(&module, &program, &[]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(out, "");
        assert!(error.contains("no `MODULE.bazel`"), "{error}");
        assert!(error.contains("`rattleify init` writes one"), "{error}");
    }

    #[test]
    fn a_module_with_no_crate_of_rattles_is_an_error() {
        let (module, _) = staged("no-crates", "clean");
        let program = fake(&module.parent().unwrap().join("empty"), None);
        let output = build(&module, &program, &[]);
        let (_, error) = printed(&output);
        assert_eq!(output.status.code(), Some(2));
        assert!(
            error.contains("has no `rattle_library` and no `rattle_binary`"),
            "{error}"
        );
    }

    #[test]
    fn a_bazel_that_isnt_there_is_an_error() {
        let (module, program) = staged("no-bazel", "clean");
        let output = build(&module, &program.with_file_name("nothing"), &[]);
        let (_, error) = printed(&output);
        assert_eq!(output.status.code(), Some(2));
        assert!(error.contains("there is no program"), "{error}");
    }

    #[test]
    fn a_bazel_that_stops_early_is_an_error() {
        // The recording has no third pass, so the fake Bazel exits with 2 when asked.
        let (module, program) = staged("stops-early", "clean");
        fs::remove_file(program.with_file_name("test.json")).unwrap();
        let output = build(&module, &program, &[]);
        let (out, error) = printed(&output);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(out, "");
        assert!(
            error.contains("stopped with exit code 2 before it could build"),
            "{error}"
        );
    }
}
