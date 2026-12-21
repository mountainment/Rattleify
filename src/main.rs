//! rattleify: checks how ready a Rust crate is for Rattle.
//!
//! Rattle is Anthropic's Rust-like language for verified programs. It can
//! build ordinary Rust in its Rust dialect, but not all of it. `scan` reads a
//! crate and reports what Rattle refuses, what will run differently, and what
//! its Bazel rules will need. `init` writes those rules. This tool is unofficial.

mod bazel;
mod build;
mod build_script;
mod cfg;
mod deps;
mod init;
mod manifest;
mod model;
mod port;
mod replay;
mod report;
mod rules;
mod source;
mod standin;

use bazel::Choices;
use clap::{Parser, Subcommand};
use model::{
    Blocker, CrateReport, DependencyReport, DependencyTree, Finding, LeftOut, OutsideCrate, Part,
    PortReport, Recording, Report, Verdict,
};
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
    /// With `--deps`, a blocked dependency counts as well.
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
        /// Scan the crates that it depends on as well. Needs Cargo and a Cargo.lock; Cargo downloads what it doesn't have yet
        #[arg(long)]
        deps: bool,
        /// Judge a port that Rust Anything made as one crate, bindings and all, not its logic alone
        #[arg(long)]
        whole: bool,
    },
    /// Write the Bazel files that a crate needs to build with Rattle
    ///
    /// Writes MODULE.bazel, .bazelversion and .bazelrc where the workspace starts, adds
    /// Bazel's outputs to .gitignore there, and writes a BUILD.bazel beside each
    /// Cargo.toml. A file that is already there with other contents is kept, unless
    /// `--replace` names it or `--force` is given.
    ///
    /// Exits with 0 if it ran, even for a crate that a scan finds blocked, and with 2 if
    /// it couldn't.
    Init {
        /// A folder with a Cargo.toml: a package or a workspace
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Your checkout of anthropics/rattle, or the `rattle/` folder in it [default: ../rattle/rattle, beside the module]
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
        /// Set up a port that Rust Anything made as one crate, bindings and all, not its logic alone
        #[arg(long)]
        whole: bool,
        /// For a port of C: also build the whole port, and join it under this C program, a file in the port's folder
        #[arg(long, value_name = "C_FILE", conflicts_with = "whole")]
        join: Option<String>,
        /// Don't write a stand-in for an outside crate that a port's logic names, such as `serde_json`
        #[arg(long)]
        no_stand_ins: bool,
        /// Replace this one file if it is already there with other contents, and keep the rest. Give it once for each file
        #[arg(long, value_name = "FILE")]
        replace: Vec<PathBuf>,
        /// Replace every file that is already there with other contents
        #[arg(long)]
        force: bool,
        /// Show the files, and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print what was done, or with `--dry-run` what would be, as JSON
        #[arg(long)]
        json: bool,
    },
    /// Build what `init` set up, with Rattle: without proofs first, then with them
    ///
    /// Runs Bazel in the module's folder, up to three times. The first pass compiles each
    /// crate without proving it, so that an error in the code doesn't wait behind the
    /// proofs. The second builds as the rules say, which proves every crate whose rule
    /// doesn't say `proved = False`. The third runs the tests. A pass runs only if the one
    /// before it found nothing wrong.
    ///
    /// Needs x86-64 Linux, Bazel, and a checkout of anthropics/rattle with its compiler
    /// built. Bazel's own output goes to standard error, and the report to standard output.
    ///
    /// Exits with 0 if every pass that ran found nothing wrong, 1 if one did, and 2 if the
    /// build couldn't run.
    Build {
        /// A folder in a module that `rattleify init` set up. What is at and below it is built
        #[arg(default_value = ".")]
        path: PathBuf,
        /// The Bazel to run [default: `bazel`, or else `bazelisk`]
        #[arg(long, value_name = "PROGRAM")]
        bazel: Option<String>,
        /// Stop after the first pass, which proves nothing and runs no test
        #[arg(long)]
        no_proofs: bool,
        /// Don't run the tests
        #[arg(long)]
        no_tests: bool,
        /// Show every error in full, not just the first few lines of the first few
        #[arg(long)]
        all: bool,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
        /// Keep Bazel's build event files in this folder
        #[arg(long, value_name = "FOLDER", hide = true)]
        keep_events: Option<PathBuf>,
        /// Options for each `bazel build` and `bazel test`, such as `--jobs=8`
        #[arg(last = true, value_name = "BAZEL_OPTIONS")]
        bazel_options: Vec<String>,
    },
    /// Print rules for whoever writes a port, so that Rattle can build its logic
    ///
    /// Rust Anything keeps a repository's port rules in `rust/RULES.md` and gives them to
    /// every agent that ports a unit. These lines are for that file.
    PortRules {
        /// Print a `rust-anything rules REPO --add` command for each rule
        #[arg(long, value_name = "REPO")]
        commands: Option<String>,
        /// Print the rules as JSON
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
    let (text, code) = match run(Cli::parse().command) {
        Ok(done) => done,
        Err(error) => {
            eprintln!("rattleify: {error}");
            return ExitCode::from(2);
        }
    };
    match show(&text) {
        Ok(()) => ExitCode::from(code),
        Err(error) => {
            eprintln!("rattleify: couldn't print: {error}");
            ExitCode::from(2)
        }
    }
}

