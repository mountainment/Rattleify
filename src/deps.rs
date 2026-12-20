//! Finds the crates that a crate depends on, as Cargo resolves them.
//!
//! `scan --deps` asks `cargo metadata` for the resolved graph, for Rattle's only target,
//! and walks it from the scanned crates. It follows what a build needs: not the
//! dependencies of tests, and not those of build scripts, which Rattle never runs. It
//! stops at a procedural macro, since Rattle can't build one and so needs nothing below it.

use crate::manifest;
use serde::Deserialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Rattle's only target, as rustc names it.
pub const TARGET: &str = "x86_64-unknown-linux-gnu";

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Option<Resolve>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    source: Option<String>,
    manifest_path: PathBuf,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Link>,
}

#[derive(Deserialize)]
struct Link {
    pkg: String,
    dep_kinds: Vec<LinkKind>,
}

#[derive(Deserialize)]
struct LinkKind {
    /// `null` for a normal dependency, else `dev` or `build`.
    kind: Option<String>,
}

/// One crate that the scanned crates need.
#[derive(Debug, PartialEq, Eq)]
pub struct Resolved {
    pub name: String,
    pub version: String,
    /// `registry`, `git` or `path`.
    pub source: &'static str,
    /// The folder of its `Cargo.toml`.
    pub dir: PathBuf,
    /// The crates from a scanned one down to the one that asks for it.
    pub needed_by: Vec<String>,
    pub proc_macro: bool,
}

/// The crates that the packages in `roots` need, nearest first. `path` is what was scanned.
pub fn resolve(path: &Path, roots: &[PathBuf]) -> Result<Vec<Resolved>, String> {
    let dir = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    // Without a lock file, Cargo would write one into the folder. A scan writes nothing.
    let locked = [Some(dir.to_path_buf()), manifest::workspace_root(dir)]
        .into_iter()
        .flatten()
        .any(|folder| folder.join("Cargo.lock").is_file());
    if !locked {
        return Err(format!(
            "`--deps` reads the versions from `Cargo.lock`, and {} has none. `cargo generate-lockfile` writes one.",
            dir.display()
        ));
    }

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let output = Command::new(&cargo)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", TARGET, "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .map_err(|error| {
            format!("`--deps` needs Cargo to resolve the dependencies, and `cargo` didn't start: {error}")
        })?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "`cargo metadata` failed, so the dependencies aren't known:\n{}",
            said.trim()
        ));
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("`cargo metadata` printed something unexpected: {error}"))?;
    Ok(walk(&metadata, roots))
}

/// A path that two spellings of one folder share.
fn same(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn walk(metadata: &Metadata, roots: &[PathBuf]) -> Vec<Resolved> {
    let packages: HashMap<&str, &Package> = metadata
        .packages
        .iter()
        .map(|package| (package.id.as_str(), package))
        .collect();
    let nodes: HashMap<&str, &Node> = metadata
        .resolve
        .iter()
        .flat_map(|resolve| &resolve.nodes)
        .map(|node| (node.id.as_str(), node))
        .collect();
    let folder = |package: &Package| {
        package
            .manifest_path
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf()
    };

    let roots: HashSet<PathBuf> = roots.iter().map(|root| same(root)).collect();
    let mut queue: VecDeque<(&str, Vec<String>)> = metadata
        .packages
        .iter()
        .filter(|package| roots.contains(&same(&folder(package))))
        .map(|package| (package.id.as_str(), vec![package.name.clone()]))
        .collect();
    let mut seen: HashSet<&str> = queue.iter().map(|(id, _)| *id).collect();
    let mut found = Vec::new();
    while let Some((id, chain)) = queue.pop_front() {
        let Some(node) = nodes.get(id) else { continue };
        for link in &node.deps {
            let normal = link.dep_kinds.iter().any(|kind| kind.kind.is_none());
            let Some(package) = packages.get(link.pkg.as_str()) else {
                continue;
            };
            if !normal || !seen.insert(package.id.as_str()) {
                continue;
            }
            let proc_macro = package
                .targets
                .iter()
                .any(|target| target.kind.iter().any(|kind| kind == "proc-macro"));
            found.push(Resolved {
                name: package.name.clone(),
                version: package.version.clone(),
                source: match package.source.as_deref() {
                    None => "path",
                    Some(source) if source.starts_with("git+") => "git",
                    Some(_) => "registry",
                },
                dir: folder(package),
                needed_by: chain.clone(),
                proc_macro,
            });
            if !proc_macro {
                let mut below = chain.clone();
                below.push(package.name.clone());
                queue.push_back((package.id.as_str(), below));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A graph as `cargo metadata` prints it. Each line is `name: kind dependency, ..`,
    /// where a `*` before a name marks a procedural macro.
    fn graph(lines: &[&str]) -> Metadata {
        let mut packages = Vec::new();
        let mut nodes = Vec::new();
        for line in lines {
            let (name, deps) = line.split_once(':').unwrap();
            let (name, kind) = match name.strip_prefix('*') {
                Some(name) => (name, "proc-macro"),
                None => (name, "lib"),
            };
            let source = if name == "app" {
                "null"
            } else {
                "\"registry+https://example.org\""
            };
            packages.push(format!(
                r#"{{"id":"{name}","name":"{name}","version":"1.0.0","source":{source},
                    "manifest_path":"/x/{name}/Cargo.toml","targets":[{{"kind":["{kind}"]}}]}}"#
            ));
            let deps: Vec<String> = deps
                .split(',')
                .map(str::trim)
                .filter(|dep| !dep.is_empty())
                .map(|dep| {
                    let (kind, pkg) = dep.split_once(' ').unwrap();
                    let kind = if kind == "normal" {
                        "null".to_string()
                    } else {
                        format!("\"{kind}\"")
                    };
                    format!(r#"{{"pkg":"{pkg}","dep_kinds":[{{"kind":{kind}}}]}}"#)
                })
                .collect();
            nodes.push(format!(r#"{{"id":"{name}","deps":[{}]}}"#, deps.join(",")));
        }
        let text = format!(
            r#"{{"packages":[{}],"resolve":{{"nodes":[{}]}}}}"#,
            packages.join(","),
            nodes.join(",")
        );
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn the_walk_follows_what_a_build_needs() {
        let metadata = graph(&[
            "app: normal mid, dev tester, build maker, normal derive",
            "mid: normal leaf",
            "leaf:",
            "tester: normal only_for_tests",
            "only_for_tests:",
            "maker:",
            "*derive: normal under_the_macro",
            "under_the_macro:",
        ]);
        let found = walk(&metadata, &[PathBuf::from("/x/app")]);
        let names: Vec<&str> = found.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["mid", "derive", "leaf"]);
        assert_eq!(found[0].needed_by, ["app"]);
        assert_eq!(found[2].needed_by, ["app", "mid"]);
        assert!(found[1].proc_macro && !found[0].proc_macro);
        assert_eq!(found[0].source, "registry");
        assert_eq!(found[0].dir, PathBuf::from("/x/mid"));
    }

    #[test]
    fn a_crate_is_listed_once_and_a_scanned_one_never() {
        let metadata = graph(&[
            "app: normal left, normal right, normal other",
            "other: normal left",
            "left: normal shared",
            "right: normal shared",
            "shared: normal app",
        ]);
        let roots = [PathBuf::from("/x/app"), PathBuf::from("/x/other")];
        let found = walk(&metadata, &roots);
        let names: Vec<&str> = found.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["left", "right", "shared"]);
    }
}
