//! `init`: writes the Bazel files that a crate needs to build with Rattle.
//!
//! The module's files follow Rattle's own example of a module outside its
//! repository, `rattle/tests/outside`. Nothing that is already there with
//! other contents is replaced unless `--replace` names it or `--force` is given.

use crate::bazel::{self, Plan};
use crate::rules::RATTLE_COMMIT;
use crate::standin;
use serde::Serialize;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Rattle's `.bazelversion` at the commit that the rules were read from.
const BAZEL_VERSION: &str = "9.3.1";
/// Where Rattle is looked for when `--rattle` doesn't say: beside the module.
const BESIDE: &str = "../rattle/rattle";
/// What Rattle's example keeps out of git.
const IGNORED: &[&str] = &["/bazel-*", "/MODULE.bazel.lock"];
/// A file with more lines than this is shown in part under `--dry-run`.
const LONG: usize = 80;
/// How many of its lines are shown.
const SHOWN: usize = 40;

pub struct Options {
    /// The `rattle/` folder of a checkout of anthropics/rattle.
    pub rattle: Option<String>,
    /// Files to replace if they are there with other contents.
    pub replace: Vec<PathBuf>,
    /// Replace every such file.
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
    /// It was there with other contents, and `--replace` named it or `--force` was given.
    Replaced,
    /// It was there with other contents, and still is.
    Kept,
    /// It was there with these contents.
    Unchanged,
    /// It was there, and got more lines.
    Extended,
    /// What `--dry-run` says where a run would say `Wrote`.
    WouldWrite,
    /// What `--dry-run` says where a run would say `Replaced`.
    WouldReplace,
    /// What `--dry-run` says where a run would say `Extended`.
    WouldExtend,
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

/// The folder that a module file's `local_path_override` gives for Rattle, if it has one.
fn overridden(module_text: &str) -> Option<String> {
    for block in module_text.split("local_path_override").skip(1) {
        let block = &block[..block.find(')').unwrap_or(block.len())];
        let value = |key: &str| {
            let rest = block[block.find(key)? + key.len()..].trim_start();
            let rest = rest.strip_prefix('=')?.trim_start().strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_string())
        };
        if value("module_name").as_deref() == Some("rattle") {
            return value("path");
        }
    }
    None
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.as_bytes().get(1) == Some(&b':')
}

fn module_file(rattle: &str, with_c: bool) -> String {
    let mut text = format!(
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
    );
    if with_c {
        let _ = write!(
            text,
            "\n# For the C program that a port is joined under. Rattle's own module asks for this version.\nbazel_dep(name = \"rules_cc\", version = \"{}\")\n",
            bazel::RULES_CC
        );
    }
    text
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

/// Where a file is, however the way to it was written. The file needn't be there, but
/// its folder has to be.
fn place(path: &Path) -> Option<PathBuf> {
    if let Ok(whole) = fs::canonicalize(path) {
        return Some(whole);
    }
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Some(fs::canonicalize(folder).ok()?.join(path.file_name()?))
}

/// The files that `--replace` names. Each has to be one that `init` writes whole here.
fn named(given: &[PathBuf], module_root: &Path, crates: &[Crate]) -> Result<Vec<PathBuf>, String> {
    if given.is_empty() {
        return Ok(Vec::new());
    }
    let mut written: Vec<PathBuf> = ["MODULE.bazel", ".bazelversion", ".bazelrc"]
        .iter()
        .filter_map(|name| place(&module_root.join(name)))
        .collect();
    written.extend(
        crates
            .iter()
            .filter(|one| !one.plan.rules.is_empty())
            .filter_map(|one| place(&one.dir.join("BUILD.bazel"))),
    );
    written.extend(crates.iter().flat_map(|one| {
        one.plan
            .files
            .iter()
            .filter_map(|file| place(&one.dir.join(&file.path)))
    }));
    let ignore = place(&module_root.join(".gitignore"));

    let mut places = Vec::new();
    for one in given {
        // As a shell reads it, from here, or as `init` prints it, from the module's folder.
        let meant: Vec<PathBuf> = [place(one), place(&module_root.join(one))]
            .into_iter()
            .flatten()
            .collect();
        if let Some(found) = meant.iter().find(|place| written.contains(place)) {
            places.push(found.clone());
        } else if meant.iter().any(|place| Some(place) == ignore.as_ref()) {
            return Err(format!(
                "`--replace {}`: `init` only adds lines to `.gitignore`, so there is nothing to replace",
                one.display()
            ));
        } else {
            return Err(format!(
                "`--replace {}`: `init` doesn't write that file here. `rattleify init --dry-run` lists the files that it writes.",
                one.display()
            ));
        }
    }
    Ok(places)
}

/// Whether an earlier run of `init` wrote a source file, going by how each one starts.
fn is_ours(text: &str) -> bool {
    text.lines()
        .take(3)
        .any(|line| line.contains("`rattleify init` wrote"))
}

/// A path as it goes on a command line.
fn argument(path: &str) -> String {
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path.to_string()
    }
}