/// Prints to standard output. A reader that stops early, as `head` does, isn't a failure:
/// the rest just isn't printed, and the exit code is what it would have been.
fn show(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// Does what was asked, and gives what to print and the exit code.
fn run(command: Action) -> Result<(String, u8), String> {
    match command {
        Action::Scan {
            path,
            json,
            all,
            deps,
            whole,
        } => {
            let report = scan(&path, deps, whole)?;
            let text = if json {
                as_json(&report)
            } else {
                report::text(&report, all)
            };
            Ok((text, u8::from(report.blocked())))
        }
        Action::Init {
            path,
            rattle,
            features,
            no_default_features,
            unproved,
            whole,
            join,
            no_stand_ins,
            replace,
            force,
            dry_run,
            json,
        } => {
            let outcome = init(&InitArguments {
                path,
                features,
                default_features: !no_default_features,
                proved: !unproved,
                whole,
                join,
                stand_ins: !no_stand_ins,
                options: init::Options {
                    rattle,
                    replace,
                    force,
                    dry_run,
                },
            })?;
            let text = if json {
                as_json(&outcome)
            } else {
                init::text(&outcome)
            };
            Ok((text, 0))
        }
        Action::Build {
            path,
            bazel,
            no_proofs,
            no_tests,
            all,
            json,
            keep_events,
            bazel_options,
        } => {
            let options = build::Options {
                bazel,
                proofs: !no_proofs,
                tests: !no_tests,
                bazel_options,
                keep_events,
            };
            let module_root = bazel::module_root(&path);
            let outcome = build::run(&module_root, &path, &options, &known(&path, &module_root))?;
            let text = if json {
                as_json(&outcome)
            } else {
                build::text(&outcome, all)
            };
            Ok((text, u8::from(!outcome.ok)))
        }
        Action::PortRules { commands, json } => {
            let text = if json {
                as_json(port::ADVICE)
            } else {
                report::advice(commands.as_deref())
            };
            Ok((text, 0))
        }
        Action::Rules { id: None, json } => {
            let text = if json {
                as_json(rules::RULES)
            } else {
                report::rule_list()
            };
            Ok((text, 0))
        }
        Action::Rules { id: Some(id), json } => {
            let id = id.to_uppercase();
            let rule = rules::RULES
                .iter()
                .find(|rule| rule.id == id)
                .ok_or_else(|| format!("no rule `{id}`. `rattleify rules` lists them."))?;
            let text = if json {
                as_json(rule)
            } else {
                report::rule_detail(rule)
            };
            Ok((text, 0))
        }
    }
}

/// Plain data as JSON, with the end of its last line.
fn as_json<T: serde::Serialize + ?Sized>(value: &T) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("plain data");
    text.push('\n');
    text
}

