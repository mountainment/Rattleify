//! Runs the built `rattleify` on the crates in `tests/fixtures`.

use serde_json::Value;
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rattleify"))
        .args(arguments)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
        .output()
        .expect("rattleify runs")
}

/// Scans a fixture and gives the exit code and the report.
fn scan(fixture: &str) -> (i32, Value) {
    let output = run(&["scan", fixture, "--json"]);
    let report = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "no JSON ({error}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code().expect("an exit code"), report)
}

fn findings<'a>(one: &'a Value, rule: &str) -> Vec<&'a Value> {
    one["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["rule"] == rule)
        .collect()
}

#[test]
fn a_clean_crate_has_no_known_blockers() {
    let (code, report) = scan("clean");
    let one = &report["crates"][0];
    assert_eq!(code, 0);
    assert_eq!(one["verdict"], "no-known-blockers");
    assert_eq!(
        one["findings"].as_array().unwrap().len(),
        0,
        "{:#}",
        one["findings"]
    );
    assert_eq!(one["stats"]["files"], 1);
}

#[test]
fn a_build_script_that_only_sets_flags_doesnt_block() {
    let (code, report) = scan("probed");
    let one = &report["crates"][0];
    assert_eq!(code, 0);
    assert_eq!(one["verdict"], "needs-work");
    assert_eq!(findings(one, "R002").len(), 0, "{:#}", one["findings"]);
    let flags = findings(one, "R013");
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0]["severity"], "review");
    assert_eq!(flags[0]["file"], "build.rs");
    assert_eq!(flags[0]["message"], "`build.rs` sets 1 flag: has_fast_path");
    // The crate was read with the flag off, as Rattle would build it.
    assert_eq!(one["stats"]["erased_items"], 1);
}

