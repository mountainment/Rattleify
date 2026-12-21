//! The Bazel rules that a package needs, as Rattle's `rattle/bazel/rules.bzl` defines them.
//!
//! `scan` shows them and `init` writes them, so both come from here.

use crate::manifest::{self, Package};
use crate::model::{Dependency, DependencyClass, DependencyKind};
use crate::rules::RATTLE_COMMIT;
use crate::source::Scan;
use crate::standin;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// Rattle's standard library, which every crate here depends on.
pub const STD: &str = "@rattle//library/std";
pub const RULES_FILE: &str = "@rattle//bazel:rules.bzl";

/// A rule's name is its crate's, so it can't be one of these.
const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

pub enum Value {
    Text(String),
    Flag(bool),
    /// Starlark that is written as it is.
    Raw(String),
    List(Vec<Entry>),
    Map(Vec<Entry>),
}

/// One line of a list or a dictionary.
pub struct Entry {
    /// Starlark, or a comment's words.
    text: String,
    comment: bool,
}

impl Entry {
    fn label(label: &str) -> Entry {
        Entry {
            text: quote(label),
            comment: false,
        }
    }

    fn pair(key: &str, value: &str) -> Entry {
        Entry {
            text: format!("{}: {}", quote(key), quote(value)),
            comment: false,
        }
    }

    fn todo(text: String) -> Entry {
        Entry {
            text: format!("TODO: {text}"),
            comment: true,
        }
    }
}

pub struct Rule {
    /// `rattle_library`, `rattle_binary` or `rattle_test`.
    pub kind: &'static str,
    pub name: String,
    pub attributes: Vec<(&'static str, Value)>,
}

/// What the person who runs `init` chose.
pub struct Choices<'a> {
    /// The folder of `MODULE.bazel`, which labels start from.
    pub module_root: &'a Path,
    pub features: &'a [String],
    pub default_features: bool,
    pub proved: bool,
    /// Take a port that Rust Anything made as any other crate, bindings and all.
    pub whole: bool,
    /// A C program to join a port of C under.
    pub join: Option<&'a str>,
    /// Give a port's logic the stand-ins for the outside crates that have one.
    pub stand_ins: bool,
}

/// A file that `init` writes beside a crate's `BUILD.bazel`.
pub struct Generated {
    /// Relative to the package, with forward slashes.
    pub path: String,
    pub content: String,
}

pub struct Plan {
    pub rules: Vec<Rule>,
    /// What the rules can't say, for whoever takes it from here.
    pub notes: Vec<String>,
    /// Chosen features that the package doesn't have.
    pub unknown_features: Vec<String>,
    /// Source files that the rules need and the crate doesn't have yet.
    pub files: Vec<Generated>,
    /// The stand-ins that the rules name, which go into the module.
    pub stand_ins: Vec<standin::Use>,
}

/// How a port's logic becomes a crate of its own.
pub struct Logic<'a> {
    /// The root file of that crate, relative to the package.
    pub root: String,
    /// The outside crates that the logic names, as the code calls them.
    pub outside: Vec<String>,
    /// The module of tests that replay the recording, if there is one.
    pub replay: Option<&'a str>,
    /// A C program in the package to join the whole port under, for a port of C.
    pub join: Option<String>,
    /// The files to write: the root, and the replay.
    pub files: Vec<Generated>,
    pub notes: Vec<String>,
}

/// The folder that holds `MODULE.bazel`: the nearest one at or above `path` that has
/// one already, or else the Cargo workspace's, or else the path's own.
pub fn module_root(path: &Path) -> PathBuf {
    let dir = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    if let Ok(start) = fs::canonicalize(dir)
        && let Some(found) = start
            .ancestors()
            .find(|folder| folder.join("MODULE.bazel").is_file())
    {
        return found.to_path_buf();
    }
    manifest::workspace_root(dir).unwrap_or_else(|| dir.to_path_buf())
}

