//! Tests of `build` that need no Bazel: they read what Bazel would have written.
//!
//! The shapes are Bazel 9.3.1's, as it gave them for crates that `rattleify init` set
//! up and Rattle at 3237c14 built. `tests/build.rs` plays whole recordings back.

use super::*;
use serde_json::json;

/// One line of `bazel query --output=streamed_jsonproto`.
fn queried(label: &str, class: &str, made: (&str, &str), more: &[Value]) -> String {
    let mut attribute = vec![
        json!({"name": "generator_function", "type": "STRING", "stringValue": made.0}),
        json!({"name": "generator_name", "type": "STRING", "stringValue": made.1}),
    ];
    attribute.extend(more.iter().cloned());
    json!({"type": "RULE", "rule": {"name": label, "ruleClass": class, "attribute": attribute}})
        .to_string()
}

fn proved(value: bool) -> Value {
    json!({"name": "proved", "type": "BOOLEAN", "booleanValue": value, "stringValue": value.to_string()})
}

fn manual() -> Value {
    json!({"name": "tags", "type": "STRING_LIST", "stringListValue": ["manual"]})
}

/// A library with tests, a program without proofs that needs it, and two libraries more.
fn module() -> Targets {
    let library = (LIBRARY, "good");
    let test = ("rattle_test", "good_test");
    let program = (BINARY, "app");
    let of_crate = json!({"name": "crate", "type": "LABEL", "stringValue": "//good:good.tests"});
    let mut lines = vec![
        queried("//good:good", "_library", library, &[proved(true)]),
        queried(
            "//good:good.dev",
            "_dev",
            library,
            &[proved(true), manual()],
        ),
        queried(
            "//good:good.tests",
            "_library",
            library,
            &[proved(true), manual()],
        ),
        queried("//good:good_files", "filegroup", library, &[]),
        queried("//good:good_test", "_crate_test", test, &[of_crate]),
        queried("//good:good_test_harness", "_binary", test, &[proved(true)]),
        queried(
            "//good:good_test_harness.tests",
            "_library",
            test,
            &[proved(true), manual()],
        ),
        queried("//app:app", "_binary", program, &[proved(false)]),
        queried(
            "//app:app.tests",
            "_library",
            program,
            &[proved(false), manual()],
        ),
    ];
    for name in ["raw", "counter"] {
        let label = format!("//{name}:{name}");
        lines.push(queried(
            &label,
            "_library",
            (LIBRARY, name),
            &[proved(true)],
        ));
        lines.push(queried(
            &format!("{label}.tests"),
            "_library",
            (LIBRARY, name),
            &[proved(true), manual()],
        ));
    }
    targets_of(&rules_of(&lines.join("\n")))
}

fn finished(label: &str, built: bool) -> String {
    let completed = if built {
        json!({"success": true})
    } else {
        json!({"failureDetail": {"message": "rattle failed: error executing a command"}})
    };
    json!({"id": {"targetCompleted": {"label": label}}, "completed": completed}).to_string()
}

/// A step that failed. What it printed is in the file that `said` names.
fn failed(label: &str, mnemonic: &str, said: &str) -> String {
    json!({
        "id": {"actionCompleted": {"label": label, "primaryOutput": "bazel-out/x"}},
        "action": {
            "exitCode": 1,
            "label": label,
            "type": mnemonic,
            "stderr": {"name": "stderr", "uri": format!("file:///out/{said}")},
        },
    })
    .to_string()
}

fn printed(text: &str) -> String {
    json!({"id": {"progress": {"opaqueCount": 3}}, "progress": {"stderr": text}}).to_string()
}

fn ran(label: &str, status: &str, log: &str) -> [String; 2] {
    [
        json!({
            "id": {"testResult": {"label": label, "run": 1}},
            "testResult": {
                "status": status,
                "testActionOutput": [
                    {"name": "test.log", "uri": format!("file:///out/{log}")},
                    {"name": "test.xml", "uri": "file:///out/test.xml"},
                ],
            },
        })
        .to_string(),
        json!({
            "id": {"testSummary": {"label": label}},
            "testSummary": {"overallStatus": status, "totalRunCount": 1},
        })
        .to_string(),
    ]
}

const STATIC_MUT: &str = "error: not supported yet: `static mut`
 --> counter/src/lib.rs:1:12
  |
1 | static mut COUNT: u32 = 0;
  |            ^^^^^

found 1 error
";

const RAW_POINTER: &str = "error: no rule proves this statement: this makes or follows a raw pointer
 --> raw/src/lib.rs:5:15
  |
5 |     unsafe { *items.as_ptr() }
  |               ^^^^^^^^^^^^^^
    prove it by hand: give `first-read-as_ptr {l} : first-read-as_ptr-given {l, _}` in proofs/Invariants.antt

error: `first` has goals that proofs/ doesn't answer
 --> raw/src/lib.rs:1:1
  |