/// What a scan finds in each crate at `path`, for `build` to name the rule behind an
/// error. A build doesn't need it, so a scan that can't run gives nothing.
fn known(path: &Path, module_root: &Path) -> Vec<build::Known> {
    let Ok(report) = scan(path, false, false) else {
        return Vec::new();
    };
    let Ok(root) = std::fs::canonicalize(module_root) else {
        return Vec::new();
    };
    report
        .crates
        .into_iter()
        .filter_map(|one| {
            let dir = std::fs::canonicalize(&one.path).ok()?;
            let below = dir.strip_prefix(&root).ok()?;
            // A crate in a folder of the module has a rule, or can get one from `init`.
            let outside = one
                .dependencies
                .iter()
                .filter(|dependency| dependency.class != model::DependencyClass::Local)
                .map(|dependency| dependency.key.replace('-', "_"))
                .collect();
            Some(build::Known {
                dir: below.to_string_lossy().replace('\\', "/"),
                findings: one.findings,
                outside,
            })
        })
        .collect()
}

/// A package's report, and what `init` needs besides.
struct Scanned {
    dir: PathBuf,
    report: CrateReport,
    plan: bazel::Plan,
}

fn scan(path: &Path, with_dependencies: bool, whole: bool) -> Result<Report, String> {
    let module_root = bazel::module_root(path);
    let choices = Choices {
        module_root: &module_root,
        features: &[],
        default_features: true,
        proved: true,
        whole,
        join: None,
        stand_ins: true,
    };
    let dirs = manifest::discover(path)?;
    let mut crates = Vec::new();
    for dir in &dirs {
        crates.push(scan_package(dir, &choices)?.report);
    }
    let dependency_tree = if with_dependencies {
        let roots: Vec<deps::Root> = dirs
            .iter()
            .zip(&crates)
            .map(|(dir, report)| deps::Root {
                dir: dir.clone(),
                port: report.port.as_ref().map(|port| deps::Logic {
                    name: report.name.clone(),
                    names: port
                        .outside_crates
                        .iter()
                        .map(|one| one.name.clone())
                        .collect(),
                    stand_ins: port
                        .outside_crates
                        .iter()
                        .filter(|one| one.stand_in)
                        .map(|one| one.name.clone())
                        .collect(),
                }),
            })
            .collect();
        Some(dependency_tree(path, &roots, &choices)?)
    } else {
        None
    };
    Ok(Report {
        rattleify: env!("CARGO_PKG_VERSION"),
        rattle_commit: rules::RATTLE_COMMIT,
        crates,
        dependency_tree,
    })
}

