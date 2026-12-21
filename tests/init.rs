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
        assert_eq!(file(&outcome, path)["action"], "would-write", "{path}");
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
        assert_eq!(file(&outcome, path)["action"], "would-write", "{path}");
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

    // A dry run says what it would do, and does none of it.
    let outcome = init_in(&project, &[".", "--dry-run"]);
    assert_eq!(outcome["dry_run"], true);
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "would-write");
    assert_eq!(file(&outcome, ".gitignore")["action"], "would-extend");
    assert!(!project.join("MODULE.bazel").exists());
    assert_eq!(
        fs::read_to_string(project.join(".gitignore")).unwrap(),
        "/target"
    );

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
    assert!(notes(&outcome).contains("`--replace crates/second/BUILD.bazel` replaces it"));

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
    assert!(notes(&outcome).contains("`--replace crates/first/BUILD.bazel` writes one"));
    assert!(project.join("crates/second/BUILD.bazel").exists());

    // Naming the file asks for it.
    let outcome = init_in(&project, &[".", "--replace", "crates/first/BUILD.bazel"]);
    assert_eq!(
        file(&outcome, "crates/first/BUILD.bazel")["action"],
        "wrote"
    );
    assert!(project.join("crates/first/BUILD.bazel").exists());
}

#[test]
fn a_module_that_was_kept_isnt_described_as_the_one_that_init_writes() {
    let folder = sandbox("init-kept-module");
    let project = folder.join("project");
    fs::remove_dir_all(folder.join("rattle")).unwrap();

    // Rattle isn't beside the project, and `init` says where its files look for it.
    let outcome = init_in(&project, &["."]);
    assert!(
        notes(&outcome).contains("look for Rattle's `rattle/` folder at `../rattle/rattle`"),
        "{}",
        notes(&outcome)
    );

    // Once `MODULE.bazel` names another place by hand and is kept, that isn't true of it.
    let module = project.join("MODULE.bazel");
    let mine = fs::read_to_string(&module)
        .unwrap()
        .replace("../rattle/rattle", "/opt/rattle/rattle");
    fs::write(&module, &mine).unwrap();
    let outcome = init_in(&project, &["."]);
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "kept");
    assert!(
        !notes(&outcome).contains("../rattle/rattle"),
        "{}",
        notes(&outcome)
    );
    assert!(notes(&outcome).contains("`MODULE.bazel` was already there"));
}

#[test]
fn the_other_files_follow_a_module_file_that_was_written_by_hand() {
    let folder = sandbox("init-own-module");
    let project = folder.join("project");
    fs::write(
        project.join("MODULE.bazel"),
        "bazel_dep(name = \"rattle\")\nlocal_path_override(module_name = \"rattle\", path = \"/srv/rattle/rattle\")\n",
    )
    .unwrap();

    let outcome = init_in(&project, &["."]);
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "kept");
    assert_eq!(file(&outcome, ".bazelrc")["action"], "wrote");
    let bazelrc = fs::read_to_string(project.join(".bazelrc")).unwrap();
    assert!(
        bazelrc.contains("try-import /srv/rattle/rattle/user.bazelrc"),
        "{bazelrc}"
    );

    // `--rattle` still decides, if it is given.
    let outcome = init_in(
        &project,
        &[
            ".",
            "--rattle",
            "/opt/other/rattle",
            "--replace",
            ".bazelrc",
            "--dry-run",
        ],
    );
    assert_eq!(file(&outcome, ".bazelrc")["action"], "would-replace");
    assert!(
        content(&outcome, ".bazelrc").contains("try-import /opt/other/rattle/user.bazelrc"),
        "{}",
        content(&outcome, ".bazelrc")
    );
}

