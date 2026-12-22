//! `build`: builds what `init` set up, with Bazel and Rattle.
//!
//! It runs Bazel in the module's folder up to three times:
//!
//! 1. It compiles every crate without proving it. Rattle's rules give a crate the output
//!    group `code` for that, so no file has to change. An error in the code shows here,
//!    in seconds, and not behind the proofs.
//! 2. It builds as the rules say. That proves every crate whose rule doesn't say
//!    `proved = False`.
//! 3. It runs the tests.
//!
//! A pass runs only if the one before it found nothing wrong. What happened is read from
//! the build event file that Bazel writes, not from what Bazel prints.

use crate::model::Finding;
use crate::rules::{self, RATTLE_COMMIT, Severity};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

/// The macros of Rattle's `rules.bzl` that make a crate.
const LIBRARY: &str = "rattle_library";
const BINARY: &str = "rattle_binary";
/// How many of a crate's errors the text shows without `--all`, how many lines of each,
/// and how much of a line.
const ERRORS_SHOWN: usize = 3;
const LINES_SHOWN: usize = 12;
const WIDTH_SHOWN: usize = 150;

pub struct Options {
    /// The Bazel to run. Without it, `bazel`, or else `bazelisk`.
    pub bazel: Option<String>,
    /// Go on to the second pass, which proves.
    pub proofs: bool,
    /// Go on to the third pass.
    pub tests: bool,
    /// Options for each `bazel build` and `bazel test`.
    pub bazel_options: Vec<String>,
    /// A folder to keep Bazel's build event files in, with the files that they name.
    pub keep_events: Option<PathBuf>,
}

/// What the scan found in one crate, which names the rule behind an error.
#[derive(Default)]
pub struct Known {
    /// The crate's folder below the module's, with forward slashes. Empty for the
    /// module's own folder.
    pub dir: String,
    pub findings: Vec<Finding>,
    /// The crates that it depends on and that aren't in a folder of their own, by the
    /// names that the code calls them. Nothing builds one of those for Rattle.
    pub outside: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Passed,
    Failed,
    /// Something that it needs failed, so Bazel didn't get to it.
    NotBuilt,
    /// The pass didn't run, or it left this one out.
    NotRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Library,
    Binary,
}

/// One error, as Rattle or Bazel gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// The pass that it came up in: `compile`, `build` or `test`.
    pub pass: &'static str,
    /// The step that failed, such as `interface` or `theorem`.
    pub step: String,
    pub message: String,
    /// Relative to the module's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    /// The rule of rattleify that is about this, if one is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<&'static str>,
    /// Only the crate with its tests has this error, so it is in the test code.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tests_only: bool,
    /// The whole of it, as it was printed.
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Crate {
    pub label: String,
    pub name: String,
    pub kind: Kind,
    /// Whether its rule asks for proofs, which it does unless it says `proved = False`.
    pub proofs: bool,
    /// The first pass, which proves nothing.
    pub compiled: State,
    /// The same pass for the crate with its tests, which Rattle's rules make beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests_compiled: Option<State>,
    /// The second pass, as its rule says.
    pub built: State,
    /// The second pass passed, and its rule asks for proofs.
    pub proved: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Diagnostic>,
}

/// How the name of a crate's twin ends, which is the crate with its tests.
const TESTS: &str = ".tests";

impl Crate {
    /// The label of the crate with its tests.
    fn with_tests(&self) -> String {
        format!("{}{TESTS}", self.label)
    }

    /// What the report says of the crate with its tests after a pass, if that is another
    /// thing than it says of the crate.
    fn tests_row(&self, pass: &str) -> Option<(&'static str, &'static str)> {
        if errors_of(&self.errors, pass, true).next().is_some() {
            return Some(("FAILED", "the code of its tests"));
        }
        let waits = pass == "compile"
            && self.compiled == State::Passed
            && self.tests_compiled == Some(State::NotBuilt);
        waits.then_some(("not built", "its tests need something that failed"))
    }
}

/// One `#[test]` function that failed.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct FailedTest {
    pub name: String,
    /// What Rattle's runner says of it, such as `panicked`.
    pub reason: String,
    /// What it printed before that, the message of its panic among it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub output: String,
}

#[derive(Debug, Serialize)]
pub struct Test {
    pub label: String,
    /// The crate whose tests these are.
    #[serde(rename = "crate", skip_serializing_if = "Option::is_none")]
    pub crate_label: Option<String>,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<usize>,
    /// The tests that failed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailedTest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Diagnostic>,
}

#[derive(Debug, Serialize)]
pub struct Pass {
    /// `compile`, `build` or `test`.
    pub name: &'static str,
    pub command: String,
    pub exit_code: i32,
    pub seconds: u64,
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub rattleify: &'static str,
    /// The commit of anthropics/rattle that the rules were read from.
    pub rattle_commit: &'static str,
    /// The folder of `MODULE.bazel`.
    pub module_root: String,
    /// What was built, as Bazel names it.
    pub pattern: String,
    /// Every pass that ran found nothing wrong.
    pub ok: bool,
    pub passes: Vec<Pass>,
    pub crates: Vec<Crate>,
    pub tests: Vec<Test>,
    /// Errors that belong to no crate here and no test.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Diagnostic>,
    pub notes: Vec<String>,
}

// ---- What Bazel says is there ---------------------------------------------

/// One rule of the module, as `bazel query --output=streamed_jsonproto` gives it.
#[derive(Debug, Default)]
struct RuleInfo {
    label: String,
    class: String,
    /// The macro that made it, such as `rattle_library`, and the name that macro was given.
    function: String,
    generator: String,
    proved: Option<bool>,
    manual: bool,
    /// For a test of Rattle's: the crate that it runs, as `//pkg:name.tests`.
    of_crate: Option<String>,
}