/// Scans each crate that the scanned ones in `roots` need.
fn dependency_tree(
    path: &Path,
    roots: &[deps::Root],
    choices: &Choices,
) -> Result<DependencyTree, String> {
    let mut crates = Vec::new();
    let resolved = deps::resolve(path, roots)?;
    for found in resolved.crates {
        let report = scan_package(&found.dir, choices)
            .map_err(|error| format!("the dependency `{}`: {error}", found.name))?
            .report;
        let mut blockers: Vec<Blocker> = Vec::new();
        for finding in report.findings.iter().filter(|finding| finding.blocks()) {
            match blockers
                .iter_mut()
                .find(|blocker| blocker.rule == finding.rule)
            {
                Some(blocker) => blocker.places += 1,
                None => blockers.push(Blocker {
                    rule: finding.rule,
                    places: 1,
                    first: report::place(finding),
                }),
            }
        }
        crates.push(DependencyReport {
            name: found.name,
            version: found.version,
            source: found.source,
            path: found.dir.to_string_lossy().replace('\\', "/"),
            needed_by: found.needed_by,
            proc_macro: found.proc_macro,
            verdict: report.verdict,
            blockers,
        });
    }
    let rank = |verdict: Verdict| match verdict {
        Verdict::Blocked => 0,
        Verdict::NeedsWork => 1,
        Verdict::NoKnownBlockers => 2,
    };
    crates.sort_by(|a, b| {
        (rank(a.verdict), &a.name, &a.version).cmp(&(rank(b.verdict), &b.name, &b.version))
    });
    let count = |verdict: Verdict| crates.iter().filter(|one| one.verdict == verdict).count();
    Ok(DependencyTree {
        target: deps::TARGET,
        blocked: count(Verdict::Blocked),
        needs_work: count(Verdict::NeedsWork),
        no_known_blockers: count(Verdict::NoKnownBlockers),
        crates,
        left_out: resolved
            .left_out
            .into_iter()
            .map(|one| LeftOut {
                name: one.name,
                port: one.port,
                why: match one.why {
                    deps::Why::BindingsOnly => "bindings-only",
                    deps::Why::StandIn => "stand-in",
                },
            })
            .collect(),
    })
}