1 | pub fn first(items: &[u32]) -> u32 {
  | ^
      this-call : ThisCall
      args : { items : slice-RefSlice-Value N; }

found 2 errors
";

const ONE_FAILS: &str = "exec ${PAGER:-/usr/bin/less} \"$0\" || exit 1
Executing tests from //wrong:wrong_test
-----------------------------------------------------------------------------
panicked at wrong/src/lib.rs:11:9:
assertion `left == right` failed
  left: 5
 right: 4
timeout: the monitored command dumped core
FAILED  wrong::tests::doubles: panicked
ok      wrong::tests::one_from_nothing
1 passed, 1 failed
";

fn files(uri: &str) -> Option<String> {
    let said = match uri.strip_prefix("file:///out/")? {
        "static-mut" => STATIC_MUT,
        "raw-pointer" => RAW_POINTER,
        "one-fails" => ONE_FAILS,
        "two-pass" => {
            "ok      good::tests::finds_the_largest\nok      good::tests::nothing_in_nothing\n2 passed, 0 failed\n"
        }
        _ => return None,
    };
    Some(said.to_string())
}

fn events(lines: &[String]) -> Events {
    read_events(&lines.join("\n"), &files)
}

fn found(rule: &'static str, file: &str, line: usize) -> Finding {
    let mut finding = Finding::new(rule, "what the scan saw");
    finding.file = Some(file.to_string());
    finding.line = Some(line);
    finding
}

/// What a scan of those crates finds.
fn known() -> Vec<Known> {
    vec![
        Known {
            dir: "counter".to_string(),
            findings: vec![
                found("R401", "src/lib.rs", 4),
                found("R101", "src/lib.rs", 1),
            ],
            outside: Vec::new(),
        },
        Known {
            dir: "raw".to_string(),
            // R114 isn't in this file. It is here to share a line with R401.
            findings: vec![
                found("R114", "src/lib.rs", 5),
                found("R401", "src/lib.rs", 5),
            ],
            outside: Vec::new(),
        },
    ]
}

fn nothing_yet() -> Outcome {
    Outcome {
        rattleify: "0.0.0",
        rattle_commit: RATTLE_COMMIT,
        module_root: "/module".to_string(),
        pattern: "//...".to_string(),
        ok: false,
        passes: Vec::new(),
        crates: Vec::new(),
        tests: Vec::new(),
        errors: Vec::new(),
        notes: Vec::new(),
    }
}

/// Takes one pass as `run` does.
fn pass(
    name: &'static str,
    exit_code: i32,
    lines: &[String],
    all: &mut (Targets, Outcome),
) -> bool {
    let pass = Pass {
        name,
        command: format!("bazel {name}"),
        exit_code,
        seconds: 4,
    };
    let good = take(&pass, &events(lines), &known(), &mut all.0, &mut all.1);
    all.1.passes.push(pass);
    all.1.ok = good;
    good
}

fn report(all: (Targets, Outcome)) -> Outcome {
    let (targets, mut outcome) = all;
    outcome.crates = targets.crates;
    outcome.tests = targets.tests;
    outcome
}

fn crate_of<'a>(targets: &'a Targets, label: &str) -> &'a Crate {
    targets
        .crates
        .iter()
        .find(|one| one.label == label)
        .unwrap_or_else(|| panic!("no crate {label}"))
}

/// The first pass's targets, all built but the ones named.
fn compiled_but(failed: &[&str]) -> Vec<String> {
    ["good", "app", "raw", "counter"]
        .iter()
        .flat_map(|name| {
            let own = format!("//{name}:{name}");
            let twin = format!("{own}.tests");
            let fails = failed.contains(&own.as_str());
            let twin_fails = fails || failed.contains(&twin.as_str());
            [finished(&own, !fails), finished(&twin, !twin_fails)]
        })
        .collect()
}

#[test]
fn the_crates_and_their_tests_are_found() {
    let targets = module();
    let labels: Vec<&str> = targets
        .crates
        .iter()
        .map(|one| one.label.as_str())
        .collect();
    assert_eq!(
        labels,
        ["//good:good", "//app:app", "//raw:raw", "//counter:counter"]
    );
    assert_eq!(targets.crates[0].with_tests(), "//good:good.tests");
    assert_eq!(targets.crates[0].tests_compiled, Some(State::NotRun));

    let good = crate_of(&targets, "//good:good");
    assert_eq!((good.kind, good.proofs), (Kind::Library, true));
    let app = crate_of(&targets, "//app:app");
    assert_eq!((app.kind, app.proofs), (Kind::Binary, false));

    // The program that runs the tests is the test's, and isn't a crate of its own.
    assert_eq!(targets.tests.len(), 1);
    assert_eq!(targets.tests[0].label, "//good:good_test");
    assert_eq!(targets.tests[0].crate_label.as_deref(), Some("//good:good"));
    let owner = |label: &str| targets.owners.get(label).copied();
    assert_eq!(
        owner("//good:good_test_harness.tests"),
        Some(Owner::Test(0))
    );
    assert_eq!(owner("//good:good_files"), Some(Owner::Crate(0)));
    assert_eq!(owner("//app:app.tests"), Some(Owner::Crate(1)));
}