#[test]
fn one_file_can_be_replaced_and_the_rest_kept() {
    let folder = sandbox("init-replace");
    let project = folder.join("project");
    init_in(&project, &["."]);
    let damaged = project.join("crates/second/BUILD.bazel");
    let generated = fs::read_to_string(&damaged).unwrap();

    // Someone points the module at their own Rattle by hand, and a build file gets damaged.
    let module = project.join("MODULE.bazel");
    let mine = fs::read_to_string(&module)
        .unwrap()
        .replace("../rattle/rattle", "/opt/rattle/rattle");
    fs::write(&module, &mine).unwrap();
    fs::write(&damaged, "rattle_libary(\n").unwrap();

    // A dry run says what would happen, and does none of it.
    let named = ["--replace", "crates/second/BUILD.bazel"];
    let outcome = init_in(&project, &[".", named[0], named[1], "--dry-run"]);
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "would-replace"
    );
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "kept");
    assert_eq!(fs::read_to_string(&damaged).unwrap(), "rattle_libary(\n");

    // The file is named as `init` prints it, from the module's folder, wherever the
    // command runs.
    let outcome = init_in(&folder, &["project", named[0], named[1]]);
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "replaced"
    );
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "kept");
    assert_eq!(fs::read_to_string(&damaged).unwrap(), generated);
    assert_eq!(fs::read_to_string(&module).unwrap(), mine);
    assert!(
        notes(&outcome).contains("`--replace MODULE.bazel` replaces it"),
        "{}",
        notes(&outcome)
    );

    // Or as a shell completes it, from where the command runs. More than one can be named.
    fs::write(&damaged, "rattle_libary(\n").unwrap();
    let outcome = init_in(
        &folder,
        &[
            "project",
            "--replace",
            "project/crates/second/BUILD.bazel",
            "--replace",
            "project/.bazelversion",
        ],
    );
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "replaced"
    );
    assert_eq!(file(&outcome, ".bazelversion")["action"], "unchanged");
    assert_eq!(fs::read_to_string(&damaged).unwrap(), generated);
    assert_eq!(fs::read_to_string(&module).unwrap(), mine);

    // A file that `init` doesn't write whole is a mistake, and then nothing is written.
    fs::write(&damaged, "rattle_libary(\n").unwrap();
    for (name, complaint) in [
        ("crates/second/Cargo.toml", "doesn't write that file"),
        ("nowhere/BUILD.bazel", "doesn't write that file"),
        (".gitignore", "only adds lines"),
    ] {
        let output = run_in(
            &project,
            &["init", ".", named[0], named[1], "--replace", name],
        );
        let complaints = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(complaints.contains(complaint), "{name}: {complaints}");
        assert_eq!(
            fs::read_to_string(&damaged).unwrap(),
            "rattle_libary(\n",
            "{name}"
        );
    }

    // `--force` still replaces everything, hand edits too.
    let outcome = init_in(&project, &[".", "--force"]);
    assert_eq!(file(&outcome, "MODULE.bazel")["action"], "replaced");
    assert_eq!(
        file(&outcome, "crates/second/BUILD.bazel")["action"],
        "replaced"
    );
    assert_ne!(fs::read_to_string(&module).unwrap(), mine);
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
    assert!(text.contains("\n    rattleify build\n"), "{text}");
    assert!(text.contains("`bazel build //...`"), "{text}");
}

/// A fresh folder with a copy of one fixture in it.
fn copy_of(fixture: &str, name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    copy(&Path::new(FIXTURES).join(fixture), &folder);
    folder
}

#[test]
fn a_port_gets_a_root_and_a_replay_for_its_logic() {
    let outcome = preview(&["port-c"]);
    let root = content(&outcome, "src/rattle_port.rs");
    assert!(root.contains("`rattleify init` wrote"), "{root}");
    // The C struct that both halves use comes along from `src/lib.rs`, with what it imports.
    assert!(
        root.ends_with(
            "pub mod port;\npub mod wide;\n\n// From `src/lib.rs`: the types that the logic shares with the bindings.\n#[allow(unused_imports)]\nuse std::ffi::c_int;\n\n/// A stretch of text as C lays it out: passed and returned by value.\n#[repr(C)]\n#[derive(Clone, Copy, Debug, Default, PartialEq)]\npub struct Span {\n    pub start: c_int,\n    pub len: c_int,\n}\n\n#[cfg(test)]\nmod rattle_replay;\n"
        ),
        "{root}"
    );
    let replay = content(&outcome, "src/rattle_replay.rs");
    assert!(
        replay.contains("check(port::tally_sum(Some(&[72u8, 105u8][..])), (2337i64 as u32), 1);")
    );
    assert!(replay.contains("check(port::average(f64::NAN, (1.0f64)), f64::NAN, 9);"));
    assert!(replay.contains("#[should_panic]\nfn ratio_fails_at_line_16() {"));
    assert!(replay.contains("check_err(port::parse_level(Some(&[49u8, 50u8][..])), 18);"));
    let build = file(&outcome, "BUILD.bazel");
    assert_eq!(
        build["rules"],
        serde_json::json!(["tally_rs", "tally_rs_test"])
    );
    assert!(
        build["content"]
            .as_str()
            .unwrap()
            .contains("root = \"src/rattle_port.rs\"")
    );
    assert!(notes(&outcome).contains("replays 18 of the 22 cases"));
    assert!(
        !Path::new(FIXTURES)
            .join("port-c/src/rattle_port.rs")
            .exists()
    );
}