/// Works out a package's rules: one for each target, and one for each target's tests.
///
/// With `logic`, the package is a port, and its one rule builds the logic alone. `scan`
/// is then a scan of the logic.
pub fn plan(package: &Package, scan: &Scan, choices: &Choices, logic: Option<Logic>) -> Plan {
    let mut notes = Vec::new();
    if package.is_macro {
        notes.push(
            "It is a procedural macro crate, which Rattle can't build, so it gets no rule."
                .to_string(),
        );
        return Plan {
            rules: Vec::new(),
            notes,
            unknown_features: Vec::new(),
            files: Vec::new(),
            stand_ins: Vec::new(),
        };
    }
    let enabled = package.enabled(choices.features, choices.default_features);

    // The dependencies: a label where one can be worked out, and a reminder where not.
    let mut deps = vec![Entry::label(STD)];
    let mut test_deps = Vec::new();
    let mut unlabeled = Vec::new();
    let mut stand_ins = Vec::new();
    // Only a rule that runs tests can use a test-only dependency.
    let has_tests = scan.tests.iter().any(|count| *count > 0)
        || logic.as_ref().is_some_and(|logic| logic.replay.is_some());
    for dependency in &package.dependencies {
        if dependency.optional && !enabled.dependencies.contains(&dependency.key) {
            continue;
        }
        if dependency.kind == DependencyKind::Dev && !has_tests {
            continue;
        }
        // A port's logic needs only the crates that it names.
        if let Some(logic) = &logic
            && !logic.outside.contains(&dependency.key.replace('-', "_"))
        {
            continue;
        }
        let list = match dependency.kind {
            DependencyKind::Normal => &mut deps,
            DependencyKind::Dev => &mut test_deps,
        };
        if logic.is_some()
            && choices.stand_ins
            && standin::stands_in(dependency)
            && let Some(found) = standin::find(&dependency.name.replace('-', "_"))
        {
            list.push(Entry::label(&standin::label(found.name)));
            stand_ins.push(standin::Use {
                name: found.name,
                features: dependency
                    .features
                    .iter()
                    .filter(|feature| found.features.contains(&feature.as_str()))
                    .cloned()
                    .collect(),
                proved: choices.proved,
            });
            notes.push(format!(
                "`{name}` is a stand-in that `rattleify init` writes to `{}/{name}`, not the real crate. {}. Its `README.md` says how it differs.",
                standin::FOLDER,
                found.about,
                name = found.name,
            ));
            continue;
        }
        match label(dependency, choices.module_root) {
            Ok((label, name)) => {
                list.push(Entry::label(&label));
                let called = dependency.key.replace('-', "_");
                if called != name {
                    notes.push(format!(
                        "Cargo gives the crate `{name}` the name `{called}`. A Rattle crate goes by its rule's name, so the code has to call it `{name}`."
                    ));
                }
            }
            Err(reason) => {
                list.push(Entry::todo(format!("`{}` {reason}", dependency.name)));
                unlabeled.push(dependency.name.as_str());
            }
        }
    }
    order(&mut deps);
    order(&mut test_deps);
    if !unlabeled.is_empty() {
        unlabeled.sort();
        unlabeled.dedup();
        let (start, each) = if unlabeled.len() == 1 {
            ("1 dependency has".to_string(), "it")
        } else {
            (format!("{} dependencies have", unlabeled.len()), "each one")
        };
        notes.push(format!(
            "{start} no label yet: {}. Make {each} a Rattle crate and add its label, or keep it in Rust and import what you call with an `extern \"Rust\"` block and `rust_deps`.",
            unlabeled.join(", "),
        ));
    }

    let library = package
        .targets
        .iter()
        .find(|(target, _)| target.kind == "lib")
        .map(|(target, _)| identifier(&target.name));
    let mut taken = BTreeSet::new();
    let mut without_value = BTreeSet::new();
    let mut rules = Vec::new();
    let mut for_join: Vec<Generated> = Vec::new();
    for (index, (target, _)) in package.targets.iter().enumerate() {
        let is_library = target.kind == "lib";
        // The logic's rule takes the library's place, and the scan of the logic has one root.
        if logic.is_some() && !is_library {
            continue;
        }
        let index = if logic.is_some() { 0 } else { index };
        let wanted = identifier(&target.name);
        let name = if taken.contains(&wanted) {
            let name = unique(format!("{wanted}_bin"), &mut taken);
            notes.push(format!(
                "The binary `{}` is `{name}` here, since two rules can't share a name.",
                target.name
            ));
            name
        } else {
            unique(wanted, &mut taken)
        };

        let mut attributes = Vec::new();
        let root = match &logic {
            Some(logic) => logic.root.clone(),
            None => target.root.replace('\\', "/"),
        };
        if root
            != if is_library {
                "src/lib.rs"
            } else {
                "src/main.rs"
            }
        {
            // A rule takes `src/` unless it says otherwise.
            if !root.starts_with("src/") {
                let pattern = match root.rsplit_once('/') {
                    Some((folder, _)) => format!("{folder}/**"),
                    None => "**/*.rs".to_string(),
                };
                attributes.push(("srcs", Value::Raw(format!("glob([{}])", quote(&pattern)))));
            }
            attributes.push(("root", Value::Text(root)));
        }
        if package.edition != "2024" {
            attributes.push(("crate_edition", Value::Text(package.edition.clone())));
        }
        if !enabled.features.is_empty() {
            let features = enabled.features.iter().map(|it| Entry::label(it)).collect();
            attributes.push(("crate_features", Value::List(features)));
        }

        let mut variables = Vec::new();
        for variable in &scan.env_names {
            let crate_name = target.name.replace('-', "_");
            let value = match variable.as_str() {
                "CARGO_CRATE_NAME" => Some(crate_name.as_str()),
                // Cargo sets it only for a binary.
                "CARGO_BIN_NAME" if is_library => continue,
                "CARGO_BIN_NAME" => Some(target.name.as_str()),
                other => package.fields.get(other).map(String::as_str),
            };
            match value {
                Some(value) => variables.push(Entry::pair(variable, value)),
                None => {
                    variables.push(Entry::todo(format!("{}: \"...\"", quote(variable))));
                    without_value.insert(variable.as_str());
                }
            }
        }
        if !variables.is_empty() {
            attributes.push(("crate_env", Value::Map(variables)));
        }

        if scan.needs_const_eval {
            attributes.push(("const_eval", Value::Flag(true)));
        }
        if !choices.proved {
            attributes.push(("proved", Value::Flag(false)));
        }
        let replay = logic.as_ref().and_then(|logic| logic.replay);
        let tests = scan.tests.get(index).copied().unwrap_or(0) + usize::from(replay.is_some());
        if tests > 0 && !test_deps.is_empty() {
            attributes.push(("test_deps", Value::List(copy(&test_deps))));
        }
        // The replayed cases are checked by running them, not by proof.
        if let Some(module) = replay.filter(|_| choices.proved) {
            attributes.push(("unproved_tests", Value::List(vec![Entry::label(module)])));
        }
        let mut own = copy(&deps);
        if let Some(library) = library.as_ref().filter(|_| !is_library) {
            own.insert(0, Entry::label(&format!(":{library}")));
        }
        attributes.push(("deps", Value::List(own)));

        let kind = if is_library {
            "rattle_library"
        } else {
            "rattle_binary"
        };
        let crate_label = format!(":{name}");
        rules.push(Rule {
            kind,
            name: name.clone(),
            attributes,
        });
        if tests > 0 {
            let mut attributes = vec![("crate", Value::Text(crate_label))];
            if !choices.proved || replay.is_some() {
                attributes.push(("proved", Value::Flag(false)));
            }
            rules.push(Rule {
                kind: "rattle_test",
                name: unique(format!("{name}_test"), &mut taken),
                attributes,
            });
        }

        // The whole port as C sees it, under a C program. Its bindings have unsafe code,
        // so it is built without proofs, and no verdict covers a joined program.
        if let Some(program) = logic.as_ref().and_then(|logic| logic.join.as_ref()) {
            let abi = unique(format!("{name}_abi"), &mut taken);
            let exports = unique(format!("{name}_exports"), &mut taken);
            let stem = program
                .rsplit('/')
                .next()
                .and_then(|file| file.split('.').next())
                .unwrap_or("joined");
            let joined = unique(identifier(stem), &mut taken);
            let image = unique(format!("{joined}_image"), &mut taken);
            let mut attributes = Vec::new();
            let whole = target.root.replace('\\', "/");
            if whole != "src/lib.rs" {
                attributes.push(("root", Value::Text(whole.clone())));
            }
            if package.edition != "2024" {
                attributes.push(("crate_edition", Value::Text(package.edition.clone())));
            }
            // Rattle gives its default allocator only to a crate with a `main`, so a library
            // that C loads brings its own: a crate that marks Rattle's heap as the global one.
            let allocator = unique(format!("{name}_allocator"), &mut taken);
            let folder = whole.rsplit_once('/').map_or("", |(folder, _)| folder);
            let allocator_root = if folder.is_empty() {
                ALLOCATOR_FILE.to_string()
            } else {
                format!("{folder}/{ALLOCATOR_FILE}")
            };
            rules.push(Rule {
                kind: "rattle_library",
                name: allocator.clone(),
                attributes: vec![
                    ("proved", Value::Flag(false)),
                    ("root", Value::Text(allocator_root.clone())),
                    // `#[global_allocator]` comes with the prelude of `std`.
                    (
                        "deps",
                        Value::List(vec![Entry::label(HEAP), Entry::label(STD)]),
                    ),
                ],
            });
            for_join.push(Generated {
                path: allocator_root,
                content: ALLOCATOR_TEXT.to_string(),
            });
            let mut all = copy(&deps);
            all.push(Entry::label(&format!(":{allocator}")));
            order(&mut all);
            attributes.push(("proved", Value::Flag(false)));
            attributes.push(("cc_deps", Value::List(Vec::new())));
            attributes.push(("deps", Value::List(all)));
            rules.push(Rule {
                kind: "rattle_library",
                name: abi.clone(),
                attributes,
            });
            rules.push(Rule {
                kind: "rattle_exports",
                name: exports.clone(),
                attributes: vec![("crate", Value::Text(format!(":{abi}")))],
            });
            rules.push(Rule {
                kind: "cc_binary",
                name: image.clone(),
                attributes: vec![
                    (
                        "srcs",
                        Value::Raw(format!("[{}] + glob([\"**/*.h\"])", quote(program))),
                    ),
                    (
                        "deps",
                        Value::List(vec![Entry::label(&format!(":{exports}"))]),
                    ),
                ],
            });
            rules.push(Rule {
                kind: "rattle_join",
                name: joined.clone(),
                attributes: vec![
                    ("crate", Value::Text(format!(":{abi}"))),
                    ("image", Value::Text(format!(":{image}"))),
                ],
            });
            notes.push(format!(
                "`{abi}` is the whole port, bindings and all, built without proofs. `{joined}` is `{program}` with that port joined under it: `bazel run :{joined}` runs it. No verdict covers a joined program. `{allocator}` marks Rattle's heap as its allocator, since only a crate with a `main` gets one without asking."
            ));
        }
    }
    for rule in &mut rules {
        rule.attributes
            .sort_by_key(|(name, _)| (priority(name), *name));
    }

    if !without_value.is_empty() {
        let names: Vec<&str> = without_value.into_iter().collect();
        notes.push(format!(
            "`crate_env` has no value for {}, which Cargo or a build script would set.",
            names.join(", ")
        ));
    }
    let foreign = |rule: &str| {
        scan.findings
            .iter()
            .any(|finding| finding.rule == rule && !finding.test_only)
    };
    if foreign("R402") {
        notes.push(
            "It has `extern` blocks, so its rule needs `cc_deps` or `rust_deps` with the libraries that define them. An empty list is enough for libc. A binary above it then needs `axioms` or `proved = False`."
                .to_string(),
        );
    }
    let mut files = Vec::new();
    if let Some(logic) = logic {
        notes.extend(logic.notes);
        files = logic.files;
    } else if package
        .findings
        .iter()
        .any(|finding| finding.rule == "R012")
    {
        notes.push("Its `tests/`, `benches/` and `examples/` folders get no rules.".to_string());
    }
    files.extend(for_join);

    Plan {
        rules,
        notes,
        unknown_features: enabled.unknown,
        files,
        stand_ins,
    }
}

