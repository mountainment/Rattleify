//! Prints a scan for people. The JSON form is the `Report` itself.

use crate::manifest::count;
use crate::model::{
    CrateReport, DependencyClass, DependencyKind, DependencyReport, DependencyTree, Finding,
    PortReport, Report, Verdict,
};
use crate::rules::{self, Rule, Severity};
use std::fmt::Write;

const WIDTH: usize = 96;
/// How many places a rule lists before the rest are only counted.
const SHOWN: usize = 5;

pub fn text(report: &Report, all: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "rattleify {} (unofficial). Rules read from anthropics/rattle@{} of {}.",
        report.rattleify,
        &report.rattle_commit[..7],
        rules::RATTLE_COMMIT_DATE,
    );
    for one in &report.crates {
        out.push('\n');
        one_crate(&mut out, one, all);
    }

    if report.crates.len() > 1 {
        let _ = writeln!(out, "\nSummary");
        let width = report
            .crates
            .iter()
            .map(|one| one.name.len())
            .max()
            .unwrap_or(0);
        for one in &report.crates {
            let _ = writeln!(out, "  {:width$}  {}", one.name, one.verdict.label());
        }
    }

    if let Some(tree) = &report.dependency_tree {
        out.push('\n');
        dependency_tree(&mut out, tree, all);
    }

    let _ = writeln!(out, "\nTrue of every crate in Rattle's Rust dialect");
    for line in rules::ALWAYS {
        wrapped(&mut out, "  - ", "    ", line);
    }
    out.push('\n');
    wrapped(
        &mut out,
        "",
        "",
        "A scan reads syntax only, so it can't see types or what a dependency does. Only a Rattle build can confirm that a crate compiles. `rattleify rules <ID>` explains a rule.",
    );
    out
}

fn one_crate(out: &mut String, one: &CrateReport, all: bool) {
    let _ = writeln!(
        out,
        "{} (edition {}) in {}",
        one.name, one.edition, one.path
    );
    if let Some(port) = &one.port {
        port_lines(out, one, port);
    }
    let _ = writeln!(out, "  {}", verdict_line(one));
    let mut scanned = format!(
        "  Scanned {} with {}",
        count(one.stats.files, "file", "files"),
        count(one.stats.lines, "line", "lines"),
    );
    if one.targets.is_empty() {
        scanned = "  No library or binary was found to scan".to_string();
    }
    let _ = writeln!(out, "{scanned}.");

    for severity in Severity::ALL {
        let group: Vec<&Finding> = one
            .findings
            .iter()
            .filter(|finding| finding.severity == severity && one.judged(finding))
            .collect();
        if group.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n  {}", severity.heading());
        let mut ids: Vec<&str> = group.iter().map(|finding| finding.rule).collect();
        ids.dedup();
        for id in ids {
            let rule = rules::rule(id);
            let places: Vec<&&Finding> =
                group.iter().filter(|finding| finding.rule == id).collect();
            let times = if places.len() > 1 {
                format!("  ({} places)", places.len())
            } else {
                String::new()
            };
            let _ = writeln!(out, "    {}  {}{times}", rule.id, rule.title);
            let limit = if all { places.len() } else { SHOWN };
            for finding in places.iter().take(limit) {
                let _ = writeln!(out, "          {}", place(finding));
            }
            if places.len() > limit {
                let _ = writeln!(
                    out,
                    "          and {} more (--all lists them)",
                    places.len() - limit
                );
            }
            wrapped(out, "          why: ", "               ", rule.why);
            wrapped(out, "          fix: ", "               ", rule.fix);
        }
    }

    if let Some(port) = &one.port {
        bindings(out, one, port, all);
    }

    // A port's dependencies are its bindings'. What its logic names is among the findings.
    if !one.dependencies.is_empty() && one.port.is_none() {
        let normal = one
            .dependencies
            .iter()
            .filter(|dependency| dependency.kind == DependencyKind::Normal)
            .count();
        let dev = one.dependencies.len() - normal;
        let mut heading = format!("\n  Dependencies: {normal} direct");
        if dev > 0 {
            let _ = write!(heading, ", {dev} for tests only");
        }
        if let Some(locked) = one.locked_packages {
            let _ = write!(
                heading,
                " ({} in Cargo.lock)",
                count(locked, "package", "packages")
            );
        }
        let _ = writeln!(out, "{heading}");
        let width = one
            .dependencies
            .iter()
            .map(|dependency| dependency.name.len())
            .max()
            .unwrap_or(0);
        for dependency in &one.dependencies {
            let class = match dependency.class {
                DependencyClass::ProcMacro => "blocker",
                DependencyClass::Foreign => "proof",
                DependencyClass::Plain => "setup",
                DependencyClass::Local => "local",
            };
            let mut note = match dependency.class {
                DependencyClass::Plain => "bring it in by hand, or call it as Rust".to_string(),
                _ => dependency.note.clone(),
            };
            if dependency.kind == DependencyKind::Dev {
                note.push_str(" (tests only)");
            }
            if dependency.optional {
                note.push_str(" (optional)");
            }
            let _ = writeln!(out, "    {:width$}  {class:7}  {note}", dependency.name);
        }
    }

    if !one.build_rules.is_empty() {
        let heading = if one.port.is_some() {
            "The Bazel rules of its logic, which `rattleify init` writes"
        } else {
            "Its Bazel rules, which `rattleify init` writes"
        };
        let _ = writeln!(out, "\n  {heading}");
        for line in one.build_rules.lines() {
            let _ = writeln!(out, "{}", format!("    {line}").trim_end());
        }
    }
}