fn scan_package(dir: &Path, choices: &Choices) -> Result<Scanned, String> {
    let mut package = manifest::load(dir)?;
    let roots: Vec<PathBuf> = package
        .targets
        .iter()
        .map(|(_, root)| root.clone())
        .collect();
    let mut scanned = source::scan(&package.dir, &roots);
    let ported = if choices.whole {
        None
    } else {
        ported(&package, &roots, &scanned)
    };
    let (plan, mut port) = match ported {
        Some((port, split)) => {
            let (logic, report) = logic_of(&package, port, &split, choices.join);
            let modules: Vec<(String, PathBuf)> = split
                .modules
                .iter()
                .filter_map(|module| {
                    let file = scanned
                        .files
                        .iter()
                        .find(|file| file.module.len() == 1 && file.module[0] == module.name)?;
                    Some((module.name.clone(), package.dir.join(&file.path)))
                })
                .collect();
            let alone = source::scan_modules(&package.dir, &modules);
            let plan = bazel::plan(&package, &alone, choices, Some(logic));
            (plan, Some((report, split)))
        }
        None => (bazel::plan(&package, &scanned, choices, None), None),
    };

    let reads_out_dir = scanned.env_names.iter().any(|name| name == "OUT_DIR");
    let mut script_findings = build_script::findings(&package, reads_out_dir);

    let mut findings = std::mem::take(&mut package.findings);
    findings.append(&mut script_findings);
    findings.append(&mut scanned.findings);
    if let Some((_, split)) = &port {
        // The name and the edition are the logic's too. The rest of what the manifest and
        // the build script say is about the bindings.
        for finding in &mut findings {
            let in_logic = match &finding.file {
                Some(file) => split.files.contains(file),
                None => false,
            };
            let shared = matches!(finding.rule, "R007" | "R008");
            finding.part = Some(if in_logic || shared {
                Part::Logic
            } else {
                Part::Bindings
            });
        }
        findings.append(&mut port::findings(&package, split));
    }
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
        port: port.take().map(|(report, _)| report),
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

/// A package's port, if Rust Anything made it and its root has the module `port`.
fn ported(
    package: &manifest::Package,
    roots: &[PathBuf],
    scanned: &source::Scan,
) -> Option<(port::Port, port::Split)> {
    let port = port::detect(package)?;
    let index = package
        .targets
        .iter()
        .position(|(target, _)| target.kind == "lib")?;
    let split = port::split(package, &roots[index], index, &scanned.files);
    (!split.modules.is_empty()).then_some((port, split))
}

/// How a port's logic is built, and what the report says of the port.
fn logic_of<'a>(
    package: &manifest::Package,
    port: port::Port,
    split: &port::Split,
    join: Option<&str>,
) -> (bazel::Logic<'a>, PortReport) {
    let folder = package
        .targets
        .iter()
        .find(|(target, _)| target.kind == "lib")
        .and_then(|(target, _)| {
            target
                .root
                .replace('\\', "/")
                .rsplit_once('/')
                .map(|(folder, _)| folder.to_string())
        })
        .unwrap_or_default();
    let below = |name: &str| {
        if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        }
    };
    let mut notes = vec![format!(
        "This rule builds the port's logic alone, from `{}`. The bindings in `src/lib.rs` get no rule, and Cargo builds them as before.",
        below(port::ROOT_FILE)
    )];
    let mut files = Vec::new();
    let replayed = replay::write(package, split, port.language.as_deref());
    let mut replay_module = None;
    if let Some(replayed) = &replayed {
        notes.extend(replayed.notes.iter().cloned());
        if let Some(text) = &replayed.text {
            replay_module = Some(replay::MODULE);
            files.push(bazel::Generated {
                path: below(&format!("{}.rs", replay::MODULE)),
                content: text.clone(),
            });
        }
    }
    files.insert(
        0,
        bazel::Generated {
            path: below(port::ROOT_FILE),
            content: port::root_text(split, replay_module),
        },
    );
    // Only C's bindings are plain enough for Rattle to build: the others need macros.
    let joined = match (join, port.bridge.as_deref()) {
        (Some(program), Some("c-abi")) => {
            let program = program.replace('\\', "/");
            if package.dir.join(&program).is_file() {
                Some(program)
            } else {
                notes.push(format!(
                    "`--join {program}`: the port's folder has no such file, so nothing was joined."
                ));
                None
            }
        }
        (Some(_), bridge) => {
            notes.push(format!(
                "`--join` is for a port of C, whose bindings are plain C functions. This port's are `{}`, which Rattle can't build, so nothing was joined.",
                bridge.unwrap_or("unknown")
            ));
            None
        }
        (None, _) => None,
    };
    let logic = bazel::Logic {
        root: below(port::ROOT_FILE),
        join: joined,
        outside: split.outside.iter().map(|one| one.name.clone()).collect(),
        replay: replay_module,
        files,
        notes,
    };
    let report = PortReport {
        made_with: "rust-anything",
        language: port.language,
        original: port.original,
        bridge: port.bridge,
        modules: split
            .modules
            .iter()
            .map(|module| module.name.clone())
            .collect(),
        files: split.files.clone(),
        lines: split.lines,
        outside_crates: split
            .outside
            .iter()
            .map(|one| OutsideCrate {
                name: one.name.clone(),
                first: format!("{}:{}", one.file, one.line),
                stand_in: package.dependencies.iter().any(|dependency| {
                    dependency.key.replace('-', "_") == one.name && standin::stands_in(dependency)
                }),
            })
            .collect(),
        shared_types: split
            .shared
            .iter()
            .map(|shared| shared.name.clone())
            .collect(),
        root: port::ROOT_FILE,
        bindings: Verdict::NoKnownBlockers,
        recording: port.recorded.map(|cases| Recording {
            file: port::RECORDING_FILE,
            cases,
            replayed: replayed.as_ref().map_or(0, |replayed| replayed.cases),
            tests: replayed.as_ref().map_or(0, |replayed| replayed.tests),
            skipped: replayed
                .map(|replayed| replayed.skipped)
                .unwrap_or_default(),
        }),
    };
    (logic, report)
}

/// What `rattleify init` was asked for.
struct InitArguments {
    path: PathBuf,
    features: Vec<String>,
    default_features: bool,
    proved: bool,
    whole: bool,
    join: Option<String>,
    stand_ins: bool,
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
        whole: arguments.whole,
        join: arguments.join.as_deref(),
        stand_ins: arguments.stand_ins,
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
