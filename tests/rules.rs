//! Writes out the crates of `tests/rules/cases.toml` and scans them.
//!
//! `tests/rules/check.py` builds the same crates with Rattle itself, which needs x86-64
//! Linux. This half runs everywhere: the scan has to report each case's rule, and for a
//! control it mustn't.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use toml::Table;

const CASES: &str = include_str!("rules/cases.toml");

fn text<'a>(case: &'a Table, key: &str) -> Option<&'a str> {
    case.get(key).and_then(|value| value.as_str())
}

/// Writes a case as a member of the workspace in `folder`.
fn write(case: &Table, folder: &Path) {
    let name = text(case, "name").expect("a case has a name");
    let binary = text(case, "kind") == Some("bin");
    let root = text(case, "root").unwrap_or(if binary { "src/main.rs" } else { "src/lib.rs" });
    let member = folder.join("c").join(name);
    let mut files = vec![(
        root.to_string(),
        text(case, "src").expect("a case has a src"),
    )];
    if let Some(more) = case.get("files").and_then(|value| value.as_table()) {
        for (path, content) in more {
            files.push((path.clone(), content.as_str().expect("a file's text")));
        }
    }
    for (path, content) in files {
        let path = member.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let manifest = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"{}\"\npublish = false\n{}",
        text(case, "crate").unwrap_or(name),
        text(case, "edition").unwrap_or("2024"),
        text(case, "cargo").unwrap_or(""),
    );
    fs::write(member.join("Cargo.toml"), manifest).unwrap();
}

fn cases() -> Vec<Table> {
    let all: Table = CASES.parse().expect("cases.toml parses");
    all["case"]
        .as_array()
        .expect("a list of cases")
        .iter()
        .map(|case| case.as_table().expect("a case is a table").clone())
        .collect()
}

fn is_control(case: &Table) -> bool {
    case.get("control").and_then(|value| value.as_bool()) == Some(true)
}

/// What the catalog calls each rule: "blocker", "behavior" and so on.
fn severities() -> BTreeMap<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rattleify"))
        .args(["rules", "--json"])
        .output()
        .expect("rattleify runs");
    let rules: Value = serde_json::from_slice(&output.stdout).expect("the rules as JSON");
    rules
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| {
            (
                rule["id"].as_str().unwrap().to_string(),
                rule["severity"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The cases say what Rattle does, and `check.py` holds them to it. So a rule can't call
/// itself a blocker while its crate builds, which two rules did until they were tested.
#[test]
fn each_rules_severity_fits_its_cases() {
    let severities = severities();
    let cases = cases();
    let mut wrong = Vec::new();
    let mut refused = BTreeMap::new();
    for case in cases.iter().filter(|case| !is_control(case)) {
        let (Some(name), Some(rule)) = (text(case, "name"), text(case, "rule")) else {
            continue;
        };
        let severity = severities
            .get(rule)
            .unwrap_or_else(|| panic!("{name} names {rule}, which the catalog doesn't have"));
        let plain = text(case, "plain");
        *refused.entry(rule).or_insert(false) |= plain == Some("refused");
        match (severity.as_str(), plain) {
            ("blocker", Some("builds")) => {
                wrong.push(format!("{rule} is a blocker, but {name} builds as it is"));
            }
            ("behavior" | "proof" | "info", Some("refused")) => wrong.push(format!(
                "{rule} is of the kind \"{severity}\", which builds, but {name} is refused"
            )),
            _ => {}
        }
    }
    for (rule, refused) in refused {
        if severities[rule] == "blocker" && !refused {
            wrong.push(format!("{rule} is a blocker, but no case of it is refused"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_scan_reports_each_cases_rule() {
    let cases = cases();

    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rule-cases");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"c/*\"]\n",
    )
    .unwrap();
    for case in &cases {
        write(case, &folder);
    }

    let output = Command::new(env!("CARGO_BIN_EXE_rattleify"))
        .args(["scan", ".", "--json"])
        .current_dir(&folder)
        .output()
        .expect("rattleify runs");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "no JSON ({error}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let mut reported = BTreeMap::new();
    for one in report["crates"].as_array().unwrap() {
        let path = one["path"].as_str().unwrap().replace('\\', "/");
        let name = path.rsplit('/').next().unwrap().to_string();
        let rules: Vec<&str> = one["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|finding| finding["rule"].as_str().unwrap())
            .collect();
        reported.insert(name, rules);
    }

    let mut wrong = Vec::new();
    for case in &cases {
        let name = text(case, "name").unwrap();
        let Some(rule) = text(case, "rule") else {
            continue;
        };
        let rules = reported
            .get(name)
            .unwrap_or_else(|| panic!("{name} wasn't scanned"));
        let control = is_control(case);
        if rules.contains(&rule) == control {
            wrong.push(format!(
                "{name}: {rule} {} reported; the scan found {rules:?}",
                if control { "is" } else { "isn't" }
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(cases.len() >= 50, "only {} cases", cases.len());
}