fn package(label: &str) -> &str {
    label.rsplit_once(':').map_or(label, |(package, _)| package)
}

fn rules_of(query: &str) -> Vec<RuleInfo> {
    let mut rules = Vec::new();
    for line in query.lines() {
        let Ok(target) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let rule = &target["rule"];
        let Some(label) = rule["name"].as_str() else {
            continue;
        };
        let mut info = RuleInfo {
            label: label.to_string(),
            class: rule["ruleClass"].as_str().unwrap_or_default().to_string(),
            ..RuleInfo::default()
        };
        for attribute in rule["attribute"].as_array().into_iter().flatten() {
            let text = || attribute["stringValue"].as_str().map(str::to_string);
            match attribute["name"].as_str().unwrap_or_default() {
                "generator_function" => info.function = text().unwrap_or_default(),
                "generator_name" => info.generator = text().unwrap_or_default(),
                "proved" => info.proved = attribute["booleanValue"].as_bool(),
                "crate" => info.of_crate = text(),
                "tags" => {
                    info.manual = attribute["stringListValue"]
                        .as_array()
                        .is_some_and(|tags| tags.iter().any(|tag| tag == "manual"));
                }
                _ => {}
            }
        }
        rules.push(info);
    }
    rules
}

/// Whose a label is: the crate or the test that the macro behind it made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Crate(usize),
    Test(usize),
}

struct Targets {
    crates: Vec<Crate>,
    tests: Vec<Test>,
    owners: BTreeMap<String, Owner>,
}

fn targets_of(rules: &[RuleInfo]) -> Targets {
    let by_label: BTreeMap<&str, &RuleInfo> = rules
        .iter()
        .map(|rule| (rule.label.as_str(), rule))
        .collect();
    let made_by = |rule: &RuleInfo| format!("{}:{}", package(&rule.label), rule.generator);

    let mut crates = Vec::new();
    for rule in rules {
        let kind = match rule.function.as_str() {
            LIBRARY => Kind::Library,
            BINARY => Kind::Binary,
            _ => continue,
        };
        if rule.label != made_by(rule) {
            continue;
        }
        let with_tests = format!("{}{TESTS}", rule.label);
        let beside = by_label.get(with_tests.as_str());
        crates.push(Crate {
            label: rule.label.clone(),
            name: rule.generator.clone(),
            kind,
            proofs: beside
                .and_then(|beside| beside.proved)
                .or(rule.proved)
                .unwrap_or(true),
            compiled: State::NotRun,
            tests_compiled: beside.map(|_| State::NotRun),
            built: State::NotRun,
            proved: false,
            errors: Vec::new(),
        });
    }
    let crate_at = |label: &str| crates.iter().position(|one: &Crate| one.label == label);

    let mut tests = Vec::new();
    for rule in rules {
        // Bazel has every test rule's name end this way.
        if !rule.class.ends_with("_test") || rule.manual {
            continue;
        }
        let crate_label = rule
            .of_crate
            .as_deref()
            .map(|of| of.strip_suffix(TESTS).unwrap_or(of).to_string())
            .filter(|label| crate_at(label).is_some());
        tests.push(Test {
            label: rule.label.clone(),
            crate_label,
            state: State::NotRun,
            passed: None,
            failed: None,
            failures: Vec::new(),
            errors: Vec::new(),
        });
    }

    let mut owners = BTreeMap::new();
    for rule in rules {
        let made = made_by(rule);
        let owner = match rule.function.as_str() {
            LIBRARY | BINARY => crate_at(&made).map(Owner::Crate),
            _ => tests
                .iter()
                .position(|test| test.label == made || test.label == rule.label)
                .map(Owner::Test),
        };
        if let Some(owner) = owner {
            owners.insert(rule.label.clone(), owner);
        }
    }
    Targets {
        crates,
        tests,
        owners,
    }
}

// ---- What Bazel says happened ----------------------------------------------

/// A step that failed, with what it printed.
#[derive(Debug, PartialEq, Eq)]
struct Failure {
    label: String,
    step: String,
    text: String,
}

#[derive(Debug, Default)]
struct TestEvent {
    status: String,
    log: Option<String>,
}

/// What a build event file says, as far as this needs it.
#[derive(Debug, Default)]
struct Events {
    /// Each target that Bazel finished with, and whether it built.
    targets: BTreeMap<String, bool>,
    failures: Vec<Failure>,
    tests: BTreeMap<String, TestEvent>,
    /// Bazel's own `ERROR:` lines.
    errors: Vec<String>,
}

/// `RattleTheorem` is the step `theorem`.
fn step_of(mnemonic: &str) -> String {
    mnemonic
        .strip_prefix("Rattle")
        .unwrap_or(mnemonic)
        .to_lowercase()
}

/// The steps that prove. The others compile or link.
fn proves(step: &str) -> bool {
    matches!(step, "contracts" | "typing" | "theorem" | "verdict")
}

/// Text without a terminal's colors and cursor moves, which Bazel prints to a terminal
/// and records as it printed them.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\u{1b}' if chars.peek() == Some(&'[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            '\u{1b}' | '\r' => {}
            other => out.push(other),
        }
    }
    out
}

