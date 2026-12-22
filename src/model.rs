//! What a scan produces.

use crate::rules::{self, Severity};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    /// What was found, in a few words.
    pub message: String,
    /// The file, relative to the crate, with forward slashes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    /// The `cfg` conditions that it depends on, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// It is in test code, so it doesn't stop the crate itself.
    pub test_only: bool,
    /// The line of the `fn` that it is inside, if it is in a function. Rattle reports a
    /// failed proof there, not at the `unsafe` that the function holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<usize>,
    /// For a port: whether it is about the logic or the bindings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
}

/// The two halves of a port that Rust Anything made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// `src/port.rs` and the crate's own modules below it, which Rattle is to build.
    Logic,
    /// The rest, which ties the logic to the original language and stays with Cargo.
    Bindings,
}

impl Finding {
    pub fn new(rule: &'static str, message: impl Into<String>) -> Finding {
        Finding {
            rule,
            severity: rules::rule(rule).severity,
            message: message.into(),
            file: None,
            line: None,
            column: None,
            when: None,
            test_only: false,
            within: None,
            part: None,
        }
    }

    /// Whether this one alone keeps the crate from building in Rattle.
    pub fn blocks(&self) -> bool {
        self.severity == Severity::Blocker && !self.test_only && self.when.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyKind {
    Normal,
    Dev,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyClass {
    /// It is a procedural macro, or brings one in.
    ProcMacro,
    /// It wraps foreign code.
    Foreign,
    /// Nothing is known against it, but it still has to be brought in by hand.
    Plain,
    /// A crate in this repository.
    Local,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dependency {
    /// The package's name.
    pub name: String,
    /// The name in `Cargo.toml`, which the code calls it by.
    #[serde(skip)]
    pub key: String,
    /// That name, if it isn't the package's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename: Option<String>,
    /// Where a path dependency is.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
    pub kind: DependencyKind,
    pub class: DependencyClass,
    /// Why it has that class.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub optional: bool,
    /// The features that the package asks of it.
    #[serde(skip)]
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Something here can't be built by Rattle as it is.
    Blocked,
    /// Nothing known stops it, but there is work to do first.
    NeedsWork,
    /// Nothing was found against it.
    NoKnownBlockers,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Blocked => "BLOCKED",
            Verdict::NeedsWork => "NEEDS WORK",
            Verdict::NoKnownBlockers => "NO KNOWN BLOCKERS",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Target {
    /// `lib` or `bin`.
    pub kind: &'static str,
    pub name: String,
    pub root: String,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Stats {
    pub files: usize,
    pub lines: usize,
    /// Items that a false `cfg` erases on Rattle's target.
    pub erased_items: usize,
}

/// An outside crate that a port's logic names.
#[derive(Debug, Serialize)]
pub struct OutsideCrate {
    /// The name that the code calls it by.
    pub name: String,
    /// The first place that names it.
    pub first: String,
    /// Whether `rattleify init` writes a stand-in for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stand_in: bool,
}

/// The recording of the original program that Rust Anything keeps with a port.
#[derive(Debug, Serialize)]
pub struct Recording {
    pub file: &'static str,
    pub cases: usize,
    /// How many of them `init` writes as tests of the logic.
    pub replayed: usize,
    /// How many test functions those make.
    pub tests: usize,
    /// Why the other cases aren't replayed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
}

/// Recorded cases that `init` leaves out, for one reason.
#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub reason: String,
    pub cases: usize,
}

/// What a scan says about a port that Rust Anything made.
#[derive(Debug, Serialize)]
pub struct PortReport {
    pub made_with: &'static str,
    /// The original's language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The file or folder that was ported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    /// How the bindings reach the original language, such as `napi` or `c-abi`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<String>,
    /// The crate's modules that make up the logic: `port`, and its own modules below it.
    pub modules: Vec<String>,
    pub files: Vec<String>,
    pub lines: usize,
    pub outside_crates: Vec<OutsideCrate>,
    /// Plain types that `src/lib.rs` defines and the logic uses. `init` repeats them in the
    /// logic's root.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_types: Vec<String>,
    /// The file that `init` writes as the root of the logic's crate.
    pub root: &'static str,
    /// What the bindings alone come to. The crate's `verdict` is the logic's.
    pub bindings: Verdict,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<Recording>,
}

#[derive(Debug, Serialize)]
pub struct CrateReport {
    pub name: String,
    /// The crate's folder, as it was given.
    pub path: String,
    pub edition: String,
    /// For a port, this is the verdict on its logic.
    pub verdict: Verdict,
    /// It is a port that Rust Anything made, and this is how it divides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<PortReport>,
    pub targets: Vec<Target>,
    pub findings: Vec<Finding>,
    pub dependencies: Vec<Dependency>,
    /// Packages in `Cargo.lock` that come from outside the workspace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_packages: Option<usize>,
    /// The rules of its `BUILD.bazel`, which `rattleify init` writes.
    pub build_rules: String,
    pub stats: Stats,
}

impl CrateReport {
    /// Whether a finding counts toward the verdict: for a port, only the logic's do.
    pub fn judged(&self, finding: &Finding) -> bool {
        self.port.is_none() || finding.part != Some(Part::Bindings)
    }

    pub fn decide(&mut self) {
        let verdict = |part: Option<Part>, dependencies: bool| {
            let mut own = self
                .findings
                .iter()
                .filter(|finding| part.is_none() || finding.part == part);
            if own.clone().any(Finding::blocks) {
                Verdict::Blocked
            } else if dependencies || own.any(|finding| finding.severity != Severity::Info) {
                Verdict::NeedsWork
            } else {
                Verdict::NoKnownBlockers
            }
        };
        let has_dependencies = !self.dependencies.is_empty();
        if self.port.is_some() {
            // The logic's outside crates are findings of their own.
            self.verdict = verdict(Some(Part::Logic), false);
            let bindings = verdict(Some(Part::Bindings), has_dependencies);
            if let Some(port) = &mut self.port {
                port.bindings = bindings;
            }
        } else {
            self.verdict = verdict(None, has_dependencies);
        }
    }
}

/// One rule that blocks a dependency.
#[derive(Debug, Serialize)]
pub struct Blocker {
    pub rule: &'static str,
    pub places: usize,
    /// The first place, as a scan of the dependency prints it.
    pub first: String,
}

/// A crate that the scanned crates depend on, and what a scan of it found.
#[derive(Debug, Serialize)]
pub struct DependencyReport {
    /// The package's name, as Cargo has it.
    pub name: String,
    pub version: String,
    /// `registry`, `git` or `path`.
    pub source: &'static str,
    /// The folder with its source. `rattleify scan` takes it for the full report.
    pub path: String,
    /// The crates from a scanned one down to the one that asks for this one.
    pub needed_by: Vec<String>,
    pub proc_macro: bool,
    pub verdict: Verdict,
    pub blockers: Vec<Blocker>,
}

/// What `scan --deps` found below the scanned crates.
#[derive(Debug, Serialize)]
pub struct DependencyTree {
    /// The target that Cargo resolved them for.
    pub target: &'static str,
    pub blocked: usize,
    pub needs_work: usize,
    pub no_known_blockers: usize,
    /// Blocked ones first, then by name.
    pub crates: Vec<DependencyReport>,
    /// What a port depends on and Rattle's build of it doesn't need. Those aren't scanned.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOut>,
}

/// A crate that a port depends on and that `scan --deps` didn't follow.
#[derive(Debug, Serialize)]
pub struct LeftOut {
    /// The package's name, as Cargo has it.
    pub name: String,
    /// The port that depends on it.
    pub port: String,
    /// `bindings-only` if the logic doesn't name it, so that only the bindings can need it,
    /// which Cargo builds. `stand-in` if `rattleify init` writes one in its place.
    pub why: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub rattleify: &'static str,
    /// The commit of anthropics/rattle that the rules were read from.
    pub rattle_commit: &'static str,
    pub crates: Vec<CrateReport>,
    /// The crates that those depend on. Only `scan --deps` fills it in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency_tree: Option<DependencyTree>,
}

impl Report {
    /// Whether a scanned crate, or a crate that one depends on, is blocked.
    pub fn blocked(&self) -> bool {
        self.crates
            .iter()
            .any(|one| one.verdict == Verdict::Blocked)
            || self
                .dependency_tree
                .as_ref()
                .is_some_and(|tree| tree.blocked > 0)
    }
}