#[test]
fn deps_scans_the_crates_that_a_build_needs() {
    let output = run(&["scan", "tree", "--deps", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "no JSON ({error}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    // The crate itself isn't blocked, but two of the crates that it needs are.
    assert_eq!(report["crates"][0]["verdict"], "needs-work");
    assert_eq!(output.status.code(), Some(1));

    let tree = &report["dependency_tree"];
    assert_eq!(tree["target"], "x86_64-unknown-linux-gnu");
    assert_eq!(tree["blocked"], 2);
    assert_eq!(tree["needs_work"], 1);
    assert_eq!(tree["no_known_blockers"], 0);
    // Not `tester`, which only the tests need, nor `maker`, which only a build script
    // would, nor `under`, which only the procedural macro needs.
    let crates = tree["crates"].as_array().unwrap();
    let names: Vec<&str> = crates
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["derive", "leaf", "mid"]);

    let derive = &crates[0];
    assert_eq!(derive["proc_macro"], true);
    assert_eq!(derive["needed_by"], serde_json::json!(["app"]));
    assert_eq!(derive["blockers"][0]["rule"], "R001");

    let leaf = &crates[1];
    assert_eq!(leaf["version"], "0.3.0");
    assert_eq!(leaf["source"], "path");
    assert_eq!(leaf["verdict"], "blocked");
    assert_eq!(leaf["needed_by"], serde_json::json!(["app", "mid"]));
    assert_eq!(leaf["blockers"][0]["rule"], "R101");
    assert_eq!(leaf["blockers"][0]["places"], 1);
    assert_eq!(
        leaf["blockers"][0]["first"],
        "src/lib.rs:1:1  `static mut CALLS`"
    );
    let path = leaf["path"].as_str().unwrap();
    assert!(path.ends_with("tests/fixtures/tree/leaf"), "{path}");

    let text = run(&["scan", "tree", "--deps"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains("leaf 0.3.0  BLOCKED  (needed by app > mid)"),
        "{text}"
    );
    assert!(text.contains("mid 0.2.0"), "{text}");

    // Without `--deps` nothing below the crate is looked at.
    let (code, plain) = scan("tree");
    assert_eq!(code, 0);
    assert!(plain.get("dependency_tree").is_none());
}

#[test]
fn deps_needs_a_lock_file_and_writes_none() {
    let output = run(&["scan", "clean", "--deps"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("cargo generate-lockfile"), "{said}");
    let lock = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/clean/Cargo.lock"
    );
    assert!(!std::path::Path::new(lock).exists());
}

#[test]
fn a_blocked_crate_says_why() {
    let (code, report) = scan("blocked");
    let one = &report["crates"][0];
    assert_eq!(code, 1);
    assert_eq!(one["name"], "blocked_crate");
    assert_eq!(one["verdict"], "blocked");

    // The package.
    assert_eq!(findings(one, "R002").len(), 1, "the build script");
    assert_eq!(findings(one, "R008").len(), 1, "the edition");
    assert_eq!(findings(one, "R009").len(), 1, "the features");
    assert_eq!(findings(one, "R011")[0]["file"], "src/bin/tool.rs");

    // Its code, found by following `mod` from the roots.
    let statics = findings(one, "R101");
    assert_eq!(statics.len(), 2);
    assert_eq!(statics[0]["file"], "src/state.rs");
    assert_eq!(statics[0]["line"], 1);
    assert_eq!(statics[0]["test_only"], false);
    assert_eq!(statics[1]["file"], "src/tests.rs");
    assert_eq!(statics[1]["test_only"], true);
    assert_eq!(findings(one, "R105")[0]["file"], "src/nested/deep.rs");
    assert_eq!(findings(one, "R107")[0]["file"], "src/odd/place.rs");
    assert_eq!(
        findings(one, "R108").len(),
        1,
        "one derive, and no report of its helper attribute"
    );
    assert_eq!(findings(one, "R109").len(), 0);
    assert_eq!(findings(one, "R606").len(), 1, "`mod missing;`");

    // What `cfg(windows)` marks is erased, so the union in it isn't reported.
    assert_eq!(findings(one, "R102").len(), 0);
    assert_eq!(findings(one, "R604").len(), 1);
}

#[test]
fn dependencies_are_sorted_into_kinds() {
    let (_, report) = scan("blocked");
    let one = &report["crates"][0];
    let class = |name: &str| {
        let dependencies = one["dependencies"].as_array().unwrap();
        let found = dependencies
            .iter()
            .find(|dependency| dependency["name"] == name);
        found.map(|dependency| dependency["class"].as_str().unwrap().to_string())
    };
    assert_eq!(class("serde").as_deref(), Some("proc-macro"));
    assert_eq!(class("libc").as_deref(), Some("foreign"));
    assert_eq!(class("itoa").as_deref(), Some("plain"));
    assert_eq!(
        class("tracing").as_deref(),
        Some("plain"),
        "its macro is off without default features"
    );
    assert_eq!(
        class("clean").as_deref(),
        Some("local"),
        "a path dependency, by its package's name"
    );
    assert_eq!(class("rstest").as_deref(), Some("proc-macro"));
    assert_eq!(class("winapi"), None, "only for Windows");

    let macros = findings(one, "R003");
    assert_eq!(macros.len(), 2);
    assert!(
        macros.iter().any(|finding| finding["test_only"] == true),
        "rstest is for tests"
    );
    assert_eq!(findings(one, "R005").len(), 1);

    let rules = one["build_rules"].as_str().unwrap();
    assert!(rules.contains("crate_edition = \"2021\""), "{rules}");
    assert!(
        rules.contains("crate_features = [\"default\", \"fast\"]"),
        "{rules}"
    );
}

#[test]
fn a_workspace_reports_each_member() {
    let (code, report) = scan("workspace");
    let crates = report["crates"].as_array().unwrap();
    assert_eq!(code, 1);
    assert_eq!(crates.len(), 3);

    let first = &crates[0];
    assert_eq!(first["name"], "first");
    assert_eq!(first["edition"], "2021", "inherited from the workspace");
    assert_eq!(
        first["verdict"], "blocked",
        "serde's derive comes from the workspace's table"
    );
    assert_eq!(crates[1]["name"], "second");
    assert_eq!(crates[1]["verdict"], "no-known-blockers");
    assert_eq!(crates[2]["name"], "third_crate");
    assert_eq!(
        crates[2]["verdict"], "needs-work",
        "it has dependencies and settings, but no blocker"
    );
}

#[test]
fn the_text_report_names_the_verdict() {
    let output = run(&["scan", "blocked"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("BLOCKED"), "{text}");
    assert!(text.contains("src/state.rs:1:5"), "{text}");
    assert!(text.contains("crate_edition = \"2021\""), "{text}");
}

#[test]
fn rules_can_be_looked_up() {
    let output = run(&["rules", "r101"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("static mut"));
    assert_eq!(run(&["rules", "R999"]).status.code(), Some(2));
    assert_eq!(run(&["rules"]).status.code(), Some(0));
}

#[test]
fn a_folder_with_no_manifest_is_an_error() {
    let output = run(&["scan", "blocked/src"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no Cargo.toml"));
}

#[test]
fn a_reader_that_stops_early_isnt_a_failure() {
    use std::io::Read;
    use std::process::Stdio;

    // What `rattleify scan blocked --json | head -1` does: the reader goes away, here before
    // anything is written.
    for (arguments, code) in [
        (&["scan", "blocked", "--json"][..], 1),
        (&["scan", "clean"][..], 0),
        (&["init", "workspace", "--dry-run"][..], 0),
        (&["rules"][..], 0),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rattleify"))
            .args(arguments)
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("rattleify runs");
        drop(child.stdout.take());
        let mut complaint = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut complaint)
            .unwrap();
        let status = child.wait().unwrap();
        assert_eq!(status.code(), Some(code), "{arguments:?}: {complaint}");
        assert_eq!(complaint, "", "{arguments:?}");
    }
}

#[test]
fn a_port_is_judged_by_its_logic() {
    let (code, report) = scan("port-js");
    let one = &report["crates"][0];
    let port = &one["port"];
    // The bindings need procedural macros, and the logic doesn't.
    assert_eq!(code, 0);
    assert_eq!(one["verdict"], "needs-work");
    assert_eq!(port["bindings"], "blocked");
    assert_eq!(port["made_with"], "rust-anything");
    assert_eq!(port["language"], "TypeScript");
    assert_eq!(port["original"], "src/labels.ts");
    assert_eq!(port["modules"], serde_json::json!(["port", "js"]));
    assert_eq!(
        port["files"],
        serde_json::json!(["src/js.rs", "src/port.rs", "src/port/words.rs"])
    );
    assert_eq!(port["outside_crates"][0]["name"], "serde_json");
    assert_eq!(port["outside_crates"][0]["first"], "src/port.rs:8");
    assert_eq!(port["outside_crates"][0]["stand_in"], true);

    let macros = findings(one, "R109");
    assert_eq!(macros.len(), 3);
    assert!(macros.iter().all(|finding| finding["part"] == "bindings"));
    // rattleify has a stand-in for the one crate that the logic names.
    assert!(findings(one, "R702").is_empty());
    let named = findings(one, "R703");
    assert_eq!(named.len(), 1, "{:#}", one["findings"]);
    assert_eq!(named[0]["part"], "logic");
    assert_eq!(named[0]["file"], "src/port.rs");
    assert_eq!(named[0]["severity"], "review");

    // Its rule builds the logic alone, with only the crate that the logic names.
    let rules = one["build_rules"].as_str().unwrap();
    assert!(rules.contains("root = \"src/rattle_port.rs\""), "{rules}");
    assert!(
        rules.contains("\"//rattle_stand_ins/serde_json:serde_json\""),
        "{rules}"
    );
    assert!(!rules.contains("napi"), "{rules}");
}

#[test]
fn a_ports_recording_is_counted() {
    let (code, report) = scan("port-c");
    let one = &report["crates"][0];
    let port = &one["port"];
    assert_eq!(code, 0);
    assert_eq!(port["language"], "C");
    assert_eq!(port["bridge"], "c-abi");
    assert_eq!(port["modules"], serde_json::json!(["port", "wide"]));
    // The logic takes a C struct from `src/lib.rs`, which is plain enough to come along.
    assert_eq!(port["shared_types"], serde_json::json!(["Span"]));
    assert!(findings(one, "R701").is_empty());
    assert_eq!(port["bindings"], "needs-work");
    let recording = &port["recording"];
    assert_eq!(recording["file"], "cases.jsonl");
    assert_eq!(recording["cases"], 22);
    assert_eq!(recording["replayed"], 18);
    assert_eq!(recording["tests"], 7);
    let skipped = recording["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 4, "{skipped:#?}");
    assert!(skipped.iter().all(|one| one["cases"] == 1));

    let rules = one["build_rules"].as_str().unwrap();
    assert!(
        rules.contains("unproved_tests = [\"rattle_replay\"]"),
        "{rules}"
    );
    assert!(rules.contains("name = \"tally_rs_test\""), "{rules}");
    // The unsafe code is in the bindings, so the logic owes no proof for it.
    let unsafe_code = findings(one, "R401");
    assert_eq!(unsafe_code.len(), 1);
    assert_eq!(unsafe_code[0]["part"], "bindings");
}

#[test]
fn logic_that_leans_on_its_bindings_is_blocked() {
    let (code, report) = scan("port-stray");
    let one = &report["crates"][0];
    assert_eq!(code, 1);
    assert_eq!(one["verdict"], "blocked");
    let strays = findings(one, "R701");
    assert_eq!(strays.len(), 1, "{:#}", one["findings"]);
    assert_eq!(strays[0]["message"], "`crate::limit`");
    assert_eq!(strays[0]["file"], "src/port.rs");
    assert_eq!(strays[0]["line"], 5);

    // An outside crate that has no stand-in is the user's to bring in.
    let named = findings(one, "R702");
    assert_eq!(named.len(), 1, "{:#}", one["findings"]);
    assert_eq!(named[0]["message"], "`itoa`");
    assert!(one["port"]["outside_crates"][0].get("stand_in").is_none());
    let rules = one["build_rules"].as_str().unwrap();
    assert!(rules.contains("`itoa` has no label yet"), "{rules}");
}

#[test]
fn a_port_can_be_judged_as_one_crate() {
    let output = run(&["scan", "port-js", "--whole", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let one = &report["crates"][0];
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(one["verdict"], "blocked");
    assert!(one.get("port").is_none());
    assert!(
        findings(one, "R109")
            .iter()
            .all(|finding| finding.get("part").is_none())
    );
    assert!(one["build_rules"].as_str().unwrap().contains("napi"));
}

#[test]
fn deps_follows_a_port_from_its_logic() {
    let output = run(&["scan", "port-tree", "--deps", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "no JSON ({error}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let one = &report["crates"][0];
    assert_eq!(one["port"]["outside_crates"][0]["name"], "scale");
    assert_eq!(one["port"]["bindings"], "blocked");

    // `scale`, which the logic names, and `base` below it. Not `glue` and `glue-derive`,
    // which Rattle couldn't build: only the bindings use them, and Cargo builds those.
    let tree = &report["dependency_tree"];
    let names: Vec<&str> = tree["crates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["base", "scale"]);
    assert_eq!(tree["blocked"], 0);
    assert_eq!(
        tree["crates"][0]["needed_by"],
        serde_json::json!(["units-rs", "scale"])
    );
    assert_eq!(
        tree["left_out"],
        serde_json::json!([
            {"name": "glue", "port": "units_rs", "why": "bindings-only"},
            {"name": "glue-derive", "port": "units_rs", "why": "bindings-only"},
        ])
    );
    // So nothing that the bindings need makes the exit code 1.
    assert_eq!(output.status.code(), Some(0));

    let text = run(&["scan", "port-tree", "--deps"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains(
            "  units_rs is a port, so only the crates that its logic names are followed.\n    Only its bindings use: glue, glue-derive\n"
        ),
        "{text}"
    );
    assert!(!text.contains("glue 0.3.0"), "{text}");

    // Judged as one crate, it needs all four, and two of them are blocked.
    let whole = run(&["scan", "port-tree", "--deps", "--whole", "--json"]);
    let report: Value = serde_json::from_slice(&whole.stdout).unwrap();
    let tree = &report["dependency_tree"];
    assert_eq!(tree["crates"].as_array().unwrap().len(), 4);
    assert_eq!(tree["blocked"], 2);
    assert!(tree.get("left_out").is_none());
    assert_eq!(whole.status.code(), Some(1));
}

#[test]
fn the_text_shows_a_ports_two_halves() {
    let output = run(&["scan", "port-js"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("A port of `src/labels.ts` (TypeScript) that Rust Anything made."));
    assert!(text.contains("It names 1 outside"), "{text}");
    assert!(
        text.contains("Bindings: BLOCKED, with 5 blockers."),
        "{text}"
    );
    assert!(text.contains("writes 11 of them as 6 tests"), "{text}");
    // Each case that isn't replayed is counted with its reason.
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for reason in [
        "a marker in the value isn't whole",
        "the call changed an argument or printed",
        "the original's language refused the call before the function ran",
        "`src/port.rs` has no `pub fn describe` whose types a literal can have",
    ] {
        assert!(flat.contains(reason), "{reason}: {text}");
    }
    assert!(text.contains("In the bindings, which Rattle isn't to build"));
    // A blocker of the bindings isn't listed as one of the crate's.
    assert!(!text.contains("Blockers (Rattle refuses these)"), "{text}");
}

#[test]
fn port_rules_come_as_lines_commands_or_json() {
    let lines = run(&["port-rules"]);
    assert_eq!(lines.status.code(), Some(0));
    let text = String::from_utf8_lossy(&lines.stdout).into_owned();
    assert!(
        text.contains("- The logic names no outside crate but serde_json and serde."),
        "{text}"
    );
    assert!(text.contains("`rattleify scan` checks it: R701"), "{text}");

    let commands = run(&["port-rules", "--commands", "my repo"]);
    let text = String::from_utf8_lossy(&commands.stdout).into_owned();
    let rules: Value =
        serde_json::from_slice(&run(&["port-rules", "--json"]).stdout).expect("JSON");
    let rules = rules.as_array().expect("a list");
    assert_eq!(text.lines().count(), rules.len());
    for (line, rule) in text.lines().zip(rules) {
        let rule = rule["text"].as_str().unwrap();
        assert_eq!(
            line,
            format!("rust-anything rules 'my repo' --add '{rule}'")
        );
    }
}