/// What a port is, before its verdict: where it came from, and what its logic is made of.
fn port_lines(out: &mut String, one: &CrateReport, port: &PortReport) {
    let mut origin = String::from("A port");
    if let Some(original) = &port.original {
        let _ = write!(origin, " of `{original}`");
    }
    if let Some(language) = &port.language {
        let _ = write!(origin, " ({language})");
    }
    origin.push_str(
        " that Rust Anything made. Rattle is to build its logic, and the verdict is on that.",
    );
    wrapped(out, "  ", "  ", &origin);

    let mut logic = format!(
        "Logic: {} with {}",
        count(port.files.len(), "file", "files"),
        count(port.lines, "line", "lines"),
    );
    if port.files.len() <= 4 {
        let _ = write!(logic, " ({})", port.files.join(", "));
    }
    let names: Vec<String> = port
        .outside_crates
        .iter()
        .map(|outside| {
            if outside.stand_in {
                format!("{} (`rattleify init` writes a stand-in)", outside.name)
            } else {
                outside.name.clone()
            }
        })
        .collect();
    if names.is_empty() {
        logic.push_str(". It names no outside crate.");
    } else {
        let _ = write!(
            logic,
            ". It names {}: {}.",
            count(names.len(), "outside crate", "outside crates"),
            names.join(", ")
        );
    }
    if !port.shared_types.is_empty() {
        let _ = write!(
            logic,
            " It uses {} that `src/lib.rs` defines, which `rattleify init` repeats in the logic's root: {}.",
            count(port.shared_types.len(), "plain type", "plain types"),
            port.shared_types.join(", ")
        );
    }
    wrapped(out, "  ", "    ", &logic);

    let rest = one.findings.iter().filter(|finding| !one.judged(finding));
    let blockers = rest.filter(|finding| finding.blocks()).count();
    let mut bindings = format!("Bindings: {}", port.bindings.label());
    if blockers > 0 {
        let _ = write!(
            bindings,
            ", with {}",
            count(blockers, "blocker", "blockers")
        );
    }
    bindings.push_str(". They stay with Cargo, and `--whole` judges the crate as one.");
    wrapped(out, "  ", "    ", &bindings);

    if let Some(recording) = &port.recording {
        let mut line = format!(
            "Recording: `{}` has {}",
            recording.file,
            count(recording.cases, "case", "cases")
        );
        if recording.replayed > 0 {
            let _ = write!(
                line,
                ", and `rattleify init` writes {} of them as {}.",
                recording.replayed,
                count(recording.tests, "test", "tests")
            );
        } else {
            line.push_str(", and none of them can be written as a test.");
        }
        wrapped(out, "  ", "    ", &line);
        for skipped in &recording.skipped {
            let text = format!(
                "{} not replayed: {}",
                count(skipped.cases, "case", "cases"),
                skipped.reason
            );
            wrapped(out, "      ", "        ", &text);
        }
    }
}

