//! Reads `Cargo.toml`: the package, its targets and its dependencies.

use crate::cfg;
use crate::model::{Dependency, DependencyClass, DependencyKind, Finding, Target};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// Crates that are procedural macros, or that always depend on one.
const MACRO_ALWAYS: &[&str] = &[
    "actix-macros",
    "ambassador",
    "argh",
    "askama",
    "async-recursion",
    "async-stream",
    "async-trait",
    "auto_impl",
    "bevy",
    "bon",
    "bytemuck_derive",
    "clap_derive",
    "concat-idents",
    "const_format",
    "darling",
    "delegate",
    "derivative",
    "derive-getters",
    "derive-new",
    "derive-where",
    "derive_arbitrary",
    "derive_builder",
    "derive_more",
    "diesel",
    "displaydoc",
    "document-features",
    "duplicate",
    "educe",
    "enum-as-inner",
    "enum-iterator",
    "enum-map",
    "enum_dispatch",
    "enumflags2",
    "futures-macro",
    "getset",
    "impl-trait-for-tuples",
    "indoc",
    "leptos",
    "linkme",
    "maud",
    "modular-bitfield",
    "napi-derive",
    "num-derive",
    "num_enum",
    "nutype",
    "ouroboros",
    "parse-display",
    "paste",
    "pest_derive",
    "phf_macros",
    "pin-project",
    "proc-macro-error",
    "prost-derive",
    "quickcheck_macros",
    "rocket",
    "rstest",
    "rustversion",
    "schemars_derive",
    "seq-macro",
    "serde_derive",
    "serde_repr",
    "serde_with_macros",
    "serial_test",
    "snafu",
    "structopt",
    "strum_macros",
    "tarpc",
    "tauri",
    "test-case",
    "test-log",
    "thiserror",
    "thiserror-impl",
    "tokio-macros",
    "tracing-attributes",
    "trait-variant",
    "typed-builder",
    "utoipa",
    "wasm-bindgen",
    "yew",
    "zerocopy-derive",
];

/// Crates whose default features bring a procedural macro, and that feature's name.
const MACRO_BY_DEFAULT: &[(&str, &str)] = &[
    ("actix-rt", "macros"),
    ("actix-web", "macros"),
    ("futures", "async-await"),
    ("futures-util", "async-await-macro"),
    ("logos", "export_derive"),
    ("miette", "derive"),
    ("prost", "derive"),
    ("pyo3", "macros"),
    ("schemars", "derive"),
    ("sea-orm", "macros"),
    ("serde_with", "macros"),
    ("sqlx", "macros"),
    ("tracing", "attributes"),
];

/// Crates that bring a procedural macro only with one of these features.
const MACRO_WITH_FEATURE: &[(&str, &[&str])] = &[
    ("arbitrary", &["derive"]),
    ("async-std", &["attributes"]),
    ("axum", &["macros"]),
    ("bytemuck", &["derive"]),
    ("clap", &["derive"]),
    ("phf", &["macros"]),
    ("serde", &["derive"]),
    ("strum", &["derive"]),
    ("time", &["macros"]),
    ("tokio", &["macros", "full"]),
    ("validator", &["derive"]),
    ("yoke", &["derive"]),
    ("zerocopy", &["derive"]),
    ("zeroize", &["derive", "zeroize_derive"]),
];

/// Crates that call C or the system through `extern` declarations or inline assembly.
const FOREIGN: &[&str] = &[
    "bzip2",
    "core-foundation",
    "curl",
    "cxx",
    "errno",
    "getrandom",
    "io-uring",
    "jemallocator",
    "jni",
    "libc",
    "libloading",
    "memmap",
    "memmap2",
    "mimalloc",
    "mio",
    "mlua",
    "napi",
    "nix",
    "openssl",
    "parking_lot_core",
    "ring",
    "rusqlite",
    "rustix",
    "signal-hook",
    "signal-hook-registry",
    "socket2",
    "tikv-jemallocator",
    "winapi",
    "windows",
    "windows-sys",
    "zstd",
];

/// Names that Rattle's own library uses for its crates.
const RESERVED_NAMES: &[&str] = &["core", "alloc", "std", "os", "access", "heap", "global"];