/// The file that a `file://` address names.
fn path_of(uri: &str) -> PathBuf {
    let bytes = uri.strip_prefix("file://").unwrap_or(uri).as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let (Some(high), Some(low)) = (hex(at + 1), hex(at + 2))
        {
            decoded.push((high * 16 + low) as u8);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    PathBuf::from(String::from_utf8_lossy(&decoded).into_owned())
}

fn read_events(text: &str, read: &dyn Fn(&str) -> Option<String>) -> Events {
    let mut events = Events::default();
    let mut printed = String::new();
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = &event["id"];
        if let Some(label) = id["targetCompleted"]["label"].as_str() {
            // A target that Bazel gave up on has `aborted` here, and no `completed`.
            let built = event["completed"]["success"].as_bool() == Some(true);
            *events.targets.entry(label.to_string()).or_insert(true) &= built;
        } else if id.get("actionCompleted").is_some() {
            let action = &event["action"];
            if action["success"].as_bool() == Some(true) {
                continue;
            }
            let label = action["label"]
                .as_str()
                .or(id["actionCompleted"]["label"].as_str())
                .unwrap_or_default();
            let mut text = String::new();
            for stream in ["stderr", "stdout"] {
                if let Some(said) = action[stream]["uri"].as_str().and_then(read) {
                    text.push_str(&said);
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                }
            }
            events.failures.push(Failure {
                label: label.to_string(),
                step: step_of(action["type"].as_str().unwrap_or_default()),
                text,
            });
        } else if let Some(label) = id["testSummary"]["label"].as_str() {
            let status = event["testSummary"]["overallStatus"].as_str();
            events.tests.entry(label.to_string()).or_default().status =
                status.unwrap_or_default().to_string();
        } else if let Some(label) = id["testResult"]["label"].as_str() {
            let outputs = event["testResult"]["testActionOutput"].as_array();
            let log = outputs
                .into_iter()
                .flatten()
                .find(|output| output["name"] == "test.log")
                .and_then(|output| output["uri"].as_str())
                .and_then(read);
            if log.is_some() {
                events.tests.entry(label.to_string()).or_default().log = log;
            }
        } else if id.get("progress").is_some() {
            for stream in ["stderr", "stdout"] {
                printed.push_str(event["progress"][stream].as_str().unwrap_or_default());
            }
        }
    }

    // A rule that refuses a target while Bazel analyzes it runs no step. Its words are
    // only in what Bazel printed:
    //   ERROR: /m/BUILD.bazel:3:15: in _library rule //a:heap.tests:
    //   ...
    //   Error in fail: ... are both crates named `heap`, so rename one
    let mut analyzed: Option<String> = None;
    for line in plain(&printed).lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("ERROR: ") {
            analyzed = rest.split_once(" rule ").and_then(|(before, label)| {
                let label = label.trim_end().trim_end_matches(':');
                (before.contains(": in ") && label.starts_with("//")).then(|| label.to_string())
            });
            let known = events.errors.iter().any(|error| error == rest);
            if !known && !rest.contains("Build did NOT complete") {
                events.errors.push(rest.to_string());
            }
        } else if let Some(message) = line.strip_prefix("Error in fail: ")
            && let Some(label) = analyzed.take()
        {
            events.failures.push(Failure {
                label,
                step: "analysis".to_string(),
                text: format!("error: {message}\n"),
            });
        }
    }
    events
}

/// The errors in what a failed step printed. Rattle prints them as rustc does:
///
/// ```text
/// error: not supported yet: `static mut`
///  --> app/src/lib.rs:1:12
/// ```
fn diagnostics(pass: &'static str, failure: &Failure) -> Vec<Diagnostic> {
    let new = |message: &str| Diagnostic {
        pass,
        step: failure.step.clone(),
        message: message.to_string(),
        file: None,
        line: None,
        column: None,
        rule: None,
        tests_only: false,
        text: String::new(),
    };
    let printed = plain(&failure.text);
    let mut found: Vec<Diagnostic> = Vec::new();
    let mut inside = false;
    for line in printed.lines() {
        if let Some(message) = line.strip_prefix("error: ") {
            found.push(new(message.trim()));
            inside = true;
        } else if line.starts_with("warning: ")
            || (line.starts_with("found ") && line.contains(" error"))
        {
            inside = false;
        }
        let Some(last) = found.last_mut().filter(|_| inside) else {
            continue;
        };
        last.text.push_str(line);
        last.text.push('\n');
        if last.file.is_none()
            && let Some(place) = line.trim_start().strip_prefix("--> ")
        {
            let mut parts = place.trim().rsplitn(3, ':');
            let column = parts.next().and_then(|part| part.parse().ok());
            let number = parts.next().and_then(|part| part.parse().ok());
            if let (Some(file), Some(number), Some(column)) = (parts.next(), number, column) {
                last.file = Some(file.to_string());
                last.line = Some(number);
                last.column = Some(column);
            }
        }
    }
    if found.is_empty() {
        // Not an error of the compiler's own: it was killed, or it broke.
        let said = printed.lines().find(|line| !line.trim().is_empty());
        let mut one = new(said.map_or("the step failed and printed nothing", str::trim));
        one.text = printed.clone();
        found.push(one);
    }
    for one in &mut found {
        one.text = format!("{}\n", one.text.trim_end());
    }
    found
}

// ---- The rule behind an error ---------------------------------------------

