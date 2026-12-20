//! Reads a build script, to say what a crate loses when the script never runs.
//!
//! Rattle has no build scripts. What that costs depends on the script: one that only sets
//! `cfg` flags leaves the code whole with every flag off, while one that compiles C or
//! writes code leaves the crate incomplete. This reads the script's text and the
//! manifest's `[build-dependencies]`. It runs nothing, so it sees only what is spelled
//! out: a line that the script prints through a helper of its own isn't seen.

use crate::manifest::{Package, count};
use crate::model::Finding;
use proc_macro2::{TokenStream, TokenTree};
use std::collections::BTreeSet;
use std::fs;

/// Build dependencies that only find out what the compiler can do.
const PROBES: &[&str] = &["rustc_version", "semver", "version_check"];

/// Build dependencies that find that out and set `cfg` flags for it themselves.
const FLAG_SETTERS: &[&str] = &["autocfg", "cfg_aliases", "rustversion"];

/// Build dependencies that compile, find or link foreign code.
const NATIVE: &[&str] = &[
    "autotools",
    "bindgen",
    "cc",
    "cmake",
    "cxx-build",
    "embed-resource",
    "meson",
    "napi-build",
    "nasm-rs",
    "pkg-config",
    "pyo3-build-config",
    "system-deps",
    "tauri-build",
    "vcpkg",
    "winres",
    "winresource",
];

/// Build dependencies that write code or facts about the build for the crate to include.
const WRITERS: &[&str] = &[
    "built",
    "capnpc",
    "cbindgen",
    "flatc-rust",
    "lalrpop",
    "phf_codegen",
    "prost-build",
    "protobuf-codegen",
    "protoc-rust",
    "shadow-rs",
    "slint-build",
    "tonic-build",
    "tonic-prost-build",
    "uniffi",
    "vergen",
    "vergen-git2",
    "vergen-gitcl",
    "vergen-gix",
];

/// The lines that tell Cargo to link something.
const LINK_KEYS: &[&str] = &[
    "rustc-cdylib-link-arg",
    "rustc-flags",
    "rustc-link-arg",
    "rustc-link-arg-benches",
    "rustc-link-arg-bin",
    "rustc-link-arg-bins",
    "rustc-link-arg-cdylib",
    "rustc-link-arg-examples",
    "rustc-link-arg-tests",
    "rustc-link-lib",
    "rustc-link-search",
];

/// What a build script does, as far as its text and its dependencies show.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Script {
    /// The `cfg` flags that it can set.
    pub flags: BTreeSet<String>,
    /// It also sets flags whose names aren't spelled out in it.
    pub unnamed_flags: bool,
    /// The variables that it sets for `env!`.
    pub variables: BTreeSet<String>,
    /// Why it counts as building or linking foreign code.
    pub native: Vec<String>,
    /// Why it counts as writing code for the crate.
    pub writes: Vec<String>,
    /// What rattleify can't judge.
    pub unknown: Vec<String>,
}

impl Script {
    /// Reads a script. `reads_out_dir` says that the crate's own code reads `OUT_DIR`,
    /// which is where a script leaves the files that it writes.
    pub fn read(
        text: &str,
        build_dependencies: &[String],
        links: bool,
        reads_out_dir: bool,
    ) -> Script {
        let mut script = Script::default();
        if links {
            script.native.push("the manifest has `links`".to_string());
        }
        if reads_out_dir {
            script.writes.push("the crate reads `OUT_DIR`".to_string());
        }
        for name in build_dependencies {
            let name = name.as_str();
            let used = format!("it uses `{name}`");
            if NATIVE.contains(&name) || name.ends_with("-sys") {
                script.native.push(used);
            } else if WRITERS.contains(&name) {
                script.writes.push(used);
            } else if FLAG_SETTERS.contains(&name) {
                script.unnamed_flags = true;
            } else if !PROBES.contains(&name) {
                script.unknown.push(used);
            }
        }
        match text.parse::<TokenStream>() {
            Ok(tokens) => {
                let mut strings = Vec::new();
                collect_strings(tokens, &mut strings);
                for string in &strings {
                    script.lines(string);
                }
            }
            Err(_) => script.unknown.push("it doesn't read as Rust".to_string()),
        }
        script
    }

