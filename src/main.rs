//! rattleify: checks how ready a Rust crate is for Rattle.
//!
//! Rattle is Anthropic's Rust-like language for verified programs. It can
//! build ordinary Rust in its Rust dialect, but not all of it. `scan` reads a
//! crate and reports what Rattle refuses, what will run differently, and what
//! its Bazel rules will need. `init` writes those rules. This tool is unofficial.

mod bazel;
mod cfg;
mod init;
mod manifest;
mod model;
mod report;
mod rules;
mod source;

use bazel::Choices;
use clap::{Parser, Subcommand};
use model::{CrateReport, Finding, Report, Verdict};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "rattleify",
    version,
    about = "Check how ready a Rust crate is for Rattle, and set up its build (unofficial)"
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Report what in a crate Rattle refuses, changes or needs set up
    ///
    /// Exits with 0 if no crate is blocked, 1 if one is, and 2 if the scan couldn't run.
    Scan {
        /// A folder with a Cargo.toml: a package or a workspace
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
        /// List every place a rule was found, not just the first few
        #[arg(long)]
        all: bool,
    },
    /// Write the Bazel files that a crate needs to build with Rattle
    ///
    /// Writes MODULE.bazel, .bazelversion and .bazelrc where the workspace starts, adds
    /// Bazel's outputs to .gitignore there, and writes a BUILD.bazel beside each
    /// Cargo.toml. A file that is already there with other contents is kept.
    ///
    /// Exits with 0 if it ran, even for a crate that a scan finds blocked, and with 2 if
    /// it couldn't.
    Init {
        /// A folder with a Cargo.toml: a package or a workspace
        #[arg(default_value = ".")]
        path: PathBuf,
        /// The `rattle/` folder of your checkout of anthropics/rattle [default: ../rattle/rattle, beside the module]
        #[arg(long, value_name = "FOLDER")]
        rattle: Option<String>,
        /// Features to turn on besides Cargo's defaults, with commas between them
        #[arg(long, value_delimiter = ',', value_name = "FEATURES")]
        features: Vec<String>,
        /// Leave Cargo's default features off
        #[arg(long)]
        no_default_features: bool,
        /// Write `proved = False`, for a first build that skips the proofs and guarantees nothing
        #[arg(long)]
        unproved: bool,
        /// Replace files that are already there
        #[arg(long)]
        force: bool,
        /// Show the files, and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print what was done as JSON
        #[arg(long)]
        json: bool,
    },
    /// List the rules, or explain one
    Rules {
        /// A rule's id, such as R101
        id: Option<String>,
        /// Print the rules as JSON
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Action::Scan { path, json, all } => match scan(&path) {
            Ok(report) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).expect("a report is plain data")
                    );
                } else {
                    print!("{}", report::text(&report, all));
                }
                let blocked = report
                    .crates
                    .iter()
                    .any(|one| one.verdict == Verdict::Blocked);
                ExitCode::from(u8::from(blocked))
            }
            Err(error) => {
                eprintln!("rattleify: {error}");
                ExitCode::from(2)
            }
        },
        Action::Init {
            path,
            rattle,
            features,
            no_default_features,
            unproved,
            force,
            dry_run,
            json,
        } => {
            let arguments = InitArguments {
                path,
                features,
                default_features: !no_default_features,
                proved: !unproved,
                options: init::Options {
                    rattle,
                    force,
                    dry_run,
                },
            };
            match init(&arguments) {
                Ok(outcome) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&outcome)
                                .expect("an outcome is plain data")
                        );
                    } else {
                        print!("{}", init::text(&outcome));
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("rattleify: {error}");
                    ExitCode::from(2)
                }
            }
        }
        Action::Rules { id: None, json } => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(rules::RULES).expect("rules are plain data")
                );
            } else {
                print!("{}", report::rule_list());
            }
            ExitCode::SUCCESS
        }
        Action::Rules { id: Some(id), json } => {
            let id = id.to_uppercase();
            match rules::RULES.iter().find(|rule| rule.id == id) {
                Some(rule) if json => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(rule).expect("a rule is plain data")
                    );
                    ExitCode::SUCCESS
                }
                Some(rule) => {
                    print!("{}", report::rule_detail(rule));
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("rattleify: no rule `{id}`. `rattleify rules` lists them.");
                    ExitCode::from(2)
                }
            }
        }
    }
}