pub struct Package {
    pub dir: PathBuf,
    /// The crate's name, with underscores.
    pub name: String,
    pub edition: String,
    pub findings: Vec<Finding>,
    pub dependencies: Vec<Dependency>,
    /// Each target with the full path of its root file.
    pub targets: Vec<(Target, PathBuf)>,
    pub locked_packages: Option<usize>,
    /// The `[features]` table.
    pub features: BTreeMap<String, Vec<String>>,
    /// It is a procedural macro crate.
    pub is_macro: bool,
    /// The build script's path below the package, if it has one.
    pub build_script: Option<String>,
    /// The packages under `[build-dependencies]`.
    pub build_dependencies: Vec<String>,
    /// The manifest has a `links` key, which says that the script links a library.
    pub links: bool,
    /// What Cargo would give `env!` for this package, by variable.
    pub fields: BTreeMap<&'static str, String>,
}

/// What a choice of features turns on.
pub struct Enabled {
    /// The features, as `cfg(feature = "..")` sees them.
    pub features: Vec<String>,
    /// The optional dependencies, by their names in `Cargo.toml`.
    pub dependencies: BTreeSet<String>,
    /// Requested features that the package doesn't have.
    pub unknown: Vec<String>,
}

impl Package {
    /// Follows Cargo's rules: a feature turns on those that it lists, `dep:name` and
    /// `name/feature` turn on an optional dependency, and an optional dependency is a
    /// feature of its own name unless some feature says `dep:name`.
    pub fn enabled(&self, requested: &[String], defaults: bool) -> Enabled {
        let explicit: BTreeSet<&str> = self
            .features
            .values()
            .flatten()
            .filter_map(|item| item.strip_prefix("dep:"))
            .collect();
        let optional: BTreeSet<&str> = self
            .dependencies
            .iter()
            .filter(|dependency| dependency.optional)
            .map(|dependency| dependency.key.as_str())
            .collect();

        let mut queue: Vec<String> = requested.to_vec();
        if defaults && self.features.contains_key("default") {
            queue.push("default".to_string());
        }
        let mut features = BTreeSet::new();
        let mut dependencies = BTreeSet::new();
        let mut unknown = Vec::new();
        while let Some(feature) = queue.pop() {
            if features.contains(&feature) {
                continue;
            }
            if let Some(items) = self.features.get(&feature) {
                for item in items {
                    if let Some(name) = item.strip_prefix("dep:") {
                        dependencies.insert(name.to_string());
                    } else if let Some((name, _)) = item.split_once('/') {
                        // `name?/feature` leaves the dependency as it is.
                        if optional.contains(name) {
                            dependencies.insert(name.to_string());
                            if !explicit.contains(name) {
                                queue.push(name.to_string());
                            }
                        }
                    } else {
                        queue.push(item.clone());
                    }
                }
                features.insert(feature);
            } else if optional.contains(feature.as_str()) && !explicit.contains(feature.as_str()) {
                dependencies.insert(feature.clone());
                features.insert(feature);
            } else if requested.contains(&feature) {
                unknown.push(feature);
            }
        }
        Enabled {
            features: features.into_iter().collect(),
            dependencies,
            unknown,
        }
    }
}

/// The name of the library crate in a folder, if its manifest can be read.
pub fn library_name(dir: &Path) -> Option<String> {
    let table = read_table(&dir.join("Cargo.toml")).ok()?;
    let own = table
        .get("lib")
        .and_then(|lib| lib.get("name"))
        .and_then(Value::as_str);
    let name = own.or_else(|| table.get("package")?.get("name")?.as_str())?;
    Some(name.replace('-', "_"))
}