/// What Rattle says when it meets what a rule is about. Only words that one rule alone
/// explains are here: `nothing named .. is in scope` could be about anything.
const SAID: &[(&[&str], &str)] = &[
    (&["are both crates named"], "R007"),
    (&["can't read ", ".rt: No such file"], "R011"),
    (&["nothing named `proc_macro` is in scope"], "R001"),
    (&["not supported yet: `static mut`"], "R101"),
    (&["unions aren't supported yet"], "R102"),
    (
        &["no macro named `is_x86_feature_detected` is in scope"],
        "R106",
    ),
    (&["no macro named `include` is in scope"], "R107"),
    (&["no macro named `include_bytes` is in scope"], "R107"),
    (&["an `extern fn` whose ABI isn't"], "R110"),
    (&["ABIs other than \"C\""], "R110"),
    (&["statics in `extern` blocks"], "R111"),
    (&["nothing named `GlobalAlloc` is in scope"], "R113"),
    (&["nothing named `read_volatile` is in scope"], "R114"),
    (&["nothing named `write_volatile` is in scope"], "R114"),
    (&["has no method `read_volatile`"], "R114"),
    (&["has no method `write_volatile`"], "R114"),
    (&["the trait's method is `final`"], "R115"),
    (
        &["these rules are malformed, or have an unsupported fragment"],
        "R116",
    ),
    (&["`r#` can't come before this word"], "R117"),
    (&["as an argument of this trait"], "R119"),
    (
        &["an impl for `str` or a slice, of another crate's trait"],
        "R120",
    ),
    (&["doesn't implement `Any`, since"], "R123"),
    (&["a constant can't depend on a generic parameter"], "R125"),
    (
        &["types that a generic bound suggests but doesn't force"],
        "R127",
    ),
    (&["`include_str!` needs a UTF-8 file inside"], "R129"),
    (
        &["this impl applies to some of the same types as", "-for-F`"],
        "R132",
    ),
    (
        &["calls of this method on a pinned pointer aren't supported"],
        "R133",
    ),
    (&["has no member `new_unchecked`"], "R133"),
    (&["has no method `as_pin_mut`"], "R133"),
    (&["has no member `new_cyclic`"], "R204"),
    (&["has no member `increment_strong_count`"], "R204"),
    (&["has no member `decrement_strong_count`"], "R204"),
    (&["no member `from_encoded_bytes_unchecked`"], "R207"),
    (&["has no method `into_boxed_os_str`"], "R207"),
    (&["nothing named `AsyncFn"], "R208"),
    (&["nothing named `PanicInfo` is in scope"], "R208"),
    (&["nothing named `slice_from_raw_parts"], "R208"),
    (&["has no member `last_os_error`"], "R209"),
    (&["has no member `leak`"], "R209"),
    (&["has no method `compare_and_swap`"], "R209"),
    (&["has no method `trim_left"], "R209"),
    (&["has no method `trim_right"], "R209"),
    // Every type of the crate's own has what a derive asks of it, or rustc would refuse
    // the crate too.
    (&["the field `", "` doesn't implement `"], "R210"),
    (&["doesn't implement `TryFrom<"], "R211"),
    (&["has no member `try_from`"], "R211"),
    (&["no rule proves this statement"], "R401"),
    (&["which is foreign and unsafe"], "R402"),
    // An impl inside a macro's call is reported at the call, where the scan has nothing.
    (&["impl-Iterator-for-", "-count` has goals that"], "R404"),
    (&["impl-Iterator-for-", "-last` has goals that"], "R404"),
    (&["impl-Iterator-for-", "-nth` has goals that"], "R404"),
    (
        &["impl-DoubleEndedIterator-for-", "-nth_back` has goals that"],
        "R404",
    ),
    (&["the program needs `", "::unproved::"], "R405"),
    (&["this impl owes `AsPath`"], "R406"),
    (
        &["needs one of its own bound's generic methods, which leads back to it"],
        "R408",
    ),
    (&["for this static's first value"], "R409"),
    (
        &["for a constant or a static with another crate's hidden type, a cell, a raw pointer"],
        "R410",
    ),
    (&["for a cast from a number to a pointer"], "R411"),
    (
        &["for a thread local whose type has a function pointer"],
        "R412",
    ),
    (&["can't state what this thread local holds"], "R412"),
    (&["-LocalKey-access` has goals that"], "R412"),
    (
        &["for a repeat of a constant whose type may own something"],
        "R413",
    ),
    (&["for a const argument of more than 32 bits"], "R414"),
    (
        &["const parameters other than `bool`, `char` and integers"],
        "R136",
    ),
    (&["the build gives no variable of this name"], "R501"),
    (&["LocalKey`", "lacks `const_eval = True`"], "R502"),
    (&["lacks `const_eval = True`"], "R503"),
    (&["doesn't implement `ToTarget<"], "R607"),
    (&["a type parameter can't be `str`"], "R608"),
];

/// The rule that the scan reported on the error's own line, or else the rule that
/// Rattle's words name.
fn rule_for(diagnostic: &Diagnostic, known: &[Known]) -> Option<&'static str> {
    // The crate that the error's file is in, and the file's path below that crate.
    let home = || {
        let file = diagnostic.file.as_deref()?;
        let within = |one: &&Known| {
            one.dir.is_empty()
                || file
                    .strip_prefix(one.dir.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        };
        let home = known
            .iter()
            .filter(within)
            .max_by_key(|one| one.dir.len())?;
        Some((home, file[home.dir.len()..].trim_start_matches('/')))
    };
    let on_the_line = || {
        let ((home, rest), line) = (home()?, diagnostic.line?);
        // An error of a step that proves is about proof work, and one of a step that
        // compiles is about something that Rattle refuses. A step that proves says so
        // itself if it lacks a setting, so a finding about one isn't why it failed.
        let order: &[Severity] = if proves(&diagnostic.step) {
            &[Severity::Proof, Severity::Blocker]
        } else {
            &[Severity::Blocker, Severity::Setup, Severity::Review]
        };
        // A finding of another kind on the line, such as one about overflow, isn't why
        // the step failed.
        let rank = |severity: Severity| order.iter().position(|one| *one == severity);
        home.findings
            .iter()
            .filter(|finding| finding.file.as_deref() == Some(rest) && finding.line == Some(line))
            .filter_map(|finding| Some((rank(finding.severity)?, finding.rule)))
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, rule)| rule)
    };
    // Rattle reports a proof that failed at the function, and the scan reports the
    // `unsafe` inside it, some lines down.
    let in_the_function = || {
        let ((home, rest), line) = (home()?, diagnostic.line?);
        if !proves(&diagnostic.step) {
            return None;
        }
        home.findings
            .iter()
            .find(|finding| {
                finding.severity == Severity::Proof
                    && finding.file.as_deref() == Some(rest)
                    && finding.within == Some(line)
            })
            .map(|finding| finding.rule)
    };
    // A name that isn't in scope is a dependency's, if the crate has one by that name
    // that no rule builds.
    let outside = || {
        let (home, _) = home()?;
        let rest = diagnostic.message.strip_prefix("nothing named `")?;
        let name = rest.split('`').next()?;
        home.outside.iter().any(|one| one == name).then_some("R004")
    };
    on_the_line()
        .or_else(in_the_function)
        .or_else(outside)
        .or_else(|| {
            SAID.iter()
                .find(|(words, _)| words.iter().all(|word| diagnostic.message.contains(word)))
                .map(|(_, rule)| *rule)
        })
}