struct Writer<'a> {
    module_root: &'a Path,
    options: &'a Options,
    /// Where the files that `--replace` names are.
    replace: Vec<PathBuf>,
    files: Vec<File>,
    notes: Vec<String>,
}

impl Writer<'_> {
    fn shown(&self, path: &Path) -> String {
        // A folder that isn't there yet is named from the nearest one that is.
        let mut folder = path.parent().unwrap_or(Path::new("."));
        let mut below = vec![path.file_name().unwrap_or_default().to_string_lossy()];
        while !folder.is_dir()
            && let (Some(parent), Some(name)) = (folder.parent(), folder.file_name())
        {
            below.push(name.to_string_lossy());
            folder = parent;
        }
        below.reverse();
        let below = below.join("/");
        relative(self.module_root, folder)
            .map(|folder| {
                if folder == "." {
                    below
                } else {
                    format!("{folder}/{below}")
                }
            })
            .unwrap_or_else(|| plain(path))
    }

    fn write(&self, path: &Path, content: &str) -> Result<(), String> {
        if self.options.dry_run {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Whether a file that is there with other contents is to be replaced.
    fn replaces(&self, path: &Path) -> bool {
        self.options.force || place(path).is_some_and(|place| self.replace.contains(&place))
    }

    /// What a run that writes nothing says for what it would do.
    fn told(&self, action: Action) -> Action {
        match action {
            Action::Wrote if self.options.dry_run => Action::WouldWrite,
            Action::Replaced if self.options.dry_run => Action::WouldReplace,
            Action::Extended if self.options.dry_run => Action::WouldExtend,
            other => other,
        }
    }

    /// Writes a file, unless one is there with other contents and isn't to be replaced.
    fn put(&mut self, path: &Path, content: String, rules: Vec<String>) -> Result<Action, String> {
        self.put_as(path, content, rules, false)
    }

    /// Writes a source file that `init` makes from the crate's other files. One that an
    /// earlier run wrote is replaced, since nobody is meant to edit it.
    fn put_generated(&mut self, path: &Path, content: String) -> Result<Action, String> {
        self.put_as(path, content, Vec::new(), true)
    }

    fn put_as(
        &mut self,
        path: &Path,
        content: String,
        rules: Vec<String>,
        generated: bool,
    ) -> Result<Action, String> {
        let shown = self.shown(path);
        let existing = match fs::read(path) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let action = match &existing {
            None => Action::Wrote,
            Some(existing) if same(existing, &content) => Action::Unchanged,
            Some(_) if self.replaces(path) => Action::Replaced,
            Some(existing) if generated && is_ours(existing) => Action::Replaced,
            Some(_) => Action::Kept,
        };
        let content = match (action, existing) {
            (Action::Kept, Some(existing)) => {
                self.notes.push(format!(
                    "`{shown}` was already there with other contents, so it was kept. `--replace {}` replaces it.",
                    argument(&shown)
                ));
                existing
            }
            (Action::Wrote | Action::Replaced, _) => {
                self.write(path, &content)?;
                content
            }
            _ => content,
        };
        let action = self.told(action);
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
            action: self.told(action),
            rules: Vec::new(),
            content,
        });
        Ok(())
    }
}

