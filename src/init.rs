//! `init`: writes the Bazel files that a crate needs to build with Rattle.
//!
//! The module's files follow Rattle's own example of a module outside its
//! repository, `rattle/tests/outside`. Nothing that is already there with
//! other contents is replaced unless `--force` says so.

use crate::bazel::{self, Plan};
use crate::rules::RATTLE_COMMIT;
use serde::Serialize;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path};

/// Rattle's `.bazelversion` at the commit that the rules were read from.
const BAZEL_VERSION: &str = "9.3.1";
/// Where Rattle is looked for when `--rattle` doesn't say: beside the module.
const BESIDE: &str = "../rattle/rattle";
/// What Rattle's example keeps out of git.
const IGNORED: &[&str] = &["/bazel-*", "/MODULE.bazel.lock"];

pub struct Options {
    /// The `rattle/` folder of a checkout of anthropics/rattle.
    pub rattle: Option<String>,
    pub force: bool,
    pub dry_run: bool,
}

/// A crate to write a `BUILD.bazel` for.
pub struct Crate<'a> {
    pub name: &'a str,
    pub dir: &'a Path,
    pub plan: &'a Plan,
    /// Its verdict's line, if a scan found it blocked.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// It wasn't there.
    Wrote,
    /// It was there with other contents, and `--force` was given.
    Replaced,
    /// It was there with other contents, and still is.
    Kept,
    /// It was there with these contents.
    Unchanged,
    /// It was there, and got more lines.
    Extended,
}

#[derive(Debug, Serialize)]
pub struct File {
    /// Relative to the module's folder, with forward slashes.
    pub path: String,
    pub action: Action,
    /// The rules that it has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// What it holds now, or under `--dry-run` what it would hold.
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub rattleify: &'static str,
    /// The commit of anthropics/rattle that the rules were read from.
    pub rattle_commit: &'static str,
    /// The folder of `MODULE.bazel`.
    pub module_root: String,
    pub dry_run: bool,
    pub files: Vec<File>,
    /// What is left for a person to do.
    pub notes: Vec<String>,
}

/// A path without Windows' `\\?\` and with forward slashes.
fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.replace('\\', "/")
}

/// The way from the folder `from` to `to`, if they are on one drive.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let (from, to) = (fs::canonicalize(from).ok()?, fs::canonicalize(to).ok()?);
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); from.len() - shared];
    parts.extend(
        to[shared..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    Some(if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    })
}

struct Rattle {
    /// Its folder, as the module's files name it.
    path: String,
    bazel_version: String,
    note: Option<String>,
}

fn is_rattle(folder: &Path) -> bool {
    folder.join("bazel/rules.bzl").is_file()
}

fn bazel_version(folder: &Path) -> String {
    fs::read_to_string(folder.join(".bazelversion"))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| BAZEL_VERSION.to_string())
}

fn find_rattle(given: Option<&str>, module_root: &Path) -> Result<Rattle, String> {
    let Some(given) = given else {
        let beside = module_root.join(BESIDE);
        let found = is_rattle(&beside);
        return Ok(Rattle {
            path: BESIDE.to_string(),
            bazel_version: if found {
                bazel_version(&beside)
            } else {
                BAZEL_VERSION.to_string()
            },
            note: (!found).then(|| {
                format!(
                    "`MODULE.bazel` and `.bazelrc` look for Rattle's `rattle/` folder at `{BESIDE}`, beside this module. It isn't there yet. `--rattle <FOLDER>` names another place."
                )
            }),
        });
    };

    let folder = Path::new(given);
    if !folder.exists() {
        return Ok(Rattle {
            path: given.replace('\\', "/"),
            bazel_version: BAZEL_VERSION.to_string(),
            note: Some(format!(
                "`{given}` isn't on this machine, so `MODULE.bazel` and `.bazelrc` have it as you wrote it."
            )),
        });
    }
    let folder = if is_rattle(folder) {
        folder.to_path_buf()
    } else if is_rattle(&folder.join("rattle")) {
        // The repository's own folder was given.
        folder.join("rattle")
    } else {
        return Err(format!(
            "{given} has no `bazel/rules.bzl`, so it isn't the `rattle/` folder of a checkout of anthropics/rattle"
        ));
    };
    let path = relative(module_root, &folder)
        .unwrap_or_else(|| plain(&fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone())));
    Ok(Rattle {
        path,
        bazel_version: bazel_version(&folder),
        note: None,
    })
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.as_bytes().get(1) == Some(&b':')
}