#[test]
fn a_ports_logic_gets_the_modules_and_names_of_its_root() {
    let outcome = preview(&["port-js"]);
    let root = content(&outcome, "src/rattle_port.rs");
    // The bindings' own module stays out, and the name that the root re-exports comes along.
    assert!(
        root.contains("pub mod port;\npub mod js;\n\npub use port::title_case;\n"),
        "{root}"
    );
    assert!(!root.contains("glue"), "{root}");
    let replay = content(&outcome, "src/rattle_replay.rs");
    assert!(replay.contains("check(port::title_case(String::from(\"hello wide world\")), String::from(\"Hello Wide World\"), 1);"));
    assert!(
        replay.contains(
            "serde_json::from_str::<serde_json::Value>(\"{\\\"a\\\":1,\\\"b\\\":[1,2]}\").unwrap()"
        ),
        "{replay}"
    );
    assert!(
        replay.contains(
            "check(port::pick(vec![String::from(\"a\"), String::from(\"b\")], f64::NAN), None, 8);"
        ),
        "{replay}"
    );
}

#[test]
fn what_init_made_from_a_port_is_made_again() {
    let folder = copy_of("port-c", "port-again");
    let first = init_in(&folder, &["."]);
    assert_eq!(file(&first, "src/rattle_replay.rs")["action"], "wrote");

    // The recording changes, so the replay follows it without being asked.
    let cases = fs::read_to_string(folder.join("cases.jsonl")).unwrap();
    let fewer: Vec<&str> = cases
        .lines()
        .filter(|line| !line.contains("clamp"))
        .collect();
    fs::write(folder.join("cases.jsonl"), fewer.join("\n")).unwrap();
    let second = init_in(&folder, &["."]);
    assert_eq!(file(&second, "src/rattle_replay.rs")["action"], "replaced");
    assert_eq!(file(&second, "src/rattle_port.rs")["action"], "unchanged");
    assert!(!content(&second, "src/rattle_replay.rs").contains("clamp"));

    // A file of that name that a person wrote is kept, as any other is.
    fs::write(folder.join("src/rattle_port.rs"), "pub mod port;\n").unwrap();
    let third = init_in(&folder, &["."]);
    assert_eq!(file(&third, "src/rattle_port.rs")["action"], "kept");
    assert!(notes(&third).contains("--replace src/rattle_port.rs"));
}

#[test]
fn the_replay_of_a_port_passes_under_rustc() {
    let folder = copy_of("port-c", "port-replay");
    init_in(&folder, &["."]);
    // The logic's own crate, as Rattle would build it: from the root that `init` wrote.
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let tests = folder.join(format!("replay{}", std::env::consts::EXE_SUFFIX));
    let compiled = Command::new(rustc)
        .args(["--edition", "2021", "--test", "src/rattle_port.rs", "-o"])
        .arg(&tests)
        .current_dir(&folder)
        .output()
        .expect("rustc runs");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(&tests).output().expect("the tests run");
    let shown = String::from_utf8_lossy(&ran.stdout);
    // Seven tests replay the recording, and the logic has two of its own.
    assert!(
        shown.contains("test result: ok. 9 passed; 0 failed"),
        "{shown}"
    );
}