/// A dependency's label and its crate's name, or why it has no label.
fn label(dependency: &Dependency, module_root: &Path) -> Result<(String, String), String> {
    let Some(dir) = &dependency.dir else {
        return Err(match dependency.class {
            DependencyClass::Plain => "has no label yet".to_string(),
            _ => format!("has no label yet: {}", dependency.note),
        });
    };
    let (Ok(root), Ok(folder)) = (fs::canonicalize(module_root), fs::canonicalize(dir)) else {
        return Err("is a path dependency whose folder wasn't found".to_string());
    };
    let Ok(below) = folder.strip_prefix(&root) else {
        return Err("is a path dependency outside this Bazel module".to_string());
    };
    let Some(name) = manifest::library_name(&folder) else {
        return Err("is a path dependency with no name in its `Cargo.toml`".to_string());
    };
    let package: Vec<String> = below
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok((format!("//{}:{name}", package.join("/")), name))
}

fn copy(entries: &[Entry]) -> Vec<Entry> {
    entries
        .iter()
        .map(|entry| Entry {
            text: entry.text.clone(),
            comment: entry.comment,
        })
        .collect()
}

/// Labels of this package come first, then this module's, then others. Reminders come
/// last, in the order that they were added.
fn order(entries: &mut [Entry]) {
    fn key(entry: &Entry) -> (u8, &str) {
        match entry.text.as_str() {
            _ if entry.comment => (3, ""),
            text if text.starts_with("\":") => (0, text),
            text if text.starts_with("\"//") => (1, text),
            text => (2, text),
        }
    }
    entries.sort_by(|a, b| key(a).cmp(&key(b)));
}

