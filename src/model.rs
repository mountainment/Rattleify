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

#[derive(Debug, Serialize)]
pub struct CrateReport {
    pub name: String,
    /// The crate's folder, as it was given.
    pub path: String,
    pub edition: String,
    pub verdict: Verdict,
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
    pub fn decide(&mut self) {
        let blocked = self.findings.iter().any(Finding::blocks);
        let work = self
            .findings
            .iter()
            .any(|finding| finding.severity != Severity::Info)
            || !self.dependencies.is_empty();
        self.verdict = if blocked {
            Verdict::Blocked
        } else if work {
            Verdict::NeedsWork
        } else {
            Verdict::NoKnownBlockers
        };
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