// ---- Running Bazel ----------------------------------------------------------

struct Bazel<'a> {
    program: String,
    module_root: &'a Path,
    options: &'a Options,
}

fn missing(program: &str) -> String {
    if program.contains(['/', '\\']) {
        return format!("there is no program `{program}`");
    }
    format!(
        "`{program}` isn't on the PATH. Rattle builds with Bazel: install Bazelisk as `bazel`, or name the program with `--bazel`."
    )
}

impl Bazel<'_> {
    /// Asks Bazel what is there. This also finds the program.
    fn query(&mut self, pattern: &str) -> Result<String, String> {
        let module_root = self.module_root;
        let ask = |program: &str| {
            Command::new(program)
                .current_dir(module_root)
                .args(["query", pattern, "--output=streamed_jsonproto"])
                .stdin(Stdio::null())
                .stderr(Stdio::inherit())
                .output()
        };
        let mut output = ask(&self.program);
        if self.options.bazel.is_none()
            && matches!(&output, Err(error) if error.kind() == io::ErrorKind::NotFound)
        {
            let other = ask("bazelisk");
            if other.is_ok() {
                self.program = "bazelisk".to_string();
                output = other;
            }
        }
        let output = output.map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => missing(&self.program),
            _ => format!("couldn't run `{}`: {error}", self.program),
        })?;
        if !output.status.success() {
            return Err(format!(
                "`{} query {pattern}` failed, so nothing was built. What Bazel said is above.",
                self.program
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Runs one `bazel build` or `bazel test`, and reads its build event file.
    fn pass(
        &self,
        name: &'static str,
        verb: &str,
        flags: &[&str],
        targets: &[String],
    ) -> Result<(Pass, Events), String> {
        let file =
            std::env::temp_dir().join(format!("rattleify-{}-{name}.json", std::process::id()));
        let _ = fs::remove_file(&file);
        let mut arguments = vec![verb.to_string(), "--keep_going".to_string()];
        arguments.extend(flags.iter().map(|flag| flag.to_string()));
        arguments.extend(self.options.bazel_options.iter().cloned());
        let shown = format!("{} {}", self.program, arguments.join(" "));
        arguments.push(format!("--build_event_json_file={}", file.display()));
        arguments.push("--".to_string());
        arguments.extend(targets.iter().cloned());

        let started = Instant::now();
        let status = Command::new(&self.program)
            .current_dir(self.module_root)
            .args(&arguments)
            .stdin(Stdio::null())
            // Standard output is for the report alone.
            .stdout(Stdio::from(io::stderr()))
            .stderr(Stdio::inherit())
            .status()
            .map_err(|error| format!("couldn't run `{}`: {error}", self.program))?;
        let seconds = started.elapsed().as_secs();
        let exit_code = status.code().unwrap_or(-1);

        let text = fs::read_to_string(&file).unwrap_or_default();
        let _ = fs::remove_file(&file);
        if let Some(folder) = &self.options.keep_events {
            fs::create_dir_all(folder)
                .and_then(|()| fs::write(folder.join(format!("{name}.json")), &text))
                .map_err(|error| format!("couldn't keep the build events: {error}"))?;
        }
        let events = read_events(&text, &|uri| {
            let path = path_of(uri);
            let said = fs::read_to_string(&path).ok()?;
            // The next build clears what a failed step printed, so that is kept too.
            if let Some(folder) = &self.options.keep_events {
                let parts: Vec<_> = path.iter().rev().take(2).collect();
                let kept: Vec<_> = parts
                    .iter()
                    .rev()
                    .map(|part| part.to_string_lossy())
                    .collect();
                let _ = fs::write(folder.join(format!("{name}-{}", kept.join("-"))), &said);
            }
            Some(said)
        });

        // 1 is a failed build, and 3 a build that passed with tests that failed. Anything
        // else that isn't 0 means that Bazel didn't get as far as building.
        if !matches!(exit_code, 0 | 1 | 3) || (exit_code != 0 && text.is_empty()) {
            let mut message = format!(
                "`{shown}` stopped with exit code {exit_code} before it could build. What Bazel said is above."
            );
            for error in events.errors.iter().take(3) {
                let _ = write!(message, "\n  {error}");
            }
            return Err(message);
        }
        Ok((
            Pass {
                name,
                command: format!("{shown} -- {}", targets.join(" ")),
                exit_code,
                seconds,
            },
            events,
        ))
    }
}

// ---- Putting it together ----------------------------------------------------

/// Bazel's name for everything at and below `path`.
fn pattern_of(module_root: &Path, path: &Path) -> String {
    let folder = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    let below = fs::canonicalize(folder).ok().and_then(|folder| {
        let root = fs::canonicalize(module_root).ok()?;
        let rest = folder.strip_prefix(&root).ok()?;
        Some(rest.to_string_lossy().replace('\\', "/"))
    });
    match below.as_deref() {
        None | Some("") => "//...".to_string(),
        Some(below) => format!("//{below}/..."),
    }
}

/// Gives each failure of a pass to the crate or the test that it belongs to.
fn hand_out(
    pass: &'static str,
    events: &Events,
    known: &[Known],
    targets: &mut Targets,
    others: &mut Vec<Diagnostic>,
) {
    for failure in &events.failures {
        let list = match targets.owners.get(&failure.label) {
            Some(Owner::Crate(at)) => &mut targets.crates[*at].errors,
            Some(Owner::Test(at)) => &mut targets.tests[*at].errors,
            None => &mut *others,
        };
        // The crate's own label, if this is the crate with its tests.
        let own = match targets.owners.get(&failure.label) {
            Some(Owner::Crate(_)) => failure.label.strip_suffix(TESTS),
            _ => None,
        };
        for mut diagnostic in diagnostics(pass, failure) {
            diagnostic.rule = rule_for(&diagnostic, known);
            if let Some(own) = own {
                diagnostic.tests_only = true;
                diagnostic.message = diagnostic.message.replace(&failure.label, own);
            }
            // A crate's steps each read its source, so each prints the same error, and so
            // does the crate with its tests.
            let same = |one: &Diagnostic| {
                one.message == diagnostic.message
                    && one.file == diagnostic.file
                    && one.line == diagnostic.line
                    && one.column == diagnostic.column
            };
            match list.iter_mut().find(|one| same(one)) {
                Some(first) if first.tests_only && !diagnostic.tests_only => *first = diagnostic,
                Some(_) => {}
                None => list.push(diagnostic),
            }
        }
    }
}

/// The errors of one pass, either those in the code that only tests use or the others.
fn errors_of<'a>(
    errors: &'a [Diagnostic],
    pass: &'a str,
    tests_only: bool,
) -> impl Iterator<Item = &'a Diagnostic> {
    errors
        .iter()
        .filter(move |one| one.pass == pass && one.tests_only == tests_only)
}