#[test]
fn an_error_in_the_code_is_reported_once_with_its_rule() {
    let mut all = (module(), nothing_yet());
    // Each step that reads the source prints the error.
    let mut lines = compiled_but(&["//counter:counter"]);
    for step in ["RattleInterface", "RattleBodies", "RattleObject"] {
        lines.push(failed("//counter:counter", step, "static-mut"));
        lines.push(failed("//counter:counter.tests", step, "static-mut"));
    }
    assert!(!pass("compile", 1, &lines, &mut all));

    let counter = crate_of(&all.0, "//counter:counter");
    assert_eq!(counter.compiled, State::Failed);
    assert_eq!(counter.errors.len(), 1);
    let error = &counter.errors[0];
    assert_eq!(error.message, "not supported yet: `static mut`");
    assert_eq!(error.file.as_deref(), Some("counter/src/lib.rs"));
    assert_eq!((error.line, error.column), (Some(1), Some(12)));
    assert_eq!((error.pass, error.step.as_str()), ("compile", "interface"));
    assert_eq!(error.rule, Some("R101"));
    assert!(
        error.text.ends_with("  |            ^^^^^\n"),
        "{}",
        error.text
    );
    assert_eq!(crate_of(&all.0, "//good:good").compiled, State::Passed);

    let text = text(&report(all), false);
    assert!(text.contains("  FAILED     //counter:counter\n"), "{text}");
    assert!(
        text.contains("      1 | static mut COUNT: u32 = 0;\n"),
        "{text}"
    );
    assert!(text.contains("This is R101, `static mut`."), "{text}");
    assert!(text.contains("  compiles   //good:good\n"), "{text}");
    assert!(text.contains("Not everything compiles"), "{text}");
    assert!(!text.contains("With proofs"), "{text}");
}

#[test]
fn an_error_in_the_tests_alone_isnt_the_crates() {
    let mut all = (module(), nothing_yet());
    let mut lines = compiled_but(&["//counter:counter.tests"]);
    lines.push(failed(
        "//counter:counter.tests",
        "RattleInterface",
        "static-mut",
    ));
    assert!(!pass("compile", 1, &lines, &mut all));
    let counter = crate_of(&all.0, "//counter:counter");
    assert_eq!(counter.compiled, State::Passed);
    assert_eq!(counter.tests_compiled, Some(State::Failed));
    assert!(counter.errors[0].tests_only);

    let text = text(&report(all), false);
    let line = |start: &str| {
        text.lines()
            .find(|line| line.starts_with(start))
            .unwrap_or_else(|| panic!("no `{start}` in {text}"))
    };
    line("  compiles   //counter:counter");
    assert!(
        line("  FAILED     //counter:counter.tests ").ends_with("  the code of its tests"),
        "{text}"
    );
    assert!(text.contains("static mut COUNT: u32 = 0;"), "{text}");
    assert!(text.contains("Every crate compiles, but"), "{text}");
}

#[test]
fn an_error_in_the_crate_and_its_twin_is_the_crates() {
    let own = "//counter:counter";
    let twin = "//counter:counter.tests";
    // The two are built at the same time, so either can fail first.
    for order in [[own, twin], [twin, own]] {
        let mut all = (module(), nothing_yet());
        let mut lines = compiled_but(&order);
        for label in order {
            lines.push(failed(label, "RattleInterface", "static-mut"));
        }
        assert!(!pass("compile", 1, &lines, &mut all));
        let counter = crate_of(&all.0, own);
        assert_eq!(counter.compiled, State::Failed);
        assert_eq!(counter.errors.len(), 1);
        assert!(!counter.errors[0].tests_only);
        let text = text(&report(all), false);
        assert!(!text.contains("counter.tests"), "{text}");
    }
}

#[test]
fn a_crate_that_waits_for_a_failed_one_isnt_called_failed() {
    let mut all = (module(), nothing_yet());
    let mut lines = compiled_but(&["//good:good", "//app:app"]);
    lines.push(failed("//good:good", "RattleInterface", "static-mut"));
    assert!(!pass("compile", 1, &lines, &mut all));
    assert_eq!(crate_of(&all.0, "//good:good").compiled, State::Failed);
    let app = crate_of(&all.0, "//app:app");
    assert_eq!(app.compiled, State::NotBuilt);
    assert!(app.errors.is_empty());
}