    /// Finds the lines for Cargo, such as `cargo:rustc-cfg=flag`, in one string.
    fn lines(&mut self, string: &str) {
        let mut rest = string;
        while let Some(at) = rest.find("cargo:") {
            rest = &rest[at + "cargo:".len()..];
            let line = rest.strip_prefix(':').unwrap_or(rest);
            let key_end = line
                .find(|c: char| !(c.is_ascii_lowercase() || c == '-' || c == '_'))
                .unwrap_or(line.len());
            let (key, after) = line.split_at(key_end);
            if key.is_empty() {
                if after.starts_with('{') {
                    self.unknown
                        .push("it prints a line whose kind is made when it runs".to_string());
                }
                continue;
            }
            let value = after.strip_prefix('=').unwrap_or("");
            let name_end = value
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(value.len());
            let name = &value[..name_end];
            match key {
                "rustc-cfg" if name.is_empty() => self.unnamed_flags = true,
                "rustc-cfg" => {
                    self.flags.insert(name.to_string());
                }
                "rustc-env" if name.is_empty() => self
                    .unknown
                    .push("it sets a variable whose name is made when it runs".to_string()),
                "rustc-env" => {
                    self.variables.insert(name.to_string());
                }
                key if LINK_KEYS.contains(&key) => {
                    let seen = format!("it prints `cargo:{key}`");
                    if !self.native.contains(&seen) {
                        self.native.push(seen);
                    }
                }
                _ => {}
            }
        }
    }

    /// What to report for the script at `shown`.
    pub fn findings(&self, shown: &str) -> Vec<Finding> {
        let blocker = |reasons: &[String], what: &str| {
            let mut finding =
                Finding::new("R002", format!("`{shown}` {what}: {}", reasons.join(", ")));
            finding.file = Some(shown.to_string());
            vec![finding]
        };
        if !self.native.is_empty() {
            return blocker(&self.native, "builds or links foreign code");
        }
        if !self.writes.is_empty() {
            return blocker(&self.writes, "writes code for the crate");
        }
        if !self.unknown.is_empty() {
            return blocker(&self.unknown, "can't be judged");
        }

        let mut findings = Vec::new();
        if !self.variables.is_empty() {
            let names: Vec<&str> = self.variables.iter().map(String::as_str).collect();
            let message = format!("`{shown}` sets {}", listed(&names, "variable", "variables"));
            findings.push(Finding::new("R014", message));
        }
        if !self.flags.is_empty() || self.unnamed_flags {
            let names: Vec<&str> = self.flags.iter().map(String::as_str).collect();
            let mut message = match names.len() {
                0 => format!("`{shown}` sets flags whose names aren't spelled out in it"),
                _ => format!("`{shown}` sets {}", listed(&names, "flag", "flags")),
            };
            if self.unnamed_flags && !names.is_empty() {
                message.push_str(", and others whose names aren't spelled out in it");
            }
            findings.push(Finding::new("R013", message));
        }
        if findings.is_empty() {
            let nothing = ["it prints nothing for Cargo that rattleify knows".to_string()];
            return blocker(&nothing, "can't be judged");
        }
        for finding in &mut findings {
            finding.file = Some(shown.to_string());
        }
        findings
    }
}

/// `3 flags: a, b, c`, with at most eight names.
fn listed(names: &[&str], one: &str, many: &str) -> String {
    const SHOWN: usize = 8;
    let shown = if names.len() > SHOWN {
        format!("{}, ..", names[..SHOWN].join(", "))
    } else {
        names.join(", ")
    };
    format!("{}: {shown}", count(names.len(), one, many))
}

/// The values of the string literals in some tokens, however deep.
fn collect_strings(tokens: TokenStream, strings: &mut Vec<String>) {
    for tree in tokens {
        match tree {
            TokenTree::Group(group) => collect_strings(group.stream(), strings),
            TokenTree::Literal(literal) => {
                if let syn::Lit::Str(string) = syn::Lit::new(literal) {
                    strings.push(string.value());
                }
            }
            _ => {}
        }
    }
}

