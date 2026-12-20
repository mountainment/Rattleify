//! Crates that `rattleify init` writes into a module in place of ones from crates.io.
//!
//! Rattle has no package manager, and it can't build the real `serde_json`, which leans on
//! serde's procedural macros and on `unsafe` code. A stand-in has the part of such a crate
//! that the logic of a port uses, in safe Rust on `std` alone, under the crate's own name.
//! So one source builds against the real crate with Cargo and against this one with Rattle.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::bazel;
use crate::model::Dependency;

pub struct StandIn {
    /// The crate's name, which is its rule's name too.
    pub name: &'static str,
    /// Each of its files, from its folder, with the file's text.
    pub files: &'static [(&'static str, &'static str)],
    /// The real crate's features that it follows. The others change nothing in it.
    pub features: &'static [&'static str],
    /// The stand-ins that it is built on.
    pub needs: &'static [&'static str],
    /// What it has, for whoever gets it.
    pub about: &'static str,
}

/// The folder in a module that holds them, one folder each.
pub const FOLDER: &str = "rattle_stand_ins";

pub const ALL: &[StandIn] = &[
    StandIn {
        name: "serde_json",
        files: &[
            ("README.md", include_str!("../shims/serde_json/README.md")),
            ("src/lib.rs", include_str!("../shims/serde_json/src/lib.rs")),
            ("src/de.rs", include_str!("../shims/serde_json/src/de.rs")),
            (
                "src/error.rs",
                include_str!("../shims/serde_json/src/error.rs"),
            ),
            ("src/map.rs", include_str!("../shims/serde_json/src/map.rs")),
            (
                "src/number.rs",
                include_str!("../shims/serde_json/src/number.rs"),
            ),
            ("src/ser.rs", include_str!("../shims/serde_json/src/ser.rs")),
            (
                "src/value.rs",
                include_str!("../shims/serde_json/src/value.rs"),
            ),
        ],
        features: &["preserve_order"],
        needs: &[],
        about: "It has `Value`, `Map`, `Number`, `json!`, `from_str`, `from_value`, `to_value`, `to_string` and `to_string_pretty`, and no serde",
    },
    StandIn {
        name: "serde",
        files: &[
            ("README.md", include_str!("../shims/serde/README.md")),
            ("src/lib.rs", include_str!("../shims/serde/src/lib.rs")),
        ],
        features: &[],
        needs: &["serde_json"],
        about: "It has the names `Serialize` and `de::DeserializeOwned` as bounds for the JSON stand-in's functions, and no derives",
    },
];

pub fn find(name: &str) -> Option<&'static StandIn> {
    ALL.iter().find(|one| one.name == name)
}

/// Whether a dependency from crates.io has a stand-in. One that the manifest renames has
/// none, since the code then calls it by a name that the stand-in doesn't have.
pub fn stands_in(dependency: &Dependency) -> bool {
    dependency.rename.is_none()
        && dependency.dir.is_none()
        && find(&dependency.name.replace('-', "_")).is_some()
}

/// The label of a stand-in's rule, from the module's root.
pub fn label(name: &str) -> String {
    format!("//{FOLDER}/{name}:{name}")
}

/// A stand-in that a crate's rules name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub name: &'static str,
    /// The features that the crate asks of the real one, of those that the stand-in follows.
    pub features: Vec<String>,
    pub proved: bool,
}

/// What to write for the stand-ins that a module's crates use: each with the ones that it is
/// built on, the features that any crate asks for, and proofs unless some crate skips them.
pub fn wanted(uses: &[&Use]) -> Vec<Use> {
    let mut all: BTreeMap<&'static str, (BTreeSet<String>, bool)> = BTreeMap::new();
    let mut add = |name: &'static str, features: &[String], proved: bool| {
        let entry = all.entry(name).or_insert((BTreeSet::new(), true));
        entry.0.extend(features.iter().cloned());
        entry.1 &= proved;
    };
    for used in uses {
        add(used.name, &used.features, used.proved);
        for needed in find(used.name).map_or(&[][..], |found| found.needs) {
            if let Some(found) = find(needed) {
                add(found.name, &[], used.proved);
            }
        }
    }
    // A proved crate can't depend on one that isn't, and one without proofs skips those of
    // the crates below it. So one choice goes for all of them.
    let proved = all.values().all(|(_, proved)| *proved);
    all.into_iter()
        .map(|(name, (features, _))| Use {
            name,
            features: features.into_iter().collect(),
            proved,
        })
        .collect()
}