/// The values of the variables that Cargo sets from `[package]`.
fn fields(
    package: &Table,
    inherited: Option<&Table>,
    cargo_name: &str,
    dir: &Path,
) -> BTreeMap<&'static str, String> {
    let value = |key: &str| match package.get(key) {
        // `key.workspace = true`
        Some(Value::Table(_)) => inherited.and_then(|table| table.get(key)),
        other => other,
    };
    let text = |key: &str| {
        value(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    let version = match text("version") {
        version if version.is_empty() => "0.0.0".to_string(),
        version => version,
    };
    let core = version.split('+').next().unwrap_or_default();
    let (numbers, pre) = core.split_once('-').unwrap_or((core, ""));
    let mut numbers = numbers.split('.').map(str::to_string);
    let mut number = || numbers.next().unwrap_or_default();
    let (major, minor, patch) = (number(), number(), number());

    let readme = match value("readme") {
        Some(Value::String(path)) => path.clone(),
        Some(Value::Boolean(false)) => String::new(),
        _ => ["README.md", "README.txt", "README"]
            .into_iter()
            .find(|name| dir.join(name).is_file())
            .unwrap_or_default()
            .to_string(),
    };

    BTreeMap::from([
        ("CARGO_PKG_NAME", cargo_name.to_string()),
        ("CARGO_PKG_VERSION", version.clone()),
        ("CARGO_PKG_VERSION_MAJOR", major),
        ("CARGO_PKG_VERSION_MINOR", minor),
        ("CARGO_PKG_VERSION_PATCH", patch),
        ("CARGO_PKG_VERSION_PRE", pre.to_string()),
        ("CARGO_PKG_AUTHORS", strings(value("authors")).join(":")),
        ("CARGO_PKG_DESCRIPTION", text("description")),
        ("CARGO_PKG_HOMEPAGE", text("homepage")),
        ("CARGO_PKG_REPOSITORY", text("repository")),
        ("CARGO_PKG_LICENSE", text("license")),
        ("CARGO_PKG_LICENSE_FILE", text("license-file")),
        ("CARGO_PKG_RUST_VERSION", text("rust-version")),
        ("CARGO_PKG_README", readme),
    ])
}

fn read_table(path: &Path) -> Result<Table, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.parse::<Table>()
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The package folders to scan for a path: the package there, or its workspace's members.
pub fn discover(path: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    let manifest = dir.join("Cargo.toml");
    if !manifest.is_file() {
        return Err(format!("no Cargo.toml in {}", dir.display()));
    }
    let table = read_table(&manifest)?;
    let mut found = Vec::new();
    if table.contains_key("package") {
        found.push(dir.to_path_buf());
    }
    if let Some(workspace) = table.get("workspace").and_then(Value::as_table) {
        let excluded: Vec<PathBuf> = strings(workspace.get("exclude"))
            .iter()
            .map(|name| dir.join(name))
            .collect();
        for member in strings(workspace.get("members")) {
            let mut candidates = Vec::new();
            if let Some(parent) = member.strip_suffix("/*") {
                if let Ok(entries) = fs::read_dir(dir.join(parent)) {
                    candidates.extend(entries.flatten().map(|entry| entry.path()));
                }
                candidates.sort();
            } else if member.contains('*') {
                eprintln!("rattleify: skipping workspace member pattern `{member}`");
            } else {
                candidates.push(dir.join(&member));
            }
            for candidate in candidates {
                let is_package = candidate.join("Cargo.toml").is_file();
                if is_package && !excluded.contains(&candidate) && !found.contains(&candidate) {
                    found.push(candidate);
                }
            }
        }
    }
    if found.is_empty() {
        return Err(format!(
            "{} has no package and no workspace members",
            manifest.display()
        ));
    }
    Ok(found)
}

/// The folder of the workspace that `dir` is in, if it is in one.
pub fn workspace_root(dir: &Path) -> Option<PathBuf> {
    workspace_of(dir).map(|(root, _)| root)
}

/// The nearest manifest at or above `dir` that has a `[workspace]` table.
fn workspace_of(dir: &Path) -> Option<(PathBuf, Table)> {
    let start = fs::canonicalize(dir).ok()?;
    for folder in start.ancestors() {
        let manifest = folder.join("Cargo.toml");
        if manifest.is_file()
            && let Ok(table) = read_table(&manifest)
            && table.contains_key("workspace")
        {
            return Some((folder.to_path_buf(), table));
        }
    }
    None
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn load(dir: &Path) -> Result<Package, String> {
    let table = read_table(&dir.join("Cargo.toml"))?;
    let package = table
        .get("package")
        .and_then(Value::as_table)
        .ok_or_else(|| format!("{} has no [package]", dir.join("Cargo.toml").display()))?;
    let workspace = workspace_of(dir);
    let workspace_table = workspace
        .as_ref()
        .and_then(|(_, table)| table.get("workspace"))
        .and_then(Value::as_table);

    let cargo_name = package
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("unnamed")
        .to_string();
    let name = cargo_name.replace('-', "_");
    let edition = match package.get("edition") {
        Some(Value::String(edition)) => edition.clone(),
        // `edition.workspace = true`
        Some(Value::Table(_)) => workspace_table
            .and_then(|table| table.get("package"))
            .and_then(|package| package.get("edition"))
            .and_then(Value::as_str)
            .unwrap_or("2015")
            .to_string(),
        _ => "2015".to_string(),
    };

    let mut findings = Vec::new();
    let manifest_finding = |rule: &'static str, message: String| {
        let mut finding = Finding::new(rule, message);
        finding.file = Some("Cargo.toml".to_string());
        finding
    };

    if RESERVED_NAMES.contains(&name.as_str()) {
        findings.push(manifest_finding(
            "R007",
            format!("the crate is named `{name}`"),
        ));
    }
    if edition != "2024" {
        findings.push(manifest_finding("R008", format!("edition {edition}")));
    }

    // The library target.
    let lib = table.get("lib").and_then(Value::as_table);
    let is_macro = lib
        .and_then(|lib| lib.get("proc-macro").or_else(|| lib.get("proc_macro")))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if is_macro {
        findings.push(manifest_finding("R001", "`proc-macro = true`".to_string()));
    }
    let crate_types =
        strings(lib.and_then(|lib| lib.get("crate-type").or_else(|| lib.get("crate_type"))));
    if let Some(kind) = crate_types
        .iter()
        .find(|kind| *kind == "cdylib" || *kind == "staticlib")
    {
        findings.push(manifest_finding(
            "R010",
            format!("`crate-type` has `{kind}`"),
        ));
    }

    // The build script. `build_script::findings` says what it means, once the code is read.
    let build_script = match package.get("build") {
        Some(Value::String(path)) => Some(path.clone()),
        Some(Value::Boolean(false)) => None,
        _ => dir
            .join("build.rs")
            .is_file()
            .then(|| "build.rs".to_string()),
    };
    let mut build_dependencies: Vec<String> = [Some(&table)]
        .into_iter()
        .chain(
            table
                .get("target")
                .and_then(Value::as_table)
                .into_iter()
                .flat_map(|per_target| per_target.values().map(Value::as_table)),
        )
        .flatten()
        .filter_map(|source| {
            source
                .get("build-dependencies")
                .or_else(|| source.get("build_dependencies"))
                .and_then(Value::as_table)
        })
        .flat_map(|entries| {
            entries.iter().map(|(key, value)| {
                let package = value.get("package").and_then(Value::as_str);
                package.unwrap_or(key).to_string()
            })
        })
        .collect();
    build_dependencies.sort();
    build_dependencies.dedup();
    let links = package.contains_key("links");

    // Targets.
    let mut targets: Vec<(Target, PathBuf)> = Vec::new();
    let lib_path = lib
        .and_then(|lib| lib.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("src/lib.rs");
    if dir.join(lib_path).is_file() {
        let lib_name = lib
            .and_then(|lib| lib.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| name.clone());
        targets.push((
            Target {
                kind: "lib",
                name: lib_name,
                root: lib_path.to_string(),
            },
            dir.join(lib_path),
        ));
    }
    let add_bin = |bin_name: String, root: String, targets: &mut Vec<(Target, PathBuf)>| {
        let path = dir.join(&root);
        if path.is_file() && !targets.iter().any(|(_, existing)| *existing == path) {
            targets.push((
                Target {
                    kind: "bin",
                    name: bin_name,
                    root,
                },
                path,
            ));
        }
    };
    for bin in table
        .get("bin")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(bin) = bin.as_table() else { continue };
        let bin_name = bin
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&cargo_name)
            .to_string();
        let root = match bin.get("path").and_then(Value::as_str) {
            Some(path) => path.to_string(),
            None => [
                format!("src/bin/{bin_name}.rs"),
                format!("src/bin/{bin_name}/main.rs"),
                "src/main.rs".to_string(),
            ]
            .into_iter()
            .find(|candidate| dir.join(candidate).is_file())
            .unwrap_or_default(),
        };
        add_bin(bin_name, root, &mut targets);
    }
    if package
        .get("autobins")
        .and_then(Value::as_bool)
        .unwrap_or(true)
    {
        add_bin(cargo_name.clone(), "src/main.rs".to_string(), &mut targets);
        let mut entries: Vec<PathBuf> = fs::read_dir(dir.join("src/bin"))
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        entries.sort();
        for entry in entries {
            let stem = entry
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            if entry.is_dir() {
                add_bin(
                    stem.clone(),
                    format!("src/bin/{stem}/main.rs"),
                    &mut targets,
                );
            } else if entry.extension().is_some_and(|extension| extension == "rs") {
                add_bin(stem.clone(), format!("src/bin/{stem}.rs"), &mut targets);
            }
        }
    }
    for (target, _) in &targets {
        if target.root != "src/lib.rs" && target.root != "src/main.rs" {
            let mut finding = Finding::new("R011", format!("{} `{}`", target.kind, target.name));
            finding.file = Some(target.root.clone());
            findings.push(finding);
        }
    }

    // What isn't scanned.
    let outside: Vec<String> = ["tests", "benches", "examples"]
        .into_iter()
        .filter_map(|folder| {
            let count = fs::read_dir(dir.join(folder)).ok()?.flatten().count();
            (count > 0).then(|| format!("{count} in `{folder}/`"))
        })
        .collect();
    if !outside.is_empty() {
        findings.push(Finding::new("R012", outside.join(", ")));
    }

    // Features.
    let features = table.get("features").and_then(Value::as_table);
    let has_features = features.is_some_and(|features| !features.is_empty());
    let feature_table: BTreeMap<String, Vec<String>> = features
        .into_iter()
        .flatten()
        .map(|(name, items)| (name.clone(), strings(Some(items))))
        .collect();
    if has_features {
        let names: Vec<&str> = features
            .into_iter()
            .flat_map(|features| features.keys())
            .map(String::as_str)
            .collect();
        let shown = if names.len() > 8 {
            format!("{}, ..", names[..8].join(", "))
        } else {
            names.join(", ")
        };
        findings.push(manifest_finding(
            "R009",
            format!("{} features: {shown}", names.len()),
        ));
    }

    // Dependencies.
    let workspace_dependencies = workspace_table
        .and_then(|table| table.get("dependencies"))
        .and_then(Value::as_table);
    let workspace_root = workspace.as_ref().map(|(root, _)| root.as_path());
    let mut dependencies = Vec::new();
    let mut read = |source: &Table| {
        for (key, kind) in [
            ("dependencies", DependencyKind::Normal),
            ("dev-dependencies", DependencyKind::Dev),
        ] {
            if let Some(entries) = source.get(key).and_then(Value::as_table) {
                for (name, value) in entries {
                    dependencies.push(dependency(
                        name,
                        value,
                        kind,
                        workspace_dependencies,
                        dir,
                        workspace_root,
                    ));
                }
            }
        }
    };
    read(&table);
    if let Some(per_target) = table.get("target").and_then(Value::as_table) {
        for (spec, entries) in per_target {
            if cfg::target_table(spec) == Some(false) {
                continue;
            }
            if let Some(entries) = entries.as_table() {
                read(entries);
            }
        }
    }
    dependencies.sort_by(|a, b| (a.kind as u8, &a.name).cmp(&(b.kind as u8, &b.name)));
    dependencies.dedup_by(|a, b| a.name == b.name && a.kind == b.kind);

    let mut plain = Vec::new();
    for dependency in &dependencies {
        let rule = match dependency.class {
            DependencyClass::ProcMacro => "R003",
            DependencyClass::Foreign => "R005",
            DependencyClass::Plain => {
                if dependency.kind == DependencyKind::Normal {
                    plain.push(dependency.name.as_str());
                }
                continue;
            }
            DependencyClass::Local => continue,
        };
        let mut finding =
            manifest_finding(rule, format!("`{}`: {}", dependency.name, dependency.note));
        finding.test_only = dependency.kind == DependencyKind::Dev;
        if dependency.optional {
            finding.when = Some("optional dependency".to_string());
        }
        findings.push(finding);
    }
    if !plain.is_empty() {
        let shown = if plain.len() > 8 {
            format!("{}, ..", plain[..8].join(", "))
        } else {
            plain.join(", ")
        };
        findings.push(manifest_finding(
            "R004",
            format!(
                "{}: {shown}",
                count(plain.len(), "dependency", "dependencies")
            ),
        ));
    }

    // The lock file counts what the direct dependencies bring with them.
    let lock = [
        Some(dir.to_path_buf()),
        workspace.as_ref().map(|(root, _)| root.clone()),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join("Cargo.lock"))
    .find(|path| path.is_file());
    let locked_packages = lock.and_then(|path| read_table(&path).ok()).map(|lock| {
        lock.get("package")
            .and_then(Value::as_array)
            .map(|packages| {
                packages
                    .iter()
                    .filter(|package| package.get("source").is_some())
                    .count()
            })
            .unwrap_or(0)
    });

    let fields = fields(
        package,
        workspace_table
            .and_then(|table| table.get("package"))
            .and_then(Value::as_table),
        &cargo_name,
        dir,
    );
    Ok(Package {
        dir: dir.to_path_buf(),
        name,
        edition,
        findings,
        dependencies,
        targets,
        locked_packages,
        features: feature_table,
        is_macro,
        build_script,
        build_dependencies,
        links,
        fields,
    })
}

pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

fn dependency(
    key: &str,
    value: &Value,
    kind: DependencyKind,
    workspace: Option<&Table>,
    dir: &Path,
    workspace_root: Option<&Path>,
) -> Dependency {
    let own = value.as_table();
    let inherited = own
        .filter(|own| own.get("workspace").and_then(Value::as_bool) == Some(true))
        .and(workspace)
        .and_then(|workspace| workspace.get(key))
        .and_then(Value::as_table);
    let field = |name: &str| {
        own.and_then(|own| own.get(name))
            .or_else(|| inherited.and_then(|table| table.get(name)))
    };

    let name = field("package")
        .and_then(Value::as_str)
        .unwrap_or(key)
        .to_string();
    let mut features = strings(own.and_then(|own| own.get("features")));
    features.extend(strings(inherited.and_then(|table| table.get("features"))));
    let default_features = field("default-features")
        .or_else(|| field("default_features"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let optional = own
        .and_then(|own| own.get("optional"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // A path is relative to the manifest that has it.
    let own_path = own.and_then(|own| own.get("path")).and_then(Value::as_str);
    let inherited_path = inherited
        .and_then(|table| table.get("path"))
        .and_then(Value::as_str);
    let folder = match (own_path, inherited_path) {
        (Some(path), _) => Some(dir.join(path)),
        (None, Some(path)) => Some(workspace_root.unwrap_or(dir).join(path)),
        (None, None) => None,
    };
    let (class, note) = if let Some(path) = own_path.or(inherited_path) {
        (
            DependencyClass::Local,
            format!("a crate at `{path}`: scan it too"),
        )
    } else {
        classify(&name, &features, default_features)
    };
    features.sort();
    features.dedup();
    Dependency {
        rename: (name != key).then(|| key.to_string()),
        key: key.to_string(),
        dir: folder,
        name,
        kind,
        class,
        note,
        optional,
        features,
    }
}

fn classify(name: &str, features: &[String], default_features: bool) -> (DependencyClass, String) {
    if MACRO_ALWAYS.contains(&name) {
        return (
            DependencyClass::ProcMacro,
            "it is a procedural macro, or always uses one".to_string(),
        );
    }
    if let Some((_, needed)) = MACRO_WITH_FEATURE.iter().find(|(known, _)| *known == name)
        && let Some(feature) = features
            .iter()
            .find(|feature| needed.contains(&feature.as_str()))
    {
        return (
            DependencyClass::ProcMacro,
            format!("its `{feature}` feature is a procedural macro"),
        );
    }
    if let Some((_, feature)) = MACRO_BY_DEFAULT.iter().find(|(known, _)| *known == name)
        && (default_features || features.iter().any(|enabled| enabled == feature))
    {
        return (
            DependencyClass::ProcMacro,
            format!("its `{feature}` feature, on by default, is a procedural macro"),
        );
    }
    if FOREIGN.contains(&name) || name.ends_with("-sys") {
        return (
            DependencyClass::Foreign,
            "it calls C or the system directly".to_string(),
        );
    }
    (DependencyClass::Plain, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(name: &str, features: &[&str], default_features: bool) -> DependencyClass {
        let features: Vec<String> = features.iter().map(|feature| feature.to_string()).collect();
        classify(name, &features, default_features).0
    }

    #[test]
    fn features_decide_whether_a_macro_comes_along() {
        assert_eq!(class("serde", &[], true), DependencyClass::Plain);
        assert_eq!(
            class("serde", &["derive"], true),
            DependencyClass::ProcMacro
        );
        assert_eq!(class("tokio", &["rt", "net"], true), DependencyClass::Plain);
        assert_eq!(class("tokio", &["full"], true), DependencyClass::ProcMacro);
        assert_eq!(class("tracing", &[], true), DependencyClass::ProcMacro);
        assert_eq!(class("tracing", &["std"], false), DependencyClass::Plain);
        assert_eq!(class("thiserror", &[], false), DependencyClass::ProcMacro);
    }

    #[test]
    fn foreign_crates_are_known_by_name() {
        assert_eq!(class("libc", &[], true), DependencyClass::Foreign);
        assert_eq!(class("libz-sys", &[], true), DependencyClass::Foreign);
        assert_eq!(class("itoa", &[], true), DependencyClass::Plain);
    }
}