/// What a scan found in a port's bindings, which Rattle doesn't build.
fn bindings(out: &mut String, one: &CrateReport, _port: &PortReport, all: bool) {
    let rest: Vec<&Finding> = one
        .findings
        .iter()
        .filter(|finding| !one.judged(finding) && finding.severity != Severity::Info)
        .collect();
    if rest.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n  In the bindings, which Rattle isn't to build");
    let mut ids: Vec<&str> = rest.iter().map(|finding| finding.rule).collect();
    ids.dedup();
    for id in ids {
        let rule = rules::rule(id);
        let places: Vec<&&Finding> = rest.iter().filter(|finding| finding.rule == id).collect();
        let times = if places.len() > 1 {
            format!("  ({} places)", places.len())
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "    {}  {:8}  {}{times}",
            rule.id,
            rule.severity.label(),
            rule.title
        );
        if all {
            for finding in places {
                let _ = writeln!(out, "          {}", place(finding));
            }
        }
    }
}

/// The crates below the scanned ones: each blocked one with its blockers, then the rest.
fn dependency_tree(out: &mut String, tree: &DependencyTree, all: bool) {
    let total = tree.crates.len();
    if total == 0 {
        let _ = writeln!(
            out,
            "Dependencies: none that a build for x86-64 Linux needs"
        );
        left_out(out, tree);
        return;
    }
    let _ = writeln!(
        out,
        "Dependencies that a build for x86-64 Linux needs: {}",
        count(total, "crate", "crates")
    );
    let verdicts = [
        (Verdict::Blocked, tree.blocked),
        (Verdict::NeedsWork, tree.needs_work),
        (Verdict::NoKnownBlockers, tree.no_known_blockers),
    ];
    for (verdict, number) in verdicts {
        let _ = writeln!(out, "  {:17}  {number}", verdict.label());
    }
    left_out(out, tree);

    let title = |one: &DependencyReport| format!("{} {}", one.name, one.version);
    for one in tree
        .crates
        .iter()
        .filter(|one| one.verdict == Verdict::Blocked)
    {
        let _ = writeln!(
            out,
            "\n  {}  BLOCKED  (needed by {})",
            title(one),
            one.needed_by.join(" > ")
        );
        for blocker in &one.blockers {
            let rule = rules::rule(blocker.rule);
            let times = if blocker.places > 1 {
                format!("  ({} places)", blocker.places)
            } else {
                String::new()
            };
            let _ = writeln!(out, "    {}  {}{times}", rule.id, rule.title);
            let _ = writeln!(out, "          {}", blocker.first);
        }
        let _ = writeln!(out, "    in {}", one.path);
    }

    for (verdict, heading) in [
        (Verdict::NeedsWork, "Need work, with no blocker found"),
        (Verdict::NoKnownBlockers, "No known blockers"),
    ] {
        let group: Vec<&DependencyReport> = tree
            .crates
            .iter()
            .filter(|one| one.verdict == verdict)
            .collect();
        if group.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n  {heading}");
        if all {
            for one in group {
                let _ = writeln!(out, "    {}  in {}", title(one), one.path);
            }
        } else {
            let names: Vec<String> = group.into_iter().map(title).collect();
            wrapped(out, "    ", "    ", &names.join(", "));
        }
    }
    out.push('\n');
    wrapped(
        out,
        "  ",
        "  ",
        "A blocked dependency stops the crates that need it, unless you replace it or turn off what brings it in. `rattleify scan <folder>` gives one crate's full report, and `--all` or `--json` lists each folder.",
    );
}

/// What each port depends on that Rattle's build of its logic doesn't need.
fn left_out(out: &mut String, tree: &DependencyTree) {
    let mut ports: Vec<&str> = Vec::new();
    for one in &tree.left_out {
        if !ports.contains(&one.port.as_str()) {
            ports.push(&one.port);
        }
    }
    for port in ports {
        let _ = writeln!(
            out,
            "\n  {port} is a port, so only the crates that its logic names are followed."
        );
        for (why, label) in [
            ("bindings-only", "Only its bindings use"),
            ("stand-in", "A stand-in replaces"),
        ] {
            let names: Vec<&str> = tree
                .left_out
                .iter()
                .filter(|one| one.port == port && one.why == why)
                .map(|one| one.name.as_str())
                .collect();
            if !names.is_empty() {
                wrapped(
                    out,
                    "    ",
                    "      ",
                    &format!("{label}: {}", names.join(", ")),
                );
            }
        }
    }
}