fn module_file(rattle: &str) -> String {
    format!(
        "\"\"\"Builds the crates here with Rattle. Written by `rattleify init`.\"\"\"

bazel_dep(name = \"rattle\")

# The `rattle/` folder of a checkout of https://github.com/anthropics/rattle.
# `.bazelrc` has this path too.
local_path_override(
    module_name = \"rattle\",
    path = {},
)
",
        bazel::quote(rattle)
    )
}

fn bazelrc(rattle: &str) -> String {
    let prefix = if is_absolute(rattle) {
        ""
    } else {
        "%workspace%/"
    };
    format!(
        "# Takes the options that you set in Rattle's folder, if you set any.\ntry-import {prefix}{rattle}/user.bazelrc\n"
    )
}

/// `existing` with the lines of `wanted` that it lacks.
fn with_lines(existing: &str, wanted: &[&str]) -> String {
    let has = |line: &str| {
        existing
            .lines()
            .map(str::trim)
            .any(|own| own == line || own == line.trim_start_matches('/'))
    };
    let mut out = existing.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for line in wanted {
        if !has(line) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n") == b.replace("\r\n", "\n")
}

struct Writer<'a> {
    module_root: &'a Path,
    options: &'a Options,
    files: Vec<File>,
    notes: Vec<String>,
}

impl Writer<'_> {
    fn shown(&self, path: &Path) -> String {
        relative(self.module_root, path.parent().unwrap_or(Path::new(".")))
            .map(|folder| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if folder == "." {
                    name.into_owned()
                } else {
                    format!("{folder}/{name}")
                }
            })
            .unwrap_or_else(|| plain(path))
    }

    fn write(&self, path: &Path, content: &str) -> Result<(), String> {
        if self.options.dry_run {
            return Ok(());
        }
        fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Writes a file, unless one is there with other contents.
    fn put(&mut self, path: &Path, content: String, rules: Vec<String>) -> Result<Action, String> {
        let shown = self.shown(path);
        let existing = match fs::read(path) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let action = match &existing {
            None => Action::Wrote,
            Some(existing) if same(existing, &content) => Action::Unchanged,
            Some(_) if self.options.force => Action::Replaced,
            Some(_) => Action::Kept,
        };
        let content = match (action, existing) {
            (Action::Kept, Some(existing)) => {
                self.notes.push(format!(
                    "`{shown}` was already there with other contents, so it was kept. `--force` replaces it."
                ));
                existing
            }
            (Action::Wrote | Action::Replaced, _) => {
                self.write(path, &content)?;
                content
            }
            _ => content,
        };
        self.files.push(File {
            path: shown,
            action,
            rules,
            content,
        });
        Ok(action)
    }

    /// Adds lines to a file, or starts it with them.
    fn extend(&mut self, path: &Path, lines: &[&str]) -> Result<(), String> {
        let existing = match fs::read(path) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let content = with_lines(existing.as_deref().unwrap_or_default(), lines);
        let action = match &existing {
            None => Action::Wrote,
            Some(existing) if *existing == content => Action::Unchanged,
            Some(_) => Action::Extended,
        };
        if action != Action::Unchanged {
            self.write(path, &content)?;
        }
        self.files.push(File {
            path: self.shown(path),
            action,
            rules: Vec::new(),
            content,
        });
        Ok(())
    }
}

pub fn run(module_root: &Path, crates: &[Crate], options: &Options) -> Result<Outcome, String> {
    let rattle = find_rattle(options.rattle.as_deref(), module_root)?;
    let mut writer = Writer {
        module_root,
        options,
        files: Vec::new(),
        notes: Vec::new(),
    };
    writer.notes.extend(rattle.note);

    // The module's own files.
    let module = module_root.join("MODULE.bazel");
    if writer.put(&module, module_file(&rattle.path), Vec::new())? == Action::Kept {
        let names_rattle =
            fs::read_to_string(&module).is_ok_and(|text| text.contains("name = \"rattle\""));
        if !names_rattle {
            writer.notes.push(format!(
                "`MODULE.bazel` doesn't name Rattle. It needs `bazel_dep(name = \"rattle\")` and a `local_path_override` whose `path` is `{}`.",
                rattle.path
            ));
        }
    }
    writer.put(
        &module_root.join(".bazelversion"),
        format!("{}\n", rattle.bazel_version),
        Vec::new(),
    )?;
    writer.put(
        &module_root.join(".bazelrc"),
        bazelrc(&rattle.path),
        Vec::new(),
    )?;
    writer.extend(&module_root.join(".gitignore"), IGNORED)?;

    // A `BUILD.bazel` beside each `Cargo.toml`.
    for one in crates {
        if let Some(verdict) = &one.blocked {
            writer.notes.push(format!(
                "{}: {verdict}, so its build fails until `rattleify scan` finds none.",
                one.name
            ));
        }
        for note in &one.plan.notes {
            writer.notes.push(format!("{}: {note}", one.name));
        }
        if one.plan.rules.is_empty() {
            continue;
        }
        let path = one.dir.join("BUILD.bazel");
        // Bazel reads `BUILD.bazel` before `BUILD`, so a new one would hide the other.
        if !path.exists() && one.dir.join("BUILD").is_file() && !options.force {
            let shown = writer.shown(&one.dir.join("BUILD"));
            writer.notes.push(format!(
                "`{shown}` is already there, and a `BUILD.bazel` beside it would hide it, so none was written. `--force` writes one."
            ));
            continue;
        }
        let rules = one
            .plan
            .rules
            .iter()
            .map(|rule| rule.name.clone())
            .collect();
        writer.put(&path, bazel::build_file(&one.plan.rules), rules)?;
    }

    Ok(Outcome {
        rattleify: env!("CARGO_PKG_VERSION"),
        rattle_commit: RATTLE_COMMIT,
        module_root: plain(module_root),
        dry_run: options.dry_run,
        files: writer.files,
        notes: writer.notes,
    })
}