/// Where buildifier puts an attribute: the name first, then sources, and `deps` last.
fn priority(attribute: &str) -> i8 {
    match attribute {
        "srcs" => -1,
        "deps" => 1,
        _ => 0,
    }
}

/// Turns a Cargo name into one that a rule can have.
pub fn identifier(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() || out.starts_with(|first: char| first.is_ascii_digit()) {
        out.insert(0, '_');
    }
    if KEYWORDS.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// Takes `wanted`, or the first numbered form of it that is free.
fn unique(wanted: String, taken: &mut BTreeSet<String>) -> String {
    let mut name = wanted.clone();
    let mut number = 2;
    while !taken.insert(name.clone()) {
        name = format!("{wanted}_{number}");
        number += 1;
    }
    name
}

/// A Starlark string.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The longest line that a list may take before it gets a line for each entry.
const WIDTH: usize = 100;

/// Writes a list or a dictionary after `used` columns of its line.
fn collection(out: &mut String, entries: &[Entry], open: char, close: char, used: usize) {
    let texts: Vec<&str> = entries.iter().map(|entry| entry.text.as_str()).collect();
    let inline = format!("{open}{}{close}", texts.join(", "));
    match entries {
        _ if entries.iter().all(|entry| !entry.comment)
            && (entries.len() < 2 || used + inline.len() < WIDTH) =>
        {
            out.push_str(&inline);
        }
        _ => {
            let _ = writeln!(out, "{open}");
            for entry in entries {
                if entry.comment {
                    let _ = writeln!(out, "        # {}", entry.text);
                } else {
                    let _ = writeln!(out, "        {},", entry.text);
                }
            }
            let _ = write!(out, "    {close}");
        }
    }
}

/// The rules as Starlark, in buildifier's layout.
pub fn rules_text(rules: &[Rule]) -> String {
    let mut out = String::new();
    for (index, rule) in rules.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let _ = writeln!(out, "{}(", rule.kind);
        let _ = writeln!(out, "    name = {},", quote(&rule.name));
        for (name, value) in &rule.attributes {
            let start = format!("    {name} = ");
            out.push_str(&start);
            match value {
                Value::Text(text) => out.push_str(&quote(text)),
                Value::Flag(flag) => out.push_str(if *flag { "True" } else { "False" }),
                Value::Raw(text) => out.push_str(text),
                Value::List(entries) => collection(&mut out, entries, '[', ']', start.len()),
                Value::Map(entries) => collection(&mut out, entries, '{', '}', start.len()),
            }
            out.push_str(",\n");
        }
        out.push_str(")\n");
    }
    out
}