#[test]
fn a_proof_that_fails_names_the_rule_about_proofs() {
    let mut all = (module(), nothing_yet());
    assert!(pass("compile", 0, &compiled_but(&[]), &mut all));
    let lines = [
        finished("//good:good", true),
        finished("//good:good_test", true),
        finished("//app:app", true),
        finished("//counter:counter", true),
        failed("//raw:raw", "RattleTheorem", "raw-pointer"),
        finished("//raw:raw", false),
    ];
    assert!(!pass("build", 1, &lines, &mut all));

    let raw = crate_of(&all.0, "//raw:raw");
    assert_eq!(
        (raw.compiled, raw.built, raw.proved),
        (State::Passed, State::Failed, false)
    );
    assert_eq!(raw.errors.len(), 2);
    // The scan has a blocker and proof work on that line. A proof failed, so it is the
    // proof work.
    assert_eq!(raw.errors[0].rule, Some("R401"));
    assert_eq!(raw.errors[0].step, "theorem");
    assert_eq!(raw.errors[0].line, Some(5));
    // Nothing is known about the other one.
    assert_eq!(
        raw.errors[1].message,
        "`first` has goals that proofs/ doesn't answer"
    );
    assert_eq!(raw.errors[1].rule, None);
    assert!(
        raw.errors[1].text.contains("args : { items"),
        "{}",
        raw.errors[1].text
    );

    let good = crate_of(&all.0, "//good:good");
    assert_eq!((good.built, good.proved), (State::Passed, true));
    // Built, but its rule says `proved = False`.
    let app = crate_of(&all.0, "//app:app");
    assert_eq!((app.built, app.proved), (State::Passed, false));
    assert_eq!(all.0.tests[0].state, State::NotRun);

    let text = text(&report(all), false);
    assert!(text.contains("\nWith proofs (4 s)\n"), "{text}");
    assert!(text.contains("  proved     //good:good\n"), "{text}");
    assert!(
        text.contains(
            "  built      //app:app          not proved: its rule says `proved = False`\n"
        ),
        "{text}"
    );
    assert!(text.contains("This is R401, Unsafe code."), "{text}");
    assert!(text.contains("The build failed, so no test ran."), "{text}");
}

#[test]
fn the_same_line_under_a_step_that_compiles_is_the_blocker() {
    let failure = Failure {
        label: "//raw:raw".to_string(),
        step: "object".to_string(),
        text: RAW_POINTER.to_string(),
    };
    let first = &diagnostics("build", &failure)[0];
    assert_eq!(rule_for(first, &known()), Some("R114"));
}

#[test]
fn a_test_program_that_doesnt_build_fails_its_test() {
    let mut all = (module(), nothing_yet());
    let lines = [
        finished("//good:good", true),
        failed("//good:good_test_harness", "RattleVerdict", "raw-pointer"),
        finished("//good:good_test_harness", false),
        finished("//good:good_test", false),
        finished("//app:app", true),
        finished("//raw:raw", true),
        finished("//counter:counter", true),
    ];
    assert!(!pass("build", 1, &lines, &mut all));
    assert_eq!(all.0.tests[0].state, State::Failed);
    assert_eq!(all.0.tests[0].errors.len(), 2);
    assert_eq!(crate_of(&all.0, "//good:good").built, State::Passed);
    let text = text(&report(all), false);
    assert!(
        text.contains("  FAILED     //good:good_test   the program that runs the tests\n"),
        "{text}"
    );
}

#[test]
fn a_rule_that_refuses_a_target_is_that_crates_error() {
    // What Bazel prints to a terminal has its colors, and comes in pieces.
    let said = "\u{1b}[31m\u{1b}[1mERROR: \u{1b}[0m/m/good/BUILD.bazel:3:15: in _library rule //good:good.tests: \r\nTraceback (most recent call last):\n\tFile \"/root/external/rattle+/bazel/rules.bzl\", line 107, column 17, in _check_names\n";
    let more = "Error in fail: @@rattle+//library/heap:heap and @@//good:good.tests are both crates named `heap`, so rename one\nERROR: /m/good/BUILD.bazel:3:15: Analysis of target '//good:good.tests' (config: a7a71fd) failed\nERROR: Build did NOT complete successfully\n";
    let mut all = (module(), nothing_yet());
    let mut lines = compiled_but(&[]);
    lines.retain(|line| !line.contains("//good:good"));
    lines.extend([said, more].map(|text| printed(&text.replace("good.tests", "good"))));
    lines.extend([printed(said), printed(more)]);
    assert!(!pass("compile", 1, &lines, &mut all));

    let good = crate_of(&all.0, "//good:good");
    assert_eq!(good.compiled, State::Failed);
    assert_eq!(good.errors.len(), 1);
    assert_eq!(good.errors[0].step, "analysis");
    assert_eq!(good.errors[0].rule, Some("R007"));
    assert!(good.errors[0].message.ends_with("so rename one"));
    // The crate's own error explains the failure, so Bazel's lines aren't repeated.
    assert!(all.1.notes.is_empty(), "{:?}", all.1.notes);
}

#[test]
fn a_failure_that_nothing_explains_gets_bazels_words() {
    let mut all = (module(), nothing_yet());
    let mut lines = compiled_but(&["//raw:raw"]);
    lines.push(printed(
        "ERROR: /m/raw/BUILD.bazel:5:15: no such target '//raw:missing'\nERROR: Build did NOT complete successfully\n",
    ));
    assert!(!pass("compile", 1, &lines, &mut all));
    assert_eq!(crate_of(&all.0, "//raw:raw").compiled, State::NotBuilt);
    assert_eq!(
        all.1.notes,
        ["Bazel said: /m/raw/BUILD.bazel:5:15: no such target '//raw:missing'"]
    );
}

#[test]
fn an_error_of_no_crate_here_is_kept() {
    let mut all = (module(), nothing_yet());
    let mut lines = compiled_but(&["//good:good"]);
    lines.push(failed(
        "@@rattle+//library/std:std",
        "RattleObject",
        "static-mut",
    ));
    assert!(!pass("compile", 1, &lines, &mut all));
    assert_eq!(all.1.errors.len(), 1);
    assert_eq!(crate_of(&all.0, "//good:good").compiled, State::NotBuilt);
    let text = text(&report(all), false);
    assert!(
        text.contains("Errors that belong to no crate here"),
        "{text}"
    );
}

