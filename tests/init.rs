//! Runs the built `rattleify init` on the crates in `tests/fixtures`, and on copies of them.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn run_in(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rattleify"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .expect("rattleify runs")
}

/// Runs `init` with `--json`, and gives what it did.
fn init_in(folder: &Path, arguments: &[&str]) -> Value {
    let mut all = vec!["init"];
    all.extend(arguments);
    all.push("--json");
    let output = run_in(folder, &all);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON")
}

/// Shows what `init` would write for a fixture, and writes nothing.
fn preview(arguments: &[&str]) -> Value {
    let mut all = arguments.to_vec();
    all.push("--dry-run");
    init_in(Path::new(FIXTURES), &all)
}

fn file<'a>(outcome: &'a Value, path: &str) -> &'a Value {
    outcome["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["path"] == path)
        .unwrap_or_else(|| panic!("no {path} in {:#}", outcome["files"]))
}

fn content<'a>(outcome: &'a Value, path: &str) -> &'a str {
    file(outcome, path)["content"].as_str().unwrap()
}

fn notes(outcome: &Value) -> String {
    let notes: Vec<&str> = outcome["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note.as_str().unwrap())
        .collect();
    notes.join("\n")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A fresh folder with a copy of the workspace fixture in `project/`, and beside it a
/// stand-in for a checkout of Rattle in `rattle/`.
fn sandbox(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    copy(
        &Path::new(FIXTURES).join("workspace"),
        &folder.join("project"),
    );
    let rattle = folder.join("rattle/rattle");
    fs::create_dir_all(rattle.join("bazel")).unwrap();
    fs::write(rattle.join("bazel/rules.bzl"), "").unwrap();
    fs::write(rattle.join(".bazelversion"), "9.9.9\n").unwrap();
    folder
}

#[test]
fn a_dry_run_shows_the_files_and_writes_none() {
    let outcome = preview(&["blocked"]);
    assert_eq!(outcome["dry_run"], true);
    for path in [
        "MODULE.bazel",
        ".bazelversion",
        ".bazelrc",
        ".gitignore",
        "BUILD.bazel",
    ] {
        assert_eq!(file(&outcome, path)["action"], "wrote", "{path}");
        assert!(
            !Path::new(FIXTURES).join("blocked").join(path).exists(),
            "{path} was written"
        );
    }
    assert_eq!(content(&outcome, ".bazelversion"), "9.3.1\n");
    assert!(content(&outcome, "MODULE.bazel").contains("path = \"../rattle/rattle\""));
    assert_eq!(
        content(&outcome, ".gitignore"),
        "/bazel-*\n/MODULE.bazel.lock\n"
    );
}

#[test]
fn each_target_gets_a_rule() {
    let outcome = preview(&["blocked"]);
    let build = content(&outcome, "BUILD.bazel");
    assert!(
        build.contains(
            "load(\"@rattle//bazel:rules.bzl\", \"rattle_binary\", \"rattle_library\", \"rattle_test\")"
        ),
        "{build}"
    );
    assert_eq!(
        file(&outcome, "BUILD.bazel")["rules"],
        serde_json::json!([
            "blocked_crate",
            "blocked_crate_test",
            "blocked_crate_bin",
            "tool"
        ])
    );
    // The library takes the package's name, so the binary of that name gets another.
    assert!(
        build.contains("rattle_library(\n    name = \"blocked_crate\","),
        "{build}"
    );
    assert!(
        build.contains("rattle_binary(\n    name = \"blocked_crate_bin\","),
        "{build}"
    );
    assert!(
        build.contains("    root = \"src/bin/tool.rs\",\n"),
        "{build}"
    );
    assert!(build.contains("        \":blocked_crate\",\n"), "{build}");
    assert!(
        build.contains("    crate = \":blocked_crate\",\n"),
        "{build}"
    );
    assert!(build.contains("    crate_edition = \"2021\",\n"), "{build}");
    assert!(
        build.contains("    crate_features = [\"default\", \"fast\"],\n"),
        "{build}"
    );
    // What it can't label stays visible.
    assert!(
        build.contains("# TODO: `itoa` has no label yet\n"),
        "{build}"
    );
    assert!(
        build.contains("# TODO: `clean` is a path dependency outside this Bazel module\n"),
        "{build}"
    );
    assert!(!build.contains("winapi"), "only for Windows: {build}");

    let notes = notes(&outcome);
    assert!(notes.contains("blocked_crate: BLOCKED"), "{notes}");
    assert!(
        notes.contains("6 dependencies have no label yet"),
        "{notes}"
    );
    assert!(notes.contains("`blocked_crate_bin`"), "{notes}");
    assert!(notes.contains("--rattle <FOLDER>"), "{notes}");
}

#[test]
fn a_workspace_is_one_module() {
    let outcome = preview(&["workspace"]);
    for path in [
        "MODULE.bazel",
        "crates/first/BUILD.bazel",
        "crates/second/BUILD.bazel",
        "crates/third/BUILD.bazel",
    ] {
        assert_eq!(file(&outcome, path)["action"], "wrote", "{path}");
    }
    assert_eq!(
        content(&outcome, "crates/second/BUILD.bazel"),
        "# Written by `rattleify init` from Cargo.toml, for the rules of anthropics/rattle@3237c14.

load(\"@rattle//bazel:rules.bzl\", \"rattle_library\")

rattle_library(
    name = \"second\",
    deps = [\"@rattle//library/std\"],
)
"
    );
    // The settings come from the manifest and from what the code uses.
    assert_eq!(
        content(&outcome, "crates/third/BUILD.bazel"),
        "# Written by `rattleify init` from Cargo.toml, for the rules of anthropics/rattle@3237c14.

load(\"@rattle//bazel:rules.bzl\", \"rattle_binary\", \"rattle_test\")

rattle_binary(
    name = \"third\",
    srcs = glob([\"app/**\"]),
    const_eval = True,
    crate_env = {
        \"CARGO_BIN_NAME\": \"third\",
        \"CARGO_PKG_DESCRIPTION\": \"The \\\"third\\\" one\",
        \"CARGO_PKG_VERSION\": \"1.2.3-beta.1\",
        # TODO: \"OUT_DIR\": \"...\"
    },
    crate_features = [\"default\", \"extra\", \"std\"],
    root = \"app/main.rs\",
    test_deps = [\"//crates/second:second\"],
    deps = [\"//crates/first:first\", \"@rattle//library/std\"],
)

rattle_test(
    name = \"third_test\",
    crate = \":third\",
)
"
    );
    let notes = notes(&outcome);
    assert!(
        notes.contains("third_crate: `crate_env` has no value for OUT_DIR"),
        "{notes}"
    );
}

#[test]
fn a_member_is_set_up_in_its_workspaces_module() {
    let outcome = preview(&["workspace/crates/third"]);
    let paths: Vec<&str> = outcome["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "MODULE.bazel",
            ".bazelversion",
            ".bazelrc",
            ".gitignore",
            "crates/third/BUILD.bazel"
        ]
    );
    assert!(content(&outcome, "crates/third/BUILD.bazel").contains("\"//crates/first:first\""));
}

#[test]
fn features_choose_settings_and_dependencies() {
    let outcome = preview(&["workspace/crates/third", "--features", "both"]);
    let build = content(&outcome, "crates/third/BUILD.bazel");
    assert!(
        build.contains("    crate_features = [\"both\", \"default\", \"extra\", \"std\"],\n"),
        "{build}"
    );
    assert!(
        build.contains(
            "    deps = [\"//crates/first:first\", \"//crates/second:second\", \"@rattle//library/std\"],\n"
        ),
        "the optional dependency is on: {build}"
    );
    let notes = notes(&outcome);
    assert!(
        notes.contains("Cargo gives the crate `second` the name `renamed`"),
        "{notes}"
    );

    let outcome = preview(&["workspace/crates/third", "--no-default-features"]);
    let build = content(&outcome, "crates/third/BUILD.bazel");
    assert!(!build.contains("crate_features"), "{build}");

    let output = run_in(
        Path::new(FIXTURES),
        &["init", "workspace", "--features", "nonesuch", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no crate here has a feature"));
}

#[test]
fn an_unproved_build_says_so_in_each_rule() {
    let outcome = preview(&["workspace/crates/third", "--unproved"]);
    let build = content(&outcome, "crates/third/BUILD.bazel");
    assert_eq!(build.matches("    proved = False,\n").count(), 2, "{build}");
    let proved = preview(&["workspace/crates/third"]);
    assert!(!content(&proved, "crates/third/BUILD.bazel").contains("proved"));
}

#[test]
fn a_procedural_macro_crate_gets_no_rule() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("init-macro");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("src")).unwrap();
    fs::write(
        folder.join("Cargo.toml"),
        "[package]\nname = \"derives\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\nproc-macro = true\n",
    )
    .unwrap();
    fs::write(folder.join("src/lib.rs"), "").unwrap();
    let outcome = init_in(&folder, &[".", "--dry-run"]);
    assert!(
        outcome["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|file| file["path"] != "BUILD.bazel")
    );
    assert!(notes(&outcome).contains("procedural macro crate"));
}

#[test]
fn files_are_written_once_and_never_overwritten_unasked() {
    let folder = sandbox("init-writes");
    let project = folder.join("project");
    fs::write(project.join(".gitignore"), "/target").unwrap();

    // The first run writes everything, and finds Rattle beside the project.
    let outcome = init_in(&project, &["."]);
    assert_eq!(outcome["dry_run"], false);
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "wrote");
    assert_eq!(file(&outcome, ".gitignore")["action"], "extended");
    assert_eq!(
        fs::read_to_string(project.join(".gitignore")).unwrap(),
        "/target\n/bazel-*\n/MODULE.bazel.lock\n"
    );
    assert_eq!(
        fs::read_to_string(project.join(".bazelversion")).unwrap(),
        "9.9.9\n",
        "copied from Rattle's folder"
    );
    assert_eq!(
        fs::read_to_string(project.join(".bazelrc"))
            .unwrap()
            .lines()
            .last(),
        Some("try-import %workspace%/../rattle/rattle/user.bazelrc")
    );
    let written = fs::read_to_string(project.join("crates/third/BUILD.bazel")).unwrap();
    assert_eq!(written, content(&outcome, "crates/third/BUILD.bazel"));
    assert!(!notes(&outcome).contains("--rattle"), "Rattle was found");
    assert!(
        !project.join("BUILD.bazel").exists(),
        "the root has no package"
    );

    // A second run changes nothing.
    let outcome = init_in(&project, &["."]);
    for file in outcome["files"].as_array().unwrap() {
        assert_eq!(file["action"], "unchanged", "{}", file["path"]);
    }

    // An edited file is kept, unless `--force` says otherwise.
    let edited = project.join("crates/second/BUILD.bazel");
    fs::write(&edited, "# mine\n").unwrap();
    let outcome = init_in(&project, &["."]);
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "kept"
    );
    assert_eq!(fs::read_to_string(&edited).unwrap(), "# mine\n");
    assert!(notes(&outcome).contains("`crates/second/BUILD.bazel` was already there"));

    let outcome = init_in(&project, &[".", "--force"]);
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "replaced"
    );
    assert!(
        fs::read_to_string(&edited)
            .unwrap()
            .contains("rattle_library")
    );
}

#[test]
fn rattles_folder_can_be_named() {
    let folder = sandbox("init-rattle");
    let project = folder.join("project");
    fs::rename(folder.join("rattle"), folder.join("checkout")).unwrap();

    // The repository's folder stands for the `rattle/` inside it.
    let outcome = init_in(&project, &[".", "--rattle", "../checkout", "--dry-run"]);
    assert!(
        content(&outcome, "MODULE.bazel").contains("path = \"../checkout/rattle\""),
        "{}",
        content(&outcome, "MODULE.bazel")
    );
    assert_eq!(content(&outcome, ".bazelversion"), "9.9.9\n");
    assert!(!notes(&outcome).contains("--rattle"));

    // A folder for another machine is taken as it is.
    let outcome = init_in(
        &project,
        &[".", "--rattle", "/home/me/rattle/rattle", "--dry-run"],
    );
    assert!(content(&outcome, "MODULE.bazel").contains("path = \"/home/me/rattle/rattle\""));
    assert_eq!(
        content(&outcome, ".bazelrc").lines().last(),
        Some("try-import /home/me/rattle/rattle/user.bazelrc")
    );
    assert!(notes(&outcome).contains("isn't on this machine"));

    // A folder that is there but isn't Rattle's is a mistake.
    let output = run_in(&project, &["init", ".", "--rattle", "crates", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("bazel/rules.bzl"));
}

#[test]
fn a_build_file_without_the_extension_isnt_hidden() {
    let folder = sandbox("init-plain-build");
    let project = folder.join("project");
    fs::write(project.join("crates/first/BUILD"), "# theirs\n").unwrap();
    let outcome = init_in(&project, &["."]);
    assert!(!project.join("crates/first/BUILD.bazel").exists());
    assert!(notes(&outcome).contains("`crates/first/BUILD` is already there"));
    assert!(project.join("crates/second/BUILD.bazel").exists());
}

#[test]
fn the_text_says_what_was_done() {
    let output = run_in(Path::new(FIXTURES), &["init", "clean", "--dry-run"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        text.contains("  would write  BUILD.bazel    clean, clean_test\n"),
        "{text}"
    );
    assert!(text.contains("--- BUILD.bazel\n"), "{text}");
    assert!(text.contains("bazel build //..."), "{text}");
}