pub fn verdict_line(one: &CrateReport) -> String {
    let blocking: Vec<&Finding> = one
        .findings
        .iter()
        .filter(|finding| finding.blocks() && one.judged(finding))
        .collect();
    match one.verdict {
        Verdict::Blocked => {
            let mut kinds: Vec<&str> = blocking.iter().map(|finding| finding.rule).collect();
            kinds.sort();
            kinds.dedup();
            format!(
                "{}: {} in {}",
                one.verdict.label(),
                count(kinds.len(), "kind of blocker", "kinds of blocker"),
                count(blocking.len(), "place", "places"),
            )
        }
        Verdict::NeedsWork => format!(
            "{}: no blocker found, but there is work below",
            one.verdict.label()
        ),
        Verdict::NoKnownBlockers => format!(
            "{}: nothing here is known to stop a Rattle build",
            one.verdict.label()
        ),
    }
}

pub fn place(finding: &Finding) -> String {
    let mut line = String::new();
    if let Some(file) = &finding.file {
        line.push_str(file);
        if let Some(number) = finding.line {
            let _ = write!(line, ":{number}");
            if let Some(column) = finding.column {
                let _ = write!(line, ":{column}");
            }
        }
        line.push_str("  ");
    }
    line.push_str(&finding.message);
    if finding.test_only {
        line.push_str("  [tests only]");
    }
    if let Some(when) = &finding.when {
        let _ = write!(line, "  [only with {when}]");
    }
    line
}

/// Writes text with a prefix on its first line and an indent on the rest.
pub fn wrapped(out: &mut String, first: &str, rest: &str, text: &str) {
    let mut line = first.to_string();
    let mut empty = true;
    for word in text.split_whitespace() {
        if !empty && line.chars().count() + 1 + word.chars().count() > WIDTH {
            out.push_str(line.trim_end());
            out.push('\n');
            line = rest.to_string();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(word);
        empty = false;
    }
    out.push_str(line.trim_end());
    out.push('\n');
}

/// The rules for a port's logic, as lines for `rust/RULES.md` or as commands that add them.
pub fn advice(repository: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(repository) = repository {
        let repository = if repository.contains(' ') {
            format!("'{repository}'")
        } else {
            repository.to_string()
        };
        for advice in crate::port::ADVICE {
            let _ = writeln!(
                out,
                "rust-anything rules {repository} --add '{}'",
                advice.text
            );
        }
        return out;
    }
    wrapped(
        &mut out,
        "",
        "",
        "Rules for whoever writes a port, so that Rattle can build its logic. Rust Anything keeps a repository's port rules in `rust/RULES.md` and gives them to every agent. `rattleify port-rules --commands <repo>` prints the commands that add these.",
    );
    for advice in crate::port::ADVICE {
        out.push('\n');
        wrapped(&mut out, "- ", "  ", advice.text);
        if !advice.rules.is_empty() {
            let _ = writeln!(
                out,
                "  `rattleify scan` checks it: {}",
                advice.rules.join(", ")
            );
        }
    }
    out
}

pub fn rule_list() -> String {
    let mut out = String::new();
    for severity in Severity::ALL {
        let _ = writeln!(out, "{}", severity.heading());
        for rule in rules::RULES.iter().filter(|rule| rule.severity == severity) {
            let _ = writeln!(out, "  {}  {}", rule.id, rule.title);
        }
        out.push('\n');
    }
    let _ = writeln!(out, "`rattleify rules <ID>` explains one.");
    out
}

pub fn rule_detail(rule: &Rule) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}  {}  ({})",
        rule.id,
        rule.title,
        rule.severity.label()
    );
    wrapped(&mut out, "  why: ", "       ", rule.why);
    wrapped(&mut out, "  fix: ", "       ", rule.fix);
    let _ = writeln!(out, "  source: {}", rule.doc_url());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_wraps_inside_the_width() {
        let mut out = String::new();
        wrapped(&mut out, "  why: ", "       ", &"word ".repeat(60));
        assert!(out.lines().count() > 2);
        assert!(out.lines().all(|line| line.chars().count() <= WIDTH));
        assert!(
            out.lines()
                .skip(1)
                .all(|line| line.starts_with("       word"))
        );
    }
}