/// The `BUILD.bazel` of a stand-in.
pub fn build_file(used: &Use) -> String {
    let found = find(used.name).expect("a stand-in that a plan named");
    let mut text = format!(
        "# A stand-in for the crate `{}`, which Rattle can't get. `rattleify init` wrote this file\n# and the crate beside it, and writes them again: see README.md.\n\nload({}, \"rattle_library\")\n\nrattle_library(\n    name = {},\n",
        found.name,
        bazel::quote(bazel::RULES_FILE),
        bazel::quote(found.name),
    );
    if !used.features.is_empty() {
        let features: Vec<String> = used
            .features
            .iter()
            .map(|feature| bazel::quote(feature))
            .collect();
        let _ = writeln!(text, "    crate_features = [{}],", features.join(", "));
    }
    if !used.proved {
        text.push_str("    proved = False,\n");
    }
    let mut deps: Vec<String> = found.needs.iter().map(|needed| label(needed)).collect();
    deps.push(bazel::STD.to_string());
    let deps: Vec<String> = deps.iter().map(|dep| bazel::quote(dep)).collect();
    let _ = writeln!(text, "    deps = [{}],\n)", deps.join(", "));
    text
}

/// The features that a stand-in's `BUILD.bazel` already names, added to the ones wanted now.
/// Another crate of the module may have asked for them in an earlier run, and Cargo too gives
/// one build of a crate every feature that any crate asks of it.
pub fn with_features_of(existing: &str, mut used: Use) -> Use {
    let Some(found) = find(used.name) else {
        return used;
    };
    let named = existing
        .lines()
        .find_map(|line| line.trim().strip_prefix("crate_features = ["))
        .unwrap_or_default();
    for feature in named.split('"').skip(1).step_by(2) {
        if found.features.contains(&feature) && !used.features.iter().any(|one| one == feature) {
            used.features.push(feature.to_string());
        }
    }
    used.features.sort();
    used
}

/// A file of a stand-in as `init` writes it: with a first line that says where it is from, so
/// that a later run knows the file as its own.
pub fn file_text(found: &StandIn, path: &str, text: &str) -> String {
    let line = format!(
        "Part of a stand-in for the crate `{}`. `rattleify init` wrote this file, and writes it again: don't edit it here.",
        found.name
    );
    if path.ends_with(".md") {
        format!("<!-- {line} -->\n\n{text}")
    } else {
        format!("// {line}\n\n{text}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_a_stand_in_is_listed() {
        for found in ALL {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("shims")
                .join(found.name);
            let mut on_disk = Vec::new();
            let mut folders = vec![folder.clone()];
            while let Some(next) = folders.pop() {
                for entry in std::fs::read_dir(&next).expect("the stand-in's folder") {
                    let path = entry.expect("an entry").path();
                    if path.is_dir() {
                        folders.push(path);
                    } else {
                        let below = path.strip_prefix(&folder).expect("below the folder");
                        on_disk.push(below.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
            on_disk.sort();
            let mut listed: Vec<&str> = found.files.iter().map(|(path, _)| *path).collect();
            listed.sort();
            assert_eq!(listed, on_disk, "{}", found.name);
            for needed in found.needs {
                assert!(find(needed).is_some(), "{needed}");
            }
        }
    }

    #[test]
    fn what_is_wanted_is_one_choice_for_all() {
        let json = Use {
            name: "serde_json",
            features: vec!["preserve_order".to_string()],
            proved: true,
        };
        let serde = Use {
            name: "serde",
            features: Vec::new(),
            proved: false,
        };
        let wanted = wanted(&[&json, &serde]);
        assert_eq!(
            wanted,
            [
                Use {
                    name: "serde",
                    features: Vec::new(),
                    proved: false
                },
                Use {
                    name: "serde_json",
                    features: vec!["preserve_order".to_string()],
                    proved: false
                },
            ]
        );
        let text = build_file(&wanted[0]);
        assert!(text.contains("    proved = False,\n    deps = [\"//rattle_stand_ins/serde_json:serde_json\", \"@rattle//library/std\"],\n)"), "{text}");
        assert!(
            build_file(&json).contains("    crate_features = [\"preserve_order\"],\n    deps =")
        );

        // A feature that an earlier run asked for stays, and a made-up one doesn't.
        let plain = Use {
            name: "serde_json",
            features: Vec::new(),
            proved: true,
        };
        let kept = with_features_of(&build_file(&json), plain.clone());
        assert_eq!(kept.features, ["preserve_order"]);
        let odd = "    crate_features = [\"other\"],\n";
        assert!(with_features_of(odd, plain).features.is_empty());
    }
}