/// How a target came out of a pass that has these errors of its own.
fn state_of(events: &Events, label: &str, errors: &[Diagnostic], pass: &str) -> State {
    let tests = label.ends_with(TESTS);
    let failed = errors_of(errors, pass, false).next().is_some()
        || (tests && errors_of(errors, pass, true).next().is_some());
    match events.targets.get(label) {
        _ if failed => State::Failed,
        Some(true) => State::Passed,
        _ => State::NotBuilt,
    }
}

/// Reads what Rattle's runner printed for one test target. Each test function runs in a
/// process of its own, and what it prints comes before its line:
///
/// ```text
/// panicked at wrong/src/lib.rs:11:9:
/// assertion `left == right` failed
/// FAILED  wrong::tests::doubles: panicked
/// ok      wrong::tests::one_from_nothing
/// 1 passed, 1 failed
/// ```
fn read_log(log: &str, test: &mut Test) {
    // Bazel's own lines come first, down to a line of dashes.
    let after = log
        .lines()
        .position(|line| line.len() > 20 && line.bytes().all(|byte| byte == b'-'))
        .map_or(0, |at| at + 1);
    let mut printed: Vec<&str> = Vec::new();
    for line in log.lines().skip(after) {
        if let Some(failure) = line.strip_prefix("FAILED  ") {
            let (name, reason) = failure.split_once(": ").unwrap_or((failure, ""));
            // `timeout` runs each test, and says this of any that a signal ended.
            printed.retain(|line| *line != "timeout: the monitored command dumped core");
            test.failures.push(FailedTest {
                name: name.trim().to_string(),
                reason: reason.trim().to_string(),
                output: printed.iter().map(|line| format!("{line}\n")).collect(),
            });
            printed.clear();
        } else if line.starts_with("ok      ") || line.starts_with("ignored ") {
            printed.clear();
        } else if let Some((passed, failed)) = line
            .strip_suffix(" failed")
            .and_then(|rest| rest.split_once(" passed, "))
            && let (Ok(passed), Ok(failed)) = (passed.parse(), failed.parse())
        {
            test.passed = Some(passed);
            test.failed = Some(failed);
        } else {
            printed.push(line);
        }
    }
}

/// Takes a pass's results into the crates and the tests. `false` if the pass found
/// something wrong.
fn take(
    pass: &Pass,
    events: &Events,
    known: &[Known],
    targets: &mut Targets,
    outcome: &mut Outcome,
) -> bool {
    hand_out(pass.name, events, known, targets, &mut outcome.errors);
    let wrong = match pass.name {
        "compile" => {
            for one in &mut targets.crates {
                one.compiled = state_of(events, &one.label, &one.errors, "compile");
                if one.tests_compiled.is_some() {
                    let label = one.with_tests();
                    let state = state_of(events, &label, &one.errors, "compile");
                    one.tests_compiled = Some(state);
                }
            }
            let passed = |state: State| state == State::Passed;
            targets
                .crates
                .iter()
                .any(|one| !passed(one.compiled) || !one.tests_compiled.is_none_or(passed))
        }
        "build" => {
            for one in &mut targets.crates {
                one.built = state_of(events, &one.label, &one.errors, "build");
                one.proved = one.built == State::Passed && one.proofs;
            }
            for test in &mut targets.tests {
                // A test whose program didn't build can't run.
                if state_of(events, &test.label, &test.errors, "build") != State::Passed {
                    test.state = state_of(events, &test.label, &test.errors, "build");
                }
            }
            targets.crates.iter().any(|one| one.built != State::Passed)
                || targets.tests.iter().any(|test| test.state != State::NotRun)
        }
        _ => {
            for test in &mut targets.tests {
                let Some(event) = events.tests.get(&test.label) else {
                    // Bazel says nothing of a run: it didn't build, or it was left out.
                    test.state = match state_of(events, &test.label, &test.errors, "test") {
                        State::Passed => State::NotRun,
                        other => other,
                    };
                    continue;
                };
                test.state = if event.status == "PASSED" {
                    State::Passed
                } else {
                    State::Failed
                };
                read_log(event.log.as_deref().unwrap_or_default(), test);
            }
            targets
                .tests
                .iter()
                .any(|test| matches!(test.state, State::Failed | State::NotBuilt))
        }
    };
    let wrong = wrong || pass.exit_code != 0;
    let explained = !outcome.errors.is_empty()
        || targets.crates.iter().any(|one| !one.errors.is_empty())
        || targets
            .tests
            .iter()
            .any(|test| !test.errors.is_empty() || !test.failures.is_empty());
    if wrong && !explained {
        // Nothing else explains it, so Bazel's own words have to.
        for error in events.errors.iter().take(5) {
            outcome.notes.push(format!("Bazel said: {error}"));
        }
    }
    !wrong
}