pub fn text(outcome: &Outcome) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "rattleify {} (unofficial). Bazel files for Rattle at anthropics/rattle@{}.",
        outcome.rattleify,
        &outcome.rattle_commit[..7],
    );
    let _ = writeln!(out, "\nBazel module in {}", outcome.module_root);
    let width = outcome
        .files
        .iter()
        .map(|file| file.path.len())
        .max()
        .unwrap_or(0);
    let action = |file: &File| match (file.action, outcome.dry_run) {
        (Action::Wrote, false) => "wrote",
        (Action::Wrote, true) => "would write",
        (Action::Replaced, false) => "replaced",
        (Action::Replaced, true) => "would replace",
        (Action::Extended, false) => "added to",
        (Action::Extended, true) => "would add to",
        (Action::Kept, _) => "kept",
        (Action::Unchanged, _) => "unchanged",
    };
    let action_width = outcome
        .files
        .iter()
        .map(|file| action(file).len())
        .max()
        .unwrap_or(0);
    for file in &outcome.files {
        let mut line = format!("  {:action_width$}  {:width$}", action(file), file.path);
        if !file.rules.is_empty() {
            let _ = write!(line, "  {}", file.rules.join(", "));
        }
        let _ = writeln!(out, "{}", line.trim_end());
    }

    if outcome.dry_run {
        for file in &outcome.files {
            if matches!(file.action, Action::Kept | Action::Unchanged) {
                continue;
            }
            let _ = writeln!(out, "\n--- {}", file.path);
            out.push_str(&file.content);
            if !file.content.ends_with('\n') {
                out.push('\n');
            }
        }
    }

    if !outcome.notes.is_empty() {
        let _ = writeln!(out, "\nLeft for you");
        for note in &outcome.notes {
            crate::report::wrapped(&mut out, "  - ", "    ", note);
        }
    }

    let _ = writeln!(
        out,
        "\nNext, on x86-64 Linux with Rattle checked out, in the module's folder:"
    );
    let _ = writeln!(out, "    bazel build //...");
    let _ = writeln!(out, "    bazel test //...");
    out.push('\n');
    crate::report::wrapped(
        &mut out,
        "",
        "",
        "These files follow Rattle's own example of a module outside its repository, `rattle/tests/outside`. rattleify hasn't run a Rattle build on them, so the first build is the check.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lines_are_added_once() {
        assert_eq!(with_lines("", IGNORED), "/bazel-*\n/MODULE.bazel.lock\n");
        assert_eq!(
            with_lines("/target", IGNORED),
            "/target\n/bazel-*\n/MODULE.bazel.lock\n"
        );
        let full = "/target\nbazel-*\n/MODULE.bazel.lock\n";
        assert_eq!(
            with_lines(full, IGNORED),
            full,
            "`bazel-*` covers `/bazel-*`"
        );
    }

    #[test]
    fn line_endings_dont_make_a_file_differ() {
        assert!(same("a\r\nb\r\n", "a\nb\n"));
        assert!(!same("a\nb\n", "a\nc\n"));
    }

    #[test]
    fn the_module_names_rattles_folder() {
        let module = module_file("../rattle/rattle");
        assert!(module.contains("bazel_dep(name = \"rattle\")"), "{module}");
        assert!(
            module.contains("    path = \"../rattle/rattle\",\n"),
            "{module}"
        );
        assert_eq!(
            bazelrc("../rattle/rattle").lines().last(),
            Some("try-import %workspace%/../rattle/rattle/user.bazelrc")
        );
        assert_eq!(
            bazelrc("/opt/rattle/rattle").lines().last(),
            Some("try-import /opt/rattle/rattle/user.bazelrc")
        );
        assert_eq!(
            bazelrc("C:/code/rattle/rattle").lines().last(),
            Some("try-import C:/code/rattle/rattle/user.bazelrc")
        );
    }

    #[test]
    fn one_folder_is_found_from_another() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(relative(&here, &here).as_deref(), Some("."));
        assert_eq!(relative(&here.join("src"), &here).as_deref(), Some(".."));
        assert_eq!(relative(&here, &here.join("src")).as_deref(), Some("src"));
        assert_eq!(
            relative(&here.join("src"), &here.join("tests")).as_deref(),
            Some("../tests")
        );
    }
}