/// A package's report, and what `init` needs besides.
struct Scanned {
    dir: PathBuf,
    report: CrateReport,
    plan: bazel::Plan,
}

fn scan(path: &Path) -> Result<Report, String> {
    let module_root = bazel::module_root(path);
    let choices = Choices {
        module_root: &module_root,
        features: &[],
        default_features: true,
        proved: true,
    };
    let mut crates = Vec::new();
    for dir in manifest::discover(path)? {
        crates.push(scan_package(&dir, &choices)?.report);
    }
    Ok(Report {
        rattleify: env!("CARGO_PKG_VERSION"),
        rattle_commit: rules::RATTLE_COMMIT,
        crates,
    })
}

fn scan_package(dir: &Path, choices: &Choices) -> Result<Scanned, String> {
    let package = manifest::load(dir)?;
    let roots: Vec<PathBuf> = package
        .targets
        .iter()
        .map(|(_, root)| root.clone())
        .collect();
    let mut scanned = source::scan(&package.dir, &roots);
    let plan = bazel::plan(&package, &scanned, choices);

    let mut findings = package.findings;
    findings.append(&mut scanned.findings);
    if scanned.stats.erased_items > 0 {
        let erased = manifest::count(scanned.stats.erased_items, "item", "items");
        findings.push(Finding::new("R604", format!("{erased} left out")));
    }
    findings.sort_by(|a, b| {
        (a.severity, a.rule, &a.file, a.line, a.column)
            .cmp(&(b.severity, b.rule, &b.file, b.line, b.column))
    });

    let mut report = CrateReport {
        name: package.name,
        path: dir.to_string_lossy().replace('\\', "/"),
        edition: package.edition,
        verdict: Verdict::NoKnownBlockers,
        targets: package
            .targets
            .into_iter()
            .map(|(target, _)| target)
            .collect(),
        findings,
        dependencies: package.dependencies,
        locked_packages: package.locked_packages,
        build_rules: bazel::rules_text(&plan.rules),
        stats: scanned.stats,
    };
    report.decide();
    Ok(Scanned {
        dir: dir.to_path_buf(),
        report,
        plan,
    })
}

/// What `rattleify init` was asked for.
struct InitArguments {
    path: PathBuf,
    features: Vec<String>,
    default_features: bool,
    proved: bool,
    options: init::Options,
}

fn init(arguments: &InitArguments) -> Result<init::Outcome, String> {
    let dirs = manifest::discover(&arguments.path)?;
    let module_root = bazel::module_root(&arguments.path);
    let choices = Choices {
        module_root: &module_root,
        features: &arguments.features,
        default_features: arguments.default_features,
        proved: arguments.proved,
    };
    let mut scanned = Vec::new();
    for dir in dirs {
        scanned.push(scan_package(&dir, &choices)?);
    }
    if let Some(feature) = arguments.features.iter().find(|feature| {
        scanned
            .iter()
            .all(|one| one.plan.unknown_features.contains(feature))
    }) {
        return Err(format!("no crate here has a feature `{feature}`"));
    }

    let crates: Vec<init::Crate> = scanned
        .iter()
        .map(|one| init::Crate {
            name: &one.report.name,
            dir: &one.dir,
            plan: &one.plan,
            blocked: (one.report.verdict == Verdict::Blocked)
                .then(|| report::verdict_line(&one.report)),
        })
        .collect();
    init::run(&module_root, &crates, &arguments.options)
}