pub fn run(
    module_root: &Path,
    path: &Path,
    options: &Options,
    known: &[Known],
) -> Result<Outcome, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(format!(
            "Rattle builds only on x86-64 Linux, and this is {} on {}. Run `rattleify build` there. `scan` and `init` work anywhere.",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    }
    if !module_root.join("MODULE.bazel").is_file() {
        return Err(format!(
            "no `MODULE.bazel` at or above `{}`. `rattleify init` writes one.",
            path.display()
        ));
    }
    let mut bazel = Bazel {
        program: options.bazel.clone().unwrap_or_else(|| "bazel".to_string()),
        module_root,
        options,
    };
    let pattern = pattern_of(module_root, path);
    let mut targets = targets_of(&rules_of(&bazel.query(&pattern)?));
    if targets.crates.is_empty() {
        return Err(format!(
            "`{pattern}` has no `rattle_library` and no `rattle_binary`. `rattleify init` writes them."
        ));
    }
    let mut outcome = Outcome {
        rattleify: env!("CARGO_PKG_VERSION"),
        rattle_commit: RATTLE_COMMIT,
        module_root: module_root.to_string_lossy().replace('\\', "/"),
        pattern: pattern.clone(),
        ok: false,
        passes: Vec::new(),
        crates: Vec::new(),
        tests: Vec::new(),
        errors: Vec::new(),
        notes: Vec::new(),
    };

    let code = ["--output_groups=code"];
    // Each crate by itself and with its tests, to know which of the two an error is in.
    let labels: Vec<String> = targets
        .crates
        .iter()
        .flat_map(|one| {
            let with_tests = one.tests_compiled.map(|_| one.with_tests());
            std::iter::once(one.label.clone()).chain(with_tests)
        })
        .collect();
    let (pass, events) = bazel.pass("compile", "build", &code, &labels)?;
    let mut good = take(&pass, &events, known, &mut targets, &mut outcome);
    outcome.passes.push(pass);

    if good && options.proofs {
        let (pass, events) = bazel.pass("build", "build", &[], std::slice::from_ref(&pattern))?;
        good = take(&pass, &events, known, &mut targets, &mut outcome);
        outcome.passes.push(pass);

        let tests: Vec<String> = targets
            .tests
            .iter()
            .map(|test| test.label.clone())
            .collect();
        if good && options.tests && !tests.is_empty() {
            let errors = ["--test_output=errors"];
            let (pass, events) = bazel.pass("test", "test", &errors, &tests)?;
            good = take(&pass, &events, known, &mut targets, &mut outcome);
            outcome.passes.push(pass);
        }
    }

    outcome.ok = good;
    outcome.crates = targets.crates;
    outcome.tests = targets.tests;
    Ok(outcome)
}

// ---- The report -------------------------------------------------------------

fn time(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} min {} s", seconds / 60, seconds % 60)
    }
}

fn errors_text<'e>(out: &mut String, errors: impl Iterator<Item = &'e Diagnostic>, all: bool) {
    let own: Vec<&Diagnostic> = errors.collect();
    let shown = if all { own.len() } else { ERRORS_SHOWN };
    for (at, one) in own.iter().take(shown).enumerate() {
        if at > 0 {
            out.push('\n');
        }
        let lines: Vec<&str> = one.text.lines().collect();
        let kept = if all { lines.len() } else { LINES_SHOWN };
        for line in lines.iter().take(kept) {
            // A goal of a proof can run to hundreds of characters.
            match line.char_indices().nth(WIDTH_SHOWN) {
                Some((end, _)) if !all => {
                    let _ = writeln!(out, "      {}...", &line[..end]);
                }
                _ => {
                    let _ = writeln!(out, "      {line}");
                }
            }
        }
        if lines.len() > kept {
            let _ = writeln!(out, "      ... and {} more lines", lines.len() - kept);
        }
        if let Some(id) = one.rule {
            let rule = rules::rule(id);
            crate::report::wrapped(
                out,
                "      ",
                "      ",
                &format!("This is {id}, {}. {}", rule.title, rule.fix),
            );
        }
    }
    if own.len() > shown {
        let _ = writeln!(
            out,
            "      ... and {} more errors. `--all` shows every one in full.",
            own.len() - shown
        );
    }
}