#[test]
fn tests_that_ran_are_counted_and_the_failed_ones_named() {
    // A second test, which the module doesn't have.
    let mut targets = module();
    targets.tests.push(Test {
        label: "//wrong:wrong_test".to_string(),
        crate_label: None,
        state: State::NotRun,
        passed: None,
        failed: None,
        failures: Vec::new(),
        errors: Vec::new(),
    });
    let mut all = (targets, nothing_yet());
    let mut lines = Vec::new();
    lines.extend(ran("//good:good_test", "PASSED", "two-pass"));
    lines.extend(ran("//wrong:wrong_test", "FAILED", "one-fails"));
    // 3 is how Bazel exits when the build passed and a test failed.
    assert!(!pass("test", 3, &lines, &mut all));

    let good = &all.0.tests[0];
    assert_eq!(
        (good.state, good.passed, good.failed),
        (State::Passed, Some(2), Some(0))
    );
    assert!(good.failures.is_empty());
    let wrong = &all.0.tests[1];
    assert_eq!(
        (wrong.state, wrong.passed, wrong.failed),
        (State::Failed, Some(1), Some(1))
    );
    assert_eq!(wrong.failures.len(), 1);
    let failure = &wrong.failures[0];
    assert_eq!(
        (failure.name.as_str(), failure.reason.as_str()),
        ("wrong::tests::doubles", "panicked")
    );
    // What the test printed is its own, and the runner's remark about the signal isn't.
    assert_eq!(
        failure.output,
        "panicked at wrong/src/lib.rs:11:9:\nassertion `left == right` failed\n  left: 5\n right: 4\n"
    );

    let text = text(&report(all), false);
    assert!(text.contains("\nTests (4 s)\n"), "{text}");
    assert!(
        text.contains("  passed     //good:good_test    2 passed, 0 failed\n"),
        "{text}"
    );
    assert!(
        text.contains("  FAILED     //wrong:wrong_test  1 passed, 1 failed\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "      wrong::tests::doubles: panicked\n          panicked at wrong/src/lib.rs:11:9:\n"
        ),
        "{text}"
    );
    assert!(text.contains("           right: 4\n"), "{text}");
    assert!(text.ends_with("A test failed.\n"), "{text}");
}

#[test]
fn a_build_that_passes_says_what_was_proved() {
    let mut all = (module(), nothing_yet());
    assert!(pass("compile", 0, &compiled_but(&[]), &mut all));
    let built: Vec<String> = [
        "//good:good",
        "//good:good_test",
        "//app:app",
        "//raw:raw",
        "//counter:counter",
    ]
    .iter()
    .map(|label| finished(label, true))
    .collect();
    assert!(pass("build", 0, &built, &mut all));
    assert!(pass(
        "test",
        0,
        &ran("//good:good_test", "PASSED", "two-pass"),
        &mut all
    ));

    let outcome = report(all);
    assert!(outcome.ok);
    let text = text(&outcome, false);
    assert!(
        text.contains("All 4 crates built, and Rattle proved 3 of them. The tests pass.\n"),
        "{text}"
    );
    assert!(
        text.contains("proved means memory safe and no more"),
        "{text}"
    );

    // States are spelled for scripts.
    let json = serde_json::to_value(&outcome).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["crates"][0]["compiled"], "passed");
    assert_eq!(json["crates"][0]["proved"], true);
    assert_eq!(json["crates"][1]["kind"], "binary");
    assert_eq!(json["crates"][1]["proved"], false);
    assert_eq!(json["tests"][0]["crate"], "//good:good");
    assert_eq!(json["tests"][0]["state"], "passed");
    assert_eq!(json["passes"][2]["name"], "test");
    assert!(json["crates"][0].get("errors").is_none());
}

#[test]
fn the_first_pass_alone_proves_nothing() {
    let mut all = (module(), nothing_yet());
    assert!(pass("compile", 0, &compiled_but(&[]), &mut all));
    let outcome = report(all);
    let json = serde_json::to_value(&outcome).unwrap();
    assert_eq!(json["crates"][0]["built"], "not-run");
    let text = text(&outcome, false);
    assert!(
        text.ends_with("Everything compiles. Nothing was proved, and no test ran.\n"),
        "{text}"
    );
}

#[test]
fn long_errors_are_cut_unless_all_are_asked_for() {
    let mut text = String::from("error: `first` has goals that proofs/ doesn't answer\n");
    for number in 0..40 {
        text.push_str(&format!("      goal {number}\n"));
    }
    let failure = Failure {
        label: "//raw:raw".to_string(),
        step: "theorem".to_string(),
        text,
    };
    let errors = diagnostics("build", &failure);
    let mut short = String::new();
    errors_text(&mut short, errors.iter(), false);
    assert!(short.contains("      goal 10\n"), "{short}");
    assert!(!short.contains("goal 11\n"), "{short}");
    assert!(short.contains("      ... and 29 more lines\n"), "{short}");
    let mut whole = String::new();
    errors_text(&mut whole, errors.iter(), true);
    assert!(whole.contains("      goal 39\n"), "{whole}");
}