/// What to report for a package's build script, if it has one.
pub fn findings(package: &Package, reads_out_dir: bool) -> Vec<Finding> {
    let Some(shown) = &package.build_script else {
        return Vec::new();
    };
    match fs::read_to_string(package.dir.join(shown)) {
        Ok(text) => Script::read(
            &text,
            &package.build_dependencies,
            package.links,
            reads_out_dir,
        )
        .findings(shown),
        Err(error) => {
            let mut finding = Finding::new("R002", format!("`{shown}` can't be read: {error}"));
            finding.file = Some(shown.clone());
            vec![finding]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str, build_dependencies: &[&str]) -> Vec<(&'static str, String)> {
        let build_dependencies: Vec<String> = build_dependencies
            .iter()
            .map(|name| name.to_string())
            .collect();
        Script::read(text, &build_dependencies, false, false)
            .findings("build.rs")
            .into_iter()
            .map(|finding| (finding.rule, finding.message))
            .collect()
    }

    #[test]
    fn a_script_that_only_sets_flags_is_for_review() {
        let found = rules(
            r#"fn main() {
                println!("cargo:rerun-if-changed=build.rs");
                println!("cargo:rustc-check-cfg=cfg(no_core_error)");
                if minor() < 81 { println!("cargo:rustc-cfg=no_core_error"); }
                println!("cargo::rustc-cfg=has_atomics");
            }"#,
            &[],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "R013");
        assert_eq!(
            found[0].1,
            "`build.rs` sets 2 flags: has_atomics, no_core_error"
        );
    }

    #[test]
    fn flags_without_a_name_are_said_to_be_there() {
        let found = rules(
            r#"fn main() { println!("cargo:rustc-cfg={}", name()); }"#,
            &[],
        );
        assert_eq!(found[0].0, "R013");
        assert!(found[0].1.contains("aren't spelled out"), "{found:?}");

        let found = rules(
            "fn main() { autocfg::new().emit_has_type(\"i128\"); }",
            &["autocfg"],
        );
        assert_eq!(found[0].0, "R013", "{found:?}");
    }

    #[test]
    fn variables_for_env_are_setup() {
        let found = rules(
            r#"fn main() { println!("cargo:rustc-env=BUILD_ID={}", id()); println!("cargo:rustc-cfg=fast"); }"#,
            &[],
        );
        let ids: Vec<&str> = found.iter().map(|(rule, _)| *rule).collect();
        assert_eq!(ids, ["R014", "R013"]);
        assert_eq!(found[0].1, "`build.rs` sets 1 variable: BUILD_ID");
    }

    #[test]
    fn foreign_code_and_written_code_still_block() {
        let linked = rules(r#"fn main() { println!("cargo:rustc-link-lib=z"); }"#, &[]);
        assert_eq!(linked[0].0, "R002");
        assert!(
            linked[0].1.contains("builds or links foreign code"),
            "{linked:?}"
        );

        let compiled = rules(
            "fn main() { cc::Build::new().file(\"a.c\").compile(\"a\"); }",
            &["cc"],
        );
        assert!(compiled[0].1.contains("it uses `cc`"), "{compiled:?}");

        let written = rules(
            "fn main() { prost_build::compile_protos(&[], &[]).unwrap(); }",
            &["prost-build"],
        );
        assert_eq!(written[0].0, "R002");
        assert!(
            written[0].1.contains("writes code for the crate"),
            "{written:?}"
        );

        let out_dir = Script::read("fn main() {}", &[], false, true).findings("build.rs");
        assert_eq!(out_dir[0].rule, "R002");
        assert!(out_dir[0].message.contains("`OUT_DIR`"));
    }

    #[test]
    fn what_cant_be_read_still_blocks() {
        for (text, build_dependencies) in [
            ("fn main() {}", &[][..]),
            ("fn main() { helper::run(); }", &["helper"][..]),
            (
                r#"fn main() { println!("cargo:{}={}", key(), value()); }"#,
                &[][..],
            ),
            ("fn main() { \"unclosed }", &[][..]),
        ] {
            let found = rules(text, build_dependencies);
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            assert_eq!(found[0].0, "R002", "{text}");
            assert!(found[0].1.contains("can't be judged"), "{text}: {found:?}");
        }
    }
}