/// A whole `BUILD.bazel`.
pub fn build_file(rules: &[Rule]) -> String {
    let kinds: BTreeSet<&str> = rules.iter().map(|rule| rule.kind).collect();
    let (c, rattle): (Vec<&str>, Vec<&str>) = kinds.into_iter().partition(|kind| is_c(kind));
    let mut loads = format!(
        "load({}, {})\n",
        quote(RULES_FILE),
        rattle.into_iter().map(quote).collect::<Vec<_>>().join(", "),
    );
    // buildifier sorts loads by their file, and `@rattle` comes before `@rules_cc`.
    for kind in c {
        let _ = writeln!(
            loads,
            "load({}, {})",
            quote(&format!("@rules_cc//cc:{kind}.bzl")),
            quote(kind)
        );
    }
    format!(
        "# Written by `rattleify init` from Cargo.toml, for the rules of anthropics/rattle@{}.\n\n{loads}\n{}",
        &RATTLE_COMMIT[..7],
        rules_text(rules),
    )
}

/// Whether a rule is one of `rules_cc`'s, which the module then has to depend on.
pub fn is_c(kind: &str) -> bool {
    kind.starts_with("cc_")
}

/// The version of `rules_cc` that Rattle's own module asks for at the commit above.
pub const RULES_CC: &str = "0.2.18";