pub fn text(outcome: &Outcome, all: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "rattleify {} (unofficial). Built `{}` with Rattle in {}",
        outcome.rattleify, outcome.pattern, outcome.module_root
    );
    let width = outcome
        .crates
        .iter()
        .map(|one| one.label.len())
        .chain(outcome.tests.iter().map(|test| test.label.len()))
        .chain(
            outcome
                .crates
                .iter()
                .filter(|one| {
                    ["compile", "build"]
                        .iter()
                        .any(|pass| one.tests_row(pass).is_some())
                })
                .map(|one| one.with_tests().len()),
        )
        .max()
        .unwrap_or(0);
    let seconds = |name: &str| {
        outcome
            .passes
            .iter()
            .find(|pass| pass.name == name)
            .map(|pass| pass.seconds)
    };
    let row = |out: &mut String, word: &str, label: &str, note: &str| {
        let line = format!("  {word:9}  {label:width$}  {note}");
        let _ = writeln!(out, "{}", line.trim_end());
    };

    if let Some(seconds) = seconds("compile") {
        let _ = writeln!(out, "\nWithout proofs ({})", time(seconds));
        for one in &outcome.crates {
            let (word, note) = match one.compiled {
                State::Passed => ("compiles", ""),
                State::Failed => ("FAILED", ""),
                State::NotBuilt => ("not built", "a crate that it needs failed"),
                State::NotRun => ("not run", ""),
            };
            row(&mut out, word, &one.label, note);
            errors_text(&mut out, errors_of(&one.errors, "compile", false), all);
            if let Some((word, note)) = one.tests_row("compile") {
                row(&mut out, word, &one.with_tests(), note);
            }
            errors_text(&mut out, errors_of(&one.errors, "compile", true), all);
        }
    }

    if let Some(seconds) = seconds("build") {
        let title = if outcome.crates.iter().any(|one| one.proofs) {
            "With proofs"
        } else {
            "The whole build, which proves nothing"
        };
        let _ = writeln!(out, "\n{title} ({})", time(seconds));
        for one in &outcome.crates {
            let (word, note) = match (one.built, one.proofs) {
                (State::Passed, true) => ("proved", ""),
                (State::Passed, false) => ("built", "not proved: its rule says `proved = False`"),
                (State::Failed, _) => ("FAILED", ""),
                (State::NotBuilt, _) => ("not built", "something that it needs failed"),
                (State::NotRun, _) => ("not run", ""),
            };
            row(&mut out, word, &one.label, note);
            errors_text(&mut out, errors_of(&one.errors, "build", false), all);
            if let Some((word, note)) = one.tests_row("build") {
                row(&mut out, word, &one.with_tests(), note);
            }
            errors_text(&mut out, errors_of(&one.errors, "build", true), all);
        }
        for test in &outcome.tests {
            if test.errors.iter().any(|error| error.pass == "build") {
                row(
                    &mut out,
                    "FAILED",
                    &test.label,
                    "the program that runs the tests",
                );
                errors_text(
                    &mut out,
                    test.errors.iter().filter(|one| one.pass == "build"),
                    all,
                );
            }
        }
    }

    if let Some(seconds) = seconds("test") {
        let _ = writeln!(out, "\nTests ({})", time(seconds));
        for test in &outcome.tests {
            let counts = match (test.passed, test.failed) {
                (Some(passed), Some(failed)) => format!("{passed} passed, {failed} failed"),
                _ => String::new(),
            };
            let word = match test.state {
                State::Passed => "passed",
                State::Failed => "FAILED",
                State::NotBuilt => "not built",
                State::NotRun => "not run",
            };
            row(&mut out, word, &test.label, &counts);
            for failure in &test.failures {
                let _ = writeln!(out, "      {}: {}", failure.name, failure.reason);
                let lines: Vec<&str> = failure.output.lines().collect();
                let kept = if all { lines.len() } else { LINES_SHOWN };
                for line in lines.iter().take(kept) {
                    let _ = writeln!(out, "          {line}");
                }
                if lines.len() > kept {
                    let _ = writeln!(out, "          ... and {} more lines", lines.len() - kept);
                }
            }
            errors_text(
                &mut out,
                test.errors.iter().filter(|one| one.pass == "test"),
                all,
            );
        }
    }

    if !outcome.errors.is_empty() {
        let _ = writeln!(out, "\nErrors that belong to no crate here");
        for pass in ["compile", "build", "test"] {
            errors_text(
                &mut out,
                outcome.errors.iter().filter(|one| one.pass == pass),
                all,
            );
        }
    }
    if !outcome.notes.is_empty() {
        out.push('\n');
        for note in &outcome.notes {
            crate::report::wrapped(&mut out, "  - ", "    ", note);
        }
    }

    out.push('\n');
    let ran = |name: &str| seconds(name).is_some();
    let total = outcome.crates.len();
    let proved = outcome.crates.iter().filter(|one| one.proved).count();
    let summary = if !outcome.ok {
        match outcome.passes.last().map(|pass| pass.name) {
            Some("compile")
                if outcome.crates.iter().all(|one| one.compiled == State::Passed) =>
            {
                "Every crate compiles, but not every crate's tests do, so nothing was proved and no test ran."
            }
            Some("compile") => "Not everything compiles, so nothing was proved and no test ran.",
            Some("build") => "The build failed, so no test ran.",
            _ => "A test failed.",
        }
        .to_string()
    } else if !ran("build") {
        "Everything compiles. Nothing was proved, and no test ran.".to_string()
    } else {
        let mut said = match (proved, total) {
            (0, _) => "Everything built. Nothing was proved: no rule here asks for proofs.".into(),
            (1, 1) => "The crate built, and Rattle proved it.".to_string(),
            _ if proved == total => format!("All {total} crates built, and Rattle proved each."),
            _ => format!("All {total} crates built, and Rattle proved {proved} of them."),
        };
        said.push_str(if ran("test") {
            " The tests pass."
        } else if outcome.tests.is_empty() {
            " There are no tests."
        } else {
            " The tests didn't run."
        });
        said
    };
    crate::report::wrapped(&mut out, "", "", &summary);
    if proved > 0 {
        crate::report::wrapped(
            &mut out,
            "",
            "",
            "For a `.rs` file, proved means memory safe and no more: the code may still panic, run forever or give a wrong answer.",
        );
    }
    out
}

#[cfg(test)]
mod tests;