#[test]
fn a_step_that_was_killed_still_says_something() {
    let failure = Failure {
        label: "//raw:raw".to_string(),
        step: "theorem".to_string(),
        text: "\nKilled\n".to_string(),
    };
    let errors = diagnostics("build", &failure);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].message, "Killed");
    assert_eq!(errors[0].file, None);

    let nothing = Failure {
        text: String::new(),
        ..failure
    };
    assert_eq!(
        diagnostics("build", &nothing)[0].message,
        "the step failed and printed nothing"
    );
}

#[test]
fn rattles_words_name_a_rule_where_the_scan_has_none() {
    let said = |message: &str| Diagnostic {
        pass: "compile",
        step: "interface".to_string(),
        message: message.to_string(),
        file: Some("elsewhere/src/lib.rs".to_string()),
        line: Some(3),
        column: Some(1),
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    let rule = |message: &str| rule_for(&said(message), &known());
    assert_eq!(rule("unions aren't supported yet"), Some("R102"));
    assert_eq!(
        rule(
            "the codegen interfaces don't describe `std::thread::local_key::LocalKey`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True`"
        ),
        Some("R502")
    );
    assert_eq!(
        rule(
            "the codegen interfaces don't describe `core::sync::atomic::plain::Atomic`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True`"
        ),
        Some("R503")
    );
    assert_eq!(
        rule("can't read plain/r011_root/src/lib.rt: No such file or directory (os error 2)"),
        Some("R011")
    );
    let unproved = "no proof can be generated yet for";
    for (said, expected) in [
        (
            "the field `a` of `S` doesn't implement `LoosePartialEq`",
            "R210",
        ),
        ("`char` doesn't implement `TryFrom<u8>`", "R211"),
        ("this type or trait has no member `try_from`", "R211"),
        (
            &format!(
                "{unproved} a generic method that needs one of its own bound's generic methods, which leads back to it"
            ),
            "R408",
        ),
        (
            &format!(
                "{unproved} a const argument of more than 32 bits in a field, an impl's header, a closure or a static; make the type or the function generic in it"
            ),
            "R414",
        ),
        (
            "`impl-H-LocalKey-access` has goals that proofs/ doesn't answer",
            "R412",
        ),
        (
            "not supported yet: const parameters other than `bool`, `char` and integers of up to 64 bits",
            "R136",
        ),
    ] {
        assert_eq!(rule(said), Some(expected), "{said}");
    }
    // These could be about anything.
    assert_eq!(rule("nothing named `Command` is in scope"), None);
    assert_eq!(rule("unknown attribute"), None);
    // Every rule that the words name is in the catalog.
    for (_, id) in SAID {
        rules::rule(id);
    }
}

#[test]
fn a_failed_proof_gets_the_rule_of_the_unsafe_inside_its_function() {
    // The scan reports the `unsafe` block on line 615, in the function of line 612.
    let mut inside = found("R401", "src/color.rs", 615);
    inside.within = Some(612);
    let mut overflow = found("R302", "src/color.rs", 613);
    overflow.within = Some(612);
    let known = [Known {
        dir: "anstyle".to_string(),
        findings: vec![overflow, inside],
        outside: Vec::new(),
    }];
    let at = |step: &str, line: usize| Diagnostic {
        pass: "build",
        step: step.to_string(),
        message: "`color-impl-DisplayBuffer-as_str` has goals that proofs/ doesn't answer"
            .to_string(),
        file: Some("anstyle/src/color.rs".to_string()),
        line: Some(line),
        column: Some(5),
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    assert_eq!(rule_for(&at("theorem", 612), &known), Some("R401"));
    // Another function's proof isn't about that block.
    assert_eq!(rule_for(&at("theorem", 640), &known), None);
    // A step that compiles doesn't fail over proof work.
    assert_eq!(rule_for(&at("bodies", 612), &known), None);
}

#[test]
fn a_name_thats_missing_is_a_dependencys_if_the_crate_has_one_by_it() {
    let known = [Known {
        dir: "app".to_string(),
        findings: Vec::new(),
        outside: vec!["unic_emoji_char".to_string()],
    }];
    let missing = |name: &str, file: &str| Diagnostic {
        pass: "compile",
        step: "interface".to_string(),
        message: format!("nothing named `{name}` is in scope"),
        file: Some(file.to_string()),
        line: Some(9),
        column: Some(13),
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    assert_eq!(
        rule_for(&missing("unic_emoji_char", "app/src/lib.rs"), &known),
        Some("R004")
    );
    assert_eq!(
        rule_for(&missing("Command", "app/src/lib.rs"), &known),
        None
    );
    // Another crate of the module doesn't depend on it.
    assert_eq!(
        rule_for(&missing("unic_emoji_char", "other/src/lib.rs"), &known),
        None
    );
}

#[test]
fn what_the_large_crate_ran_into_is_named() {
    let said = |step: &str, message: &str| Diagnostic {
        pass: "build",
        step: step.to_string(),
        message: message.to_string(),
        file: None,
        line: None,
        column: None,
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    let rule = |step: &str, message: &str| rule_for(&said(step, message), &[]);
    // A verdict's error has no place: it names the library function.
    assert_eq!(
        rule(
            "verdict",
            "the program needs `std::sync::arc::object::counts::unproved::impl-Arc-dyn-Any-Drop-Send-Sync-b::downcast`, which is foreign or which its crate's theorem leaves out"
        ),
        Some("R405")
    );
    assert_eq!(
        rule(
            "contracts",
            "this impl owes `AsPath`'s `text: Self \u{2192} List \u{2115}`; export `builder-os_str-impl-AsRef-std-path-Path-for-OsStr-text` from specs/Impls.antt"
        ),
        Some("R406")
    );
    assert_eq!(
        rule(
            "interface",
            "not supported yet: `str`, a slice or a `dyn` as an argument of this trait"
        ),
        Some("R119")
    );
    assert_eq!(
        rule(
            "interface",
            "not supported yet: an impl for `str` or a slice, of another crate's trait or with an associated type"
        ),
        Some("R120")
    );
    assert_eq!(
        rule(
            "bodies",
            "`A` doesn't implement `Any`, since `A` doesn't implement `Spelled`"
        ),
        Some("R123")
    );
    assert_eq!(
        rule(
            "bodies",
            "this type or trait has no member `from_encoded_bytes_unchecked`"
        ),
        Some("R207")
    );
    assert_eq!(
        rule(
            "bodies",
            "`OsString` has no method `into_boxed_os_str` in scope"
        ),
        Some("R207")
    );
    assert_eq!(
        rule(
            "bodies",
            "`&Str` doesn't implement `ToTarget<Target = &str>`"
        ),
        Some("R607")
    );
    // The call is refused, where the scan has nothing: its finding is at the function.
    assert_eq!(
        rule(
            "bodies",
            "a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter"
        ),
        Some("R608")
    );
    // This one could be about any type with no size.
    assert_eq!(
        rule(
            "interface",
            "this has no size, so it has to be behind a reference, or in a type such as `Box`"
        ),
        None
    );
}

#[test]
fn what_three_unseen_crates_ran_into_is_named() {
    let said = |step: &str, message: &str, line: Option<usize>| Diagnostic {
        pass: "build",
        step: step.to_string(),
        message: message.to_string(),
        file: Some("app/src/lib.rs".to_string()),
        line,
        column: None,
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    let rule = |step: &str, message: &str| rule_for(&said(step, message, None), &[]);
    assert_eq!(
        rule(
            "interface",
            "a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter"
        ),
        Some("R125")
    );
    assert_eq!(
        rule(
            "object",
            "types that a generic bound suggests but doesn't force aren't supported yet"
        ),
        Some("R127")
    );
    // An impl inside a macro's call: the error is at the call, and names the method.
    assert_eq!(
        rule(
            "theorem",
            "`biguint-iter-unnamed-constant-block-1-impl-Iterator-for-U32Digits-last` has goals that proofs/ doesn't answer"
        ),
        Some("R404")
    );
    assert_eq!(
        rule(
            "theorem",
            "`impl-DoubleEndedIterator-for-Down-nth_back` has goals that proofs/ doesn't answer"
        ),
        Some("R404")
    );
    // Any other function's goals could be about anything.
    assert_eq!(
        rule(
            "theorem",
            "`impl-Iterator-for-Down-next` has goals that proofs/ doesn't answer"
        ),
        None
    );
    // Rattle reports a bound that it can't check at the function, and the scan reports
    // the bound itself, some lines down. The words alone could be about another bound.
    let words = "the compiler can't yet check this item's statement against its source";
    assert_eq!(rule("theorem", words), None);
    let mut bound = found("R407", "src/lib.rs", 593);
    bound.within = Some(591);
    let known = [Known {
        dir: "app".to_string(),
        findings: vec![bound],
        outside: Vec::new(),
    }];
    assert_eq!(
        rule_for(&said("theorem", words, Some(591)), &known),
        Some("R407")
    );
    assert_eq!(rule_for(&said("theorem", words, Some(602)), &known), None);
}

#[test]
fn a_crate_in_the_modules_own_folder_is_found_too() {
    let known = [
        Known {
            dir: String::new(),
            findings: vec![found("R201", "src/lib.rs", 3)],
            outside: Vec::new(),
        },
        Known {
            dir: "inner".to_string(),
            findings: vec![found("R202", "src/lib.rs", 3)],
            outside: Vec::new(),
        },
    ];
    let at = |file: &str| Diagnostic {
        pass: "compile",
        step: "interface".to_string(),
        message: "nothing named `Command` is in scope".to_string(),
        file: Some(file.to_string()),
        line: Some(3),
        column: Some(5),
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    assert_eq!(rule_for(&at("src/lib.rs"), &known), Some("R201"));
    // The deepest folder that holds the file is its crate.
    assert_eq!(rule_for(&at("inner/src/lib.rs"), &known), Some("R202"));
    // A folder whose name only starts the same way isn't.
    assert_eq!(rule_for(&at("inner2/src/lib.rs"), &known), None);
}

#[test]
fn colors_and_addresses_are_read_plainly() {
    assert_eq!(
        plain("\u{1b}[31m\u{1b}[1mERROR: \u{1b}[0mit failed\r\n"),
        "ERROR: it failed\n"
    );
    assert_eq!(
        path_of("file:///home/a%20b/bazel-out/_tmp/actions/stderr-5"),
        PathBuf::from("/home/a b/bazel-out/_tmp/actions/stderr-5")
    );
    assert_eq!(path_of("file:///plain/100%"), PathBuf::from("/plain/100%"));
    assert_eq!(step_of("RattleTheorem"), "theorem");
    assert_eq!(step_of("CppCompile"), "cppcompile");
}

#[test]
fn the_pattern_is_the_folder_below_the_module() {
    let root = std::env::temp_dir().join(format!("rattleify-pattern-{}", std::process::id()));
    let inner = root.join("crates").join("core");
    fs::create_dir_all(&inner).unwrap();
    assert_eq!(pattern_of(&root, &root), "//...");
    assert_eq!(pattern_of(&root, &inner), "//crates/core/...");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_long_line_is_cut_and_errors_stand_apart() {
    let wide = format!("      ranges : {}", "x".repeat(400));
    let failure = Failure {
        label: "//raw:raw".to_string(),
        step: "theorem".to_string(),
        text: format!("error: one\n{wide}\n\nerror: two\n"),
    };
    let errors = diagnostics("build", &failure);
    let mut short = String::new();
    errors_text(&mut short, errors.iter(), false);
    let cut = format!("      {}...\n", &wide[..WIDTH_SHOWN]);
    assert_eq!(
        short,
        format!("      error: one\n{cut}\n      error: two\n")
    );
    let mut whole = String::new();
    errors_text(&mut whole, errors.iter(), true);
    assert!(whole.contains(&format!("      {wide}\n")), "{whole}");
}

/// The rule that each error of one refusal in `tests/rules/refusals.json` gets.
fn named(refusal: &Value) -> Vec<Option<&'static str>> {
    let text = |value: &Value| value.as_str().map(str::to_string);
    let number = |value: &Value| value.as_u64().map(|number| number as usize);
    let findings = refusal["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| {
            let mut found = Finding::new(rules::rule(finding["rule"].as_str().unwrap()).id, "");
            found.file = text(&finding["file"]);
            found.line = number(&finding["line"]);
            found.within = number(&finding["within"]);
            found
        })
        .collect();
    let known = [Known {
        dir: "case".to_string(),
        findings,
        outside: Vec::new(),
    }];
    refusal["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| {
            let said = Diagnostic {
                pass: "build",
                step: refusal["step"].as_str().unwrap().to_string(),
                message: error["message"].as_str().unwrap().to_string(),
                file: text(&error["file"]).map(|file| format!("case/{file}")),
                line: number(&error["line"]),
                column: None,
                rule: None,
                tests_only: false,
                text: String::new(),
            };
            rule_for(&said, &known)
        })
        .collect()
}

/// `tests/rules/check.py` builds a small crate for each rule with Rattle itself, and
/// keeps what Rattle said of each one that it refused, beside what the scan found in the
/// same crate. The rule that a case is about has to come out beside one of its errors.
#[test]
fn each_refusal_of_the_rule_check_gets_its_rule() {
    let refusals: Value =
        serde_json::from_str(include_str!("../../tests/rules/refusals.json")).unwrap();
    let refusals = refusals.as_array().unwrap();
    assert!(refusals.len() > 30, "{} refusals", refusals.len());
    let mut unnamed = Vec::new();
    for refusal in refusals {
        let named = named(refusal);
        if !named.contains(&refusal["rule"].as_str()) {
            unnamed.push(format!("{} {named:?}", refusal["case"].as_str().unwrap()));
        }
    }
    // One refusal can't be tied to its rule. A feature that the bare rule doesn't turn
    // on takes a function away, and Rattle's error is where the function is called: it
    // says nothing of features, and the scan's finding is in `Cargo.toml`. The rule that
    // `init` writes turns the feature on, so a module that `init` set up doesn't get it.
    assert_eq!(
        unnamed,
        ["r009_features [None]"],
        "the refusals whose rule no error got"
    );
}

#[test]
fn a_module_with_no_tests_says_so() {
    // `bazel test` fails where there is nothing to run, so the third pass is left out.
    let mut targets = module();
    targets.tests.clear();
    let mut all = (targets, nothing_yet());
    assert!(pass("compile", 0, &compiled_but(&[]), &mut all));
    let built: Vec<String> = ["//good:good", "//app:app", "//raw:raw", "//counter:counter"]
        .iter()
        .map(|label| finished(label, true))
        .collect();
    assert!(pass("build", 0, &built, &mut all));
    let text = text(&report(all), false);
    assert!(!text.contains("\nTests"), "{text}");
    assert!(
        text.contains("Rattle proved 3 of them. There are no tests.\n"),
        "{text}"
    );
}