#[test]
fn a_port_of_c_can_be_joined_under_a_c_program() {
    let outcome = preview(&["port-c", "--join", "check.c"]);
    let build = file(&outcome, "BUILD.bazel");
    assert_eq!(
        build["rules"],
        serde_json::json!([
            "tally_rs",
            "tally_rs_test",
            "tally_rs_allocator",
            "tally_rs_abi",
            "tally_rs_exports",
            "check_image",
            "check"
        ])
    );
    let text = build["content"].as_str().unwrap();
    // Only a crate with a `main` gets an allocator from Rattle, so the port brings its own.
    assert!(
        text.contains("name = \"tally_rs_allocator\",\n    proved = False,\n    root = \"src/rattle_allocator.rs\",\n    deps = [\"@rattle//library/heap\", \"@rattle//library/std\"],"),
        "{text}"
    );
    assert!(
        content(&outcome, "src/rattle_allocator.rs")
            .ends_with("#[global_allocator]\nstatic HEAP: heap::Heap = heap::Heap;\n")
    );
    assert!(
        text.contains("load(\"@rules_cc//cc:cc_binary.bzl\", \"cc_binary\")"),
        "{text}"
    );
    assert!(
        text.contains("srcs = [\"check.c\"] + glob([\"**/*.h\"]),"),
        "{text}"
    );
    // The whole port has unsafe code, so it is built without proofs whatever was asked.
    assert!(
        text.contains("name = \"tally_rs_abi\",\n    cc_deps = [],\n    crate_edition = \"2021\",\n    proved = False,\n    deps = [\":tally_rs_allocator\", \"@rattle//library/std\"],"),
        "{text}"
    );
    assert!(content(&outcome, "MODULE.bazel").contains("bazel_dep(name = \"rules_cc\""));
    assert!(notes(&outcome).contains("No verdict covers a joined program"));

    // Bindings that need macros can't be joined, and a missing file isn't.
    let other = preview(&["port-js", "--join", "check.c"]);
    assert!(notes(&other).contains("`--join` is for a port of C"));
    assert!(!content(&other, "MODULE.bazel").contains("rules_cc"));
    let missing = preview(&["port-c", "--join", "nothing.c"]);
    assert!(notes(&missing).contains("has no such file"));
    assert_eq!(
        file(&missing, "BUILD.bazel")["rules"],
        serde_json::json!(["tally_rs", "tally_rs_test"])
    );
}