/// Rattle's own allocator, which a program with a `main` gets without asking.
const HEAP: &str = "@rattle//library/heap";
/// The root of the crate that marks it for a port that C loads.
const ALLOCATOR_FILE: &str = "rattle_allocator.rs";
const ALLOCATOR_TEXT: &str =
    "//! The allocator of this port when a C program loads it. `rattleify init --join` wrote this
//! file. Cargo doesn't read it.
//!
//! Rattle gives its default allocator only to a crate with a `main`, and a port that is joined
//! under a C program has none. So this crate marks Rattle's own heap as the global allocator.

#[global_allocator]
static HEAP: heap::Heap = heap::Heap;
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_identifiers() {
        assert_eq!(identifier("my-tool"), "my_tool");
        assert_eq!(identifier("2048"), "_2048");
        assert_eq!(identifier("loop"), "loop_");
        assert_eq!(identifier("plain"), "plain");
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let mut taken = BTreeSet::new();
        assert_eq!(unique("a".to_string(), &mut taken), "a");
        assert_eq!(unique("a".to_string(), &mut taken), "a_2");
        assert_eq!(unique("a".to_string(), &mut taken), "a_3");
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(quote("plain"), "\"plain\"");
        assert_eq!(quote("a \"b\" \\ c\n"), "\"a \\\"b\\\" \\\\ c\\n\"");
    }

    #[test]
    fn labels_are_ordered_as_buildifier_does() {
        let mut entries = vec![
            Entry::todo("`z` has no label yet".to_string()),
            Entry::label("@rattle//library/std"),
            Entry::label("//crates/b:b"),
            Entry::label(":a"),
            Entry::label("//crates/a:a"),
        ];
        order(&mut entries);
        let texts: Vec<&str> = entries.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "\":a\"",
                "\"//crates/a:a\"",
                "\"//crates/b:b\"",
                "\"@rattle//library/std\"",
                "TODO: `z` has no label yet"
            ]
        );
    }

    #[test]
    fn rules_are_laid_out() {
        let rules = [
            Rule {
                kind: "rattle_library",
                name: "one".to_string(),
                attributes: vec![
                    ("const_eval", Value::Flag(true)),
                    ("crate_edition", Value::Text("2021".to_string())),
                    (
                        "crate_env",
                        Value::Map(vec![
                            Entry::pair("CARGO_PKG_VERSION", "1.2.3"),
                            Entry::todo("\"OUT_DIR\": \"...\"".to_string()),
                        ]),
                    ),
                    ("crate_features", Value::List(Vec::new())),
                    ("deps", Value::List(vec![Entry::label(STD)])),
                ],
            },
            Rule {
                kind: "rattle_test",
                name: "one_test".to_string(),
                attributes: vec![("crate", Value::Text(":one".to_string()))],
            },
        ];
        assert_eq!(
            rules_text(&rules),
            "rattle_library(
    name = \"one\",
    const_eval = True,
    crate_edition = \"2021\",
    crate_env = {
        \"CARGO_PKG_VERSION\": \"1.2.3\",
        # TODO: \"OUT_DIR\": \"...\"
    },
    crate_features = [],
    deps = [\"@rattle//library/std\"],
)

rattle_test(
    name = \"one_test\",
    crate = \":one\",
)
"
        );
        let file = build_file(&rules);
        assert!(file.starts_with("# Written by `rattleify init`"), "{file}");
        assert!(
            file.contains(
                "load(\"@rattle//bazel:rules.bzl\", \"rattle_library\", \"rattle_test\")\n"
            ),
            "{file}"
        );
    }
}