pub fn run(module_root: &Path, crates: &[Crate], options: &Options) -> Result<Outcome, String> {
    let mut rattle = find_rattle(options.rattle.as_deref(), module_root)?;
    let mut writer = Writer {
        module_root,
        options,
        replace: named(&options.replace, module_root, crates)?,
        files: Vec::new(),
        notes: Vec::new(),
    };

    // The module's own files.
    let module = module_root.join("MODULE.bazel");
    let with_c = crates
        .iter()
        .any(|one| one.plan.rules.iter().any(|rule| bazel::is_c(rule.kind)));
    if writer.put(&module, module_file(&rattle.path, with_c), Vec::new())? != Action::Kept {
        // The note is about the folder that was just written. A file that was kept says
        // for itself where Rattle is.
        writer.notes.extend(rattle.note);
    } else {
        let kept = fs::read_to_string(&module).unwrap_or_default();
        if with_c && !kept.contains("name = \"rules_cc\"") {
            writer.notes.push(format!(
                "`MODULE.bazel` doesn't name `rules_cc`, which the C program of `--join` needs: add `bazel_dep(name = \"rules_cc\", version = \"{}\")`.",
                bazel::RULES_CC
            ));
        }
        if !kept.contains("name = \"rattle\"") {
            writer.notes.push(format!(
                "`MODULE.bazel` doesn't name Rattle. It needs `bazel_dep(name = \"rattle\")` and a `local_path_override` whose `path` is `{}`.",
                rattle.path
            ));
        }
        // The kept file says where Rattle is. Unless `--rattle` says otherwise, the other
        // files follow it.
        if options.rattle.is_none()
            && let Some(path) = overridden(&kept)
        {
            let folder = if is_absolute(&path) {
                PathBuf::from(&path)
            } else {
                module_root.join(&path)
            };
            if is_rattle(&folder) {
                rattle.bazel_version = bazel_version(&folder);
            }
            rattle.path = path;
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
        if !path.exists() && one.dir.join("BUILD").is_file() && !writer.replaces(&path) {
            let shown = writer.shown(&one.dir.join("BUILD"));
            writer.notes.push(format!(
                "`{shown}` is already there, and a `BUILD.bazel` beside it would hide it, so none was written. `--replace {}` writes one.",
                argument(&format!("{shown}.bazel"))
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
        for file in &one.plan.files {
            writer.put_generated(&one.dir.join(&file.path), file.content.clone())?;
        }
    }

    // The stand-ins that those rules name: one folder each, for the whole module.
    let used: Vec<&standin::Use> = crates
        .iter()
        .flat_map(|one| one.plan.stand_ins.iter())
        .collect();
    for wanted in standin::wanted(&used) {
        let Some(found) = standin::find(wanted.name) else {
            continue;
        };
        let folder = module_root.join(standin::FOLDER).join(found.name);
        let wanted = match fs::read_to_string(folder.join("BUILD.bazel")) {
            Ok(existing) => standin::with_features_of(&existing, wanted),
            Err(_) => wanted,
        };
        writer.put_as(
            &folder.join("BUILD.bazel"),
            standin::build_file(&wanted),
            vec![found.name.to_string()],
            true,
        )?;
        for (path, text) in found.files {
            writer.put_generated(&folder.join(path), standin::file_text(found, path, text))?;
        }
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
    let action = |file: &File| match file.action {
        Action::Wrote => "wrote",
        Action::WouldWrite => "would write",
        Action::Replaced => "replaced",
        Action::WouldReplace => "would replace",
        Action::Extended => "added to",
        Action::WouldExtend => "would add to",
        Action::Kept => "kept",
        Action::Unchanged => "unchanged",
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
            // A replay can run to thousands of lines, which `--json` has in full.
            let lines = file.content.lines().count();
            if lines > LONG {
                for line in file.content.lines().take(SHOWN) {
                    let _ = writeln!(out, "{line}");
                }
                let _ = writeln!(out, "... and {} more lines", lines - SHOWN);
                continue;
            }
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
        "\nNext, on x86-64 Linux with Rattle checked out and Bazel installed, in the module's folder:"
    );
    let _ = writeln!(out, "    rattleify build");
    out.push('\n');
    crate::report::wrapped(
        &mut out,
        "",
        "",
        "It builds without proofs, then with them, then runs the tests, and says which crates Rattle proved. By hand, that is `bazel build //...`, and `bazel test //...` if a crate has tests. The first build of a module also builds Rattle's standard library, which takes minutes.",
    );
    out.push('\n');
    crate::report::wrapped(
        &mut out,
        "",
        "",
        "These files follow Rattle's own example of a module outside its repository, `rattle/tests/outside`. Rattle builds one small crate that was set up this way, in rattleify's own tests on GitHub. For any other crate, the first build is the check.",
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
    fn a_module_file_says_where_rattle_is() {
        let written = module_file("../rattle/rattle", false);
        assert_eq!(overridden(&written).as_deref(), Some("../rattle/rattle"));
        let by_hand = "bazel_dep(name = \"rattle\")\nlocal_path_override(module_name=\"other\", path=\"/x\")\nlocal_path_override(\n    path = \"/srv/rattle/rattle\",\n    module_name = \"rattle\",\n)\n";
        assert_eq!(overridden(by_hand).as_deref(), Some("/srv/rattle/rattle"));
        assert_eq!(overridden("bazel_dep(name = \"rattle\")\n"), None);
        let one_line = "bazel_dep(name = \"rattle\")\nlocal_path_override(module_name = \"rattle\", path = \"/srv/rattle/rattle\")\n";
        assert_eq!(overridden(one_line).as_deref(), Some("/srv/rattle/rattle"));
    }

    #[test]
    fn the_module_names_rattles_folder() {
        let module = module_file("../rattle/rattle", false);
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