#[test]
fn a_ports_stand_in_goes_into_the_module() {
    let outcome = preview(&["port-js"]);
    let build = content(&outcome, "BUILD.bazel");
    assert!(
        build.contains(
            "deps = [\"//rattle_stand_ins/serde_json:serde_json\", \"@rattle//library/std\"],"
        ),
        "{build}"
    );
    let stand_in = file(&outcome, "rattle_stand_ins/serde_json/BUILD.bazel");
    assert_eq!(stand_in["rules"], serde_json::json!(["serde_json"]));
    // The port asks the real crate for `preserve_order`, so the stand-in gets it too.
    let text = stand_in["content"].as_str().unwrap();
    assert!(
        text.contains("    name = \"serde_json\",\n    crate_features = [\"preserve_order\"],\n    deps = [\"@rattle//library/std\"],\n)"),
        "{text}"
    );
    let root = content(&outcome, "rattle_stand_ins/serde_json/src/lib.rs");
    assert!(
        root.starts_with(
            "// Part of a stand-in for the crate `serde_json`. `rattleify init` wrote"
        )
    );
    assert!(content(&outcome, "rattle_stand_ins/serde_json/README.md").starts_with("<!-- Part of"));
    assert!(notes(&outcome).contains("`serde_json` is a stand-in"));
    // Nothing of serde's own is written, since the logic doesn't name it.
    assert!(
        outcome["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|file| !file["path"].as_str().unwrap().contains("stand_ins/serde/"))
    );

    // A build without proofs skips the stand-in's too, and it can be left out altogether.
    let unproved = preview(&["port-js", "--unproved"]);
    assert!(
        content(&unproved, "rattle_stand_ins/serde_json/BUILD.bazel")
            .contains("    proved = False,\n")
    );
    let without = preview(&["port-js", "--no-stand-ins"]);
    assert!(content(&without, "BUILD.bazel").contains("# TODO: `serde_json` has no label yet"),);
    assert!(
        without["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|file| !file["path"].as_str().unwrap().contains("rattle_stand_ins"))
    );
}

#[test]
fn a_stand_in_is_written_once_and_then_left() {
    let folder = copy_of("port-js", "port-stand-in");
    let first = init_in(&folder, &["."]);
    assert_eq!(
        file(&first, "rattle_stand_ins/serde_json/src/value.rs")["action"],
        "wrote"
    );
    let again = init_in(&folder, &["."]);
    assert!(
        again["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|file| file["action"] == "unchanged"),
        "{:#}",
        again["files"]
    );
    // A file of the stand-in that was changed is written again: it isn't the user's to edit.
    let value = folder.join("rattle_stand_ins/serde_json/src/value.rs");
    let text = fs::read_to_string(&value).unwrap();
    fs::write(&value, text.replace("Value", "Worth")).unwrap();
    let third = init_in(&folder, &["."]);
    assert_eq!(
        file(&third, "rattle_stand_ins/serde_json/src/value.rs")["action"],
        "replaced"
    );
}

/// Compiles a port's logic and its replay as Rattle would get them, with rustc, against the
/// stand-ins that `init` wrote.
#[test]
fn the_replay_of_a_port_passes_against_the_stand_in() {
    let folder = copy_of("port-js", "port-json-replay");
    init_in(&folder, &["."]);
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let library = folder.join("libserde_json.rlib");
    let built = Command::new(&rustc)
        .args([
            "--edition",
            "2024",
            "--crate-type",
            "rlib",
            "--crate-name",
            "serde_json",
        ])
        .args([
            "--cfg",
            "feature=\"preserve_order\"",
            "-A",
            "unexpected_cfgs",
        ])
        .arg("rattle_stand_ins/serde_json/src/lib.rs")
        .arg("-o")
        .arg(&library)
        .current_dir(&folder)
        .output()
        .expect("rustc runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let tests = folder.join(format!("replay{}", std::env::consts::EXE_SUFFIX));
    let compiled = Command::new(&rustc)
        .args([
            "--edition",
            "2021",
            "--test",
            "src/rattle_port.rs",
            "--extern",
        ])
        .arg(format!("serde_json={}", library.display()))
        .arg("-o")
        .arg(&tests)
        .current_dir(&folder)
        .output()
        .expect("rustc runs");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(&tests).output().expect("the tests run");
    let shown = String::from_utf8_lossy(&ran.stdout);
    assert!(shown.contains("test result: ok."), "{shown}");
    assert!(shown.contains("rattle_replay::summary_1 ... ok"), "{shown}");
}

#[test]
fn a_test_only_dependency_is_left_out_where_no_rule_runs_tests() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("test-only-dependency");
    let _ = fs::remove_dir_all(&folder);
    let set_up = |name: &str, source: &str| {
        let member = folder.join(name);
        fs::create_dir_all(member.join("src")).unwrap();
        fs::write(
            member.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dev-dependencies]\nitoa = \"1\"\n"
            ),
        )
        .unwrap();
        fs::write(member.join("src/lib.rs"), source).unwrap();
        init_in(&member, &["--dry-run"])
    };

    // Its tests would be in `tests/`, which gets no rule, so nothing here uses the crate.
    let untested = set_up("untested", "pub fn one() -> u32 {\n    1\n}\n");
    assert!(!notes(&untested).contains("itoa"), "{}", notes(&untested));
    let build = content(&untested, "BUILD.bazel");
    assert!(!build.contains("itoa"), "{build}");

    let tested = set_up(
        "tested",
        "pub fn one() -> u32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn one_is_one() {\n        assert_eq!(super::one(), 1);\n    }\n}\n",
    );
    assert!(
        notes(&tested).contains("1 dependency has no label yet: itoa"),
        "{}",
        notes(&tested)
    );
    let build = content(&tested, "BUILD.bazel");
    assert!(
        build.contains("# TODO: `itoa` has no label yet\n"),
        "{build}"
    );
}
