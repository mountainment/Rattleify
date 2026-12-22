//! Walks a crate's modules and checks its code against the rules.
//!
//! The walk follows `mod` declarations from each target's root, as rustc
//! does, and leaves out whatever a `cfg` erases on Rattle's target. All the
//! checks read syntax only: nothing here knows a type.

use crate::cfg::{self, Gate};
use crate::model::{Finding, Stats};
use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ForeignItem, ImplItem, Item, Lit, Meta, Token, TraitItem, UseTree};

mod body;
mod facts;
mod refused;
mod unproved;

use body::{Body, Module};
use facts::Facts;

/// The derives that need no procedural macro: Rust's own, and Rattle's `Drop`.
pub const BUILTIN_DERIVES: &[&str] = &[
    "Clone",
    "Copy",
    "Debug",
    "Default",
    "Drop",
    "Eq",
    "Hash",
    "Ord",
    "PartialEq",
    "PartialOrd",
];

/// Rust's built-in attributes. Any other attribute on an item is a macro.
const BUILTIN_ATTRIBUTES: &[&str] = &[
    "allow",
    "automatically_derived",
    "bench",
    "cfg",
    "cfg_attr",
    "cfg_eval",
    "cold",
    "collapse_debuginfo",
    "coverage",
    "crate_name",
    "crate_type",
    "debugger_visualizer",
    "default",
    "deny",
    "deprecated",
    "derive",
    "doc",
    "expect",
    "export_name",
    "feature",
    "forbid",
    "fundamental",
    "global_allocator",
    "ignore",
    "inline",
    "instruction_set",
    "lang",
    "link",
    "link_name",
    "link_ordinal",
    "link_section",
    "linkage",
    "macro_export",
    "macro_use",
    "marker",
    "may_dangle",
    "must_use",
    "naked",
    "no_builtins",
    "no_core",
    "no_implicit_prelude",
    "no_link",
    "no_main",
    "no_mangle",
    "no_sanitize",
    "no_std",
    "non_exhaustive",
    "optimize",
    "panic_handler",
    "path",
    "pointee",
    "proc_macro",
    "proc_macro_attribute",
    "proc_macro_derive",
    "recursion_limit",
    "repr",
    "sanitize",
    "should_panic",
    "stable",
    "target_feature",
    "test",
    "thread_local",
    "track_caller",
    "type_length_limit",
    "unsafe",
    "unstable",
    "used",
    "warn",
    "windows_subsystem",
];

/// Attribute namespaces that belong to tools, not macros.
const TOOLS: &[&str] = &[
    "clippy",
    "diagnostic",
    "miri",
    "rust_analyzer",
    "rustc",
    "rustfmt",
];

/// Attributes that mark a function as a test, whichever crate they come from.
const TEST_ATTRIBUTES: &[&str] = &[
    "bench",
    "proptest",
    "quickcheck",
    "rstest",
    "test",
    "test_case",
];

/// The words that Rattle's lexer takes `r#` before: its keywords, but for `crate`, `self`,
/// `Self`, `super`, `ghost`, `requires` and `ensures`.
const RAW_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let",
    "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return",
    "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use",
    "virtual", "where", "while", "yield",
];

/// What an item's surroundings say about it.
#[derive(Clone, Default)]
struct Scope {
    test_only: bool,
    when: Vec<String>,
}

impl Scope {
    fn inside(&self, gate: &Gate) -> Scope {
        let mut scope = self.clone();
        scope.test_only |= gate.test_only;
        scope.when.extend(gate.when.iter().cloned());
        scope
    }
}

struct Loaded {
    /// The path relative to the crate, with forward slashes.
    shown: String,
    file: syn::File,
    scope: Scope,
    /// Which root's modules led to it first.
    root: usize,
    /// The modules from that root down to this file.
    module: Vec<String>,
    /// How many folders it lies below the root's own, if it is inside that.
    depth: Option<usize>,
    lines: usize,
}

/// A file that the walk read.
pub struct SourceFile {
    /// The path relative to the crate, with forward slashes.
    pub path: String,
    /// Which root's modules led to it first.
    pub root: usize,
    /// The modules from that root down to this file. A root's own is empty.
    pub module: Vec<String>,
    pub lines: usize,
}

pub struct Scan {
    pub findings: Vec<Finding>,
    pub stats: Stats,
    /// The variables that `env!` and `option_env!` read.
    pub env_names: Vec<String>,
    pub needs_const_eval: bool,
    /// How many test functions each root's modules have. A file that two roots share
    /// counts for the first.
    pub tests: Vec<usize>,
    /// The files that were read, in no order that means anything.
    pub files: Vec<SourceFile>,
}

/// Scans the modules below each root file.
pub fn scan(crate_dir: &Path, roots: &[PathBuf]) -> Scan {
    let starts: Vec<Start> = roots
        .iter()
        .enumerate()
        .map(|(root, path)| Start {
            path: path.clone(),
            root,
            module: Vec::new(),
        })
        .collect();
    scan_from(crate_dir, &starts, roots.len())
}

/// Scans some of a crate's top-level modules, each from its own file, as one crate. That
/// is a port's logic, whose root `init` writes.
pub fn scan_modules(crate_dir: &Path, modules: &[(String, PathBuf)]) -> Scan {
    let starts: Vec<Start> = modules
        .iter()
        .map(|(name, path)| Start {
            path: path.clone(),
            root: 0,
            module: vec![name.clone()],
        })
        .collect();
    scan_from(crate_dir, &starts, 1)
}

/// A file to walk from.
struct Start {
    path: PathBuf,
    root: usize,
    /// The modules above the file. A root has none.
    module: Vec<String>,
}

fn scan_from(crate_dir: &Path, starts: &[Start], roots: usize) -> Scan {
    let mut loader = Loader {
        crate_dir,
        seen: HashSet::new(),
        loaded: Vec::new(),
        findings: Vec::new(),
        macros: HashSet::new(),
        stats: Stats::default(),
        root: 0,
        root_folder: None,
    };
    for start in starts {
        loader.root = start.root;
        // The root above a port's module is one that `init` writes, somewhere else.
        loader.root_folder = match start.module.is_empty() {
            true => start.path.parent().map(Path::to_path_buf),
            false => None,
        };
        // A root's modules lie beside it, and a module's in a folder of its name.
        let owns_folder = start.module.is_empty();
        loader.load(
            &start.path,
            Scope::default(),
            owns_folder,
            start.module.clone(),
        );
    }

    let mut declared = Declared::default();
    let mut facts = Facts::default();
    for loaded in &loader.loaded {
        declared.visit_file(&loaded.file);
        facts.visit_file(&loaded.file);
    }

    let mut scan = Scan {
        findings: loader.findings,
        stats: loader.stats,
        env_names: Vec::new(),
        needs_const_eval: false,
        tests: vec![0; roots],
        files: loader
            .loaded
            .iter()
            .map(|loaded| SourceFile {
                path: loaded.shown.clone(),
                root: loaded.root,
                module: loaded.module.clone(),
                lines: loaded.lines,
            })
            .collect(),
    };
    for loaded in &loader.loaded {
        let gate = cfg::gate(&loaded.file.attrs);
        if gate.erased {
            scan.stats.erased_items += 1;
            continue;
        }
        let mut checker = Checker::new(
            &loaded.shown,
            &loaded.file,
            &loader.macros,
            &declared,
            &facts,
        );
        checker.scopes = vec![loaded.scope.inside(&gate)];
        checker.depth = loaded.depth;
        checker.visit_file(&loaded.file);
        scan.tests[loaded.root] += checker.tests;
        scan.findings.append(&mut checker.findings);
        scan.stats.erased_items += checker.erased;
        scan.env_names.append(&mut checker.env_names);
        scan.needs_const_eval |= checker.needs_const_eval;
    }
    scan.env_names.sort();
    scan.env_names.dedup();
    scan
}

fn relative(crate_dir: &Path, path: &Path) -> String {
    path.strip_prefix(crate_dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

// ---- Finding the files ---------------------------------------------------

struct Loader<'a> {
    crate_dir: &'a Path,
    seen: HashSet<PathBuf>,
    loaded: Vec<Loaded>,
    findings: Vec<Finding>,
    /// The names of the crate's own `macro_rules!` macros.
    macros: HashSet<String>,
    stats: Stats,
    /// The root that is being loaded.
    root: usize,
    /// The folder that the root is in, if the root is a file of the crate.
    root_folder: Option<PathBuf>,
}

impl Loader<'_> {
    /// `owns_folder` says that the file's child modules lie beside it, as for a
    /// root, a `mod.rs` or a file that a `#[path]` names.
    fn load(&mut self, path: &Path, scope: Scope, owns_folder: bool, module: Vec<String>) {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !self.seen.insert(key) {
            return;
        }
        let shown = relative(self.crate_dir, path);
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                let mut finding = Finding::new("R605", format!("can't read it: {error}"));
                finding.file = Some(shown);
                self.findings.push(finding);
                return;
            }
        };
        let lines = text.lines().count();
        self.stats.files += 1;
        self.stats.lines += lines;
        let file = match syn::parse_file(&text) {
            Ok(file) => file,
            Err(error) => {
                let start = error.span().start();
                let mut finding = Finding::new("R605", error.to_string());
                finding.file = Some(shown);
                finding.line = Some(start.line);
                finding.column = Some(start.column + 1);
                self.findings.push(finding);
                return;
            }
        };
        let folder = path.parent().unwrap_or(Path::new("."));
        let is_mod_rs = path.file_name().is_some_and(|name| name == "mod.rs");
        let children = if owns_folder || is_mod_rs {
            folder.to_path_buf()
        } else {
            folder.join(path.file_stem().unwrap_or_default())
        };
        self.modules(&file.items, path, &children, &scope, &module);
        let depth = self
            .root_folder
            .as_ref()
            .and_then(|root| folder.strip_prefix(root).ok())
            .filter(|below| {
                below
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
            })
            .map(|below| below.components().count());
        self.loaded.push(Loaded {
            shown,
            file,
            scope,
            root: self.root,
            module,
            depth,
            lines,
        });
    }

    fn modules(
        &mut self,
        items: &[Item],
        file: &Path,
        children: &Path,
        scope: &Scope,
        parents: &[String],
    ) {
        for item in items {
            match item {
                Item::Macro(definition) => {
                    if let Some(name) = &definition.ident {
                        self.macros.insert(name.to_string());
                    }
                }
                Item::Mod(module) => {
                    let gate = cfg::gate(&module.attrs);
                    if gate.erased {
                        continue;
                    }
                    let inner = scope.inside(&gate);
                    let name = module
                        .ident
                        .to_string()
                        .trim_start_matches("r#")
                        .to_string();
                    let mut below = parents.to_vec();
                    below.push(name.clone());
                    if let Some((_, items)) = &module.content {
                        self.modules(items, file, &children.join(&name), &inner, &below);
                        continue;
                    }
                    let named = path_attribute(&module.attrs);
                    let candidates = match &named {
                        Some(path) => vec![file.parent().unwrap_or(Path::new(".")).join(path)],
                        None => vec![
                            children.join(format!("{name}.rs")),
                            children.join(&name).join("mod.rs"),
                        ],
                    };
                    match candidates.into_iter().find(|candidate| candidate.is_file()) {
                        Some(path) => self.load(&path, inner, named.is_some(), below),
                        None => {
                            let start = module.ident.span().start();
                            let mut finding = Finding::new("R606", format!("`mod {name};`"));
                            finding.file = Some(relative(self.crate_dir, file));
                            finding.line = Some(start.line);
                            finding.column = Some(start.column + 1);
                            self.findings.push(finding);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn path_attribute(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| {
        let Meta::NameValue(pair) = &attr.meta else {
            return None;
        };
        if !pair.path.is_ident("path") {
            return None;
        }
        string_literal(&pair.value)
    })
}

fn string_literal(expr: &Expr) -> Option<String> {
    let Expr::Lit(literal) = expr else {
        return None;
    };
    let Lit::Str(text) = &literal.lit else {
        return None;
    };
    Some(text.value())
}

// ---- Reading attributes --------------------------------------------------

/// An attribute with `cfg_attr` and `unsafe(..)` unwrapped, and the condition
/// that a `cfg_attr` put on it.
struct Flat {
    meta: Meta,
    when: Option<String>,
}

fn flatten(attrs: &[Attribute]) -> Vec<Flat> {
    let mut flat = Vec::new();
    for attr in attrs {
        unwrap(attr.meta.clone(), None, &mut flat);
    }
    flat
}

fn unwrap(meta: Meta, when: Option<String>, flat: &mut Vec<Flat>) {
    if let Meta::List(list) = &meta {
        if list.path.is_ident("cfg_attr") {
            let Some(mut inner) = cfg::nested(&list.tokens) else {
                return;
            };
            if inner.is_empty() {
                return;
            }
            let predicate = inner.remove(0);
            let mut gate = Gate::default();
            cfg::apply(&mut gate, &predicate);
            if gate.erased {
                return;
            }
            let conditional = gate.test_only || !gate.when.is_empty();
            let when = match (when, conditional) {
                (Some(outer), true) => Some(format!("{outer} and {}", cfg::text(&predicate))),
                (None, true) => Some(cfg::text(&predicate)),
                (outer, false) => outer,
            };
            for meta in inner {
                unwrap(meta, when.clone(), flat);
            }
            return;
        }
        if list.path.is_ident("unsafe") {
            if let Some(inner) = cfg::nested(&list.tokens) {
                for meta in inner {
                    unwrap(meta, when.clone(), flat);
                }
            }
            return;
        }
    }
    flat.push(Flat { meta, when });
}

/// The last name of each derive among some attributes.
fn derived(flat: &[Flat]) -> Vec<String> {
    let parser = Punctuated::<syn::Path, Token![,]>::parse_terminated;
    flat.iter()
        .filter_map(|attr| match &attr.meta {
            Meta::List(list) if list.path.is_ident("derive") => {
                syn::parse::Parser::parse2(parser, list.tokens.clone()).ok()
            }
            _ => None,
        })
        .flatten()
        .filter_map(|path| path.segments.last().map(|last| last.ident.to_string()))
        .collect()
}

fn has(flat: &[Flat], name: &str) -> bool {
    flat.iter().any(|attr| attr.meta.path().is_ident(name))
}

fn is_test(flat: &[Flat]) -> bool {
    flat.iter().any(|attr| {
        attr.meta
            .path()
            .segments
            .last()
            .is_some_and(|segment| TEST_ATTRIBUTES.contains(&segment.ident.to_string().as_str()))
    })
}

fn path_text(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(node) => &node.attrs,
        Item::Enum(node) => &node.attrs,
        Item::ExternCrate(node) => &node.attrs,
        Item::Fn(node) => &node.attrs,
        Item::ForeignMod(node) => &node.attrs,
        Item::Impl(node) => &node.attrs,
        Item::Macro(node) => &node.attrs,
        Item::Mod(node) => &node.attrs,
        Item::Static(node) => &node.attrs,
        Item::Struct(node) => &node.attrs,
        Item::Trait(node) => &node.attrs,
        Item::TraitAlias(node) => &node.attrs,
        Item::Type(node) => &node.attrs,
        Item::Union(node) => &node.attrs,
        Item::Use(node) => &node.attrs,
        _ => &[],
    }
}

// ---- Checking the code ---------------------------------------------------

struct Checker<'a> {
    file: &'a str,
    scopes: Vec<Scope>,
    macros: &'a HashSet<String>,
    findings: Vec<Finding>,
    erased: usize,
    env_names: Vec<String>,
    needs_const_eval: bool,
    /// The test functions that it has seen.
    tests: usize,
    /// Which of `HashMap` and `HashSet` this file imports from `std`.
    std_hashes: HashSet<String>,
    /// Which of the library's names that a rule is about this file imports: `OsStr`,
    /// `Path`, `CStr` and `Flatten`. A crate can have a type of its own by such a name.
    std_names: HashSet<String>,
    declared: &'a Declared,
    /// The line of each `fn` around the code being checked, outermost first.
    functions: Vec<usize>,
    /// The type parameters in scope, outermost first.
    params: Vec<Vec<Param>>,
    /// What each item around the code declares, outermost first.
    frames: Vec<Frame>,
    /// The traits that this file imports from another crate under a name that a trait of
    /// the library has, such as `Write`.
    foreign: HashSet<String>,
    imported: Imported,
    /// The names of this file's free functions that nothing else in it has.
    functions_here: HashSet<String>,
    /// How many folders the file lies below the crate root's, if it is inside that.
    depth: Option<usize>,
    facts: &'a Facts,
    /// The functions around the code, outermost first.
    bodies: Vec<Body>,
    /// The modules of this file around the code, outermost first.
    modules: Vec<Module>,
    /// How many `unsafe` blocks are around the code.
    unsafe_blocks: usize,
    /// The code is a static's first value.
    in_static: bool,
}

/// What an item around the code being checked declares: a function, an impl or a trait.
#[derive(Default)]
struct Frame {
    /// Its type and const parameters.
    names: Vec<String>,
    /// What `Self` is inside it, if it says.
    owner: Option<Owner>,
    /// One of its bounds could suggest a type where a number's default decides it.
    contest: bool,
    /// The trait that it declares or implements.
    of: Option<String>,
    /// The name of the type that an impl is for.
    self_name: Option<String>,
    /// It is an impl for `str` or a slice that Rattle takes.
    for_text: bool,
}

/// The item that `Self` belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// `Self` is a parameter.
    Trait,
    /// `open` says that the impl's type names one of its parameters.
    Impl { open: bool },
}

/// How `Self` counts in a search for a parameter's name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SelfCounts {
    No,
    Always,
    /// Not as the start of a path, as in `Self::LIMIT`, which may be a plain constant.
    UnlessPath,
}

impl<'a> Checker<'a> {
    fn new(
        shown: &'a str,
        file: &syn::File,
        macros: &'a HashSet<String>,
        declared: &'a Declared,
        facts: &'a Facts,
    ) -> Checker<'a> {
        Checker {
            file: shown,
            scopes: vec![Scope::default()],
            macros,
            findings: Vec::new(),
            erased: 0,
            env_names: Vec::new(),
            needs_const_eval: false,
            tests: 0,
            std_hashes: std_hashes(file),
            std_names: std_names(file),
            declared,
            functions: Vec::new(),
            params: Vec::new(),
            frames: Vec::new(),
            foreign: foreign_names(file),
            imported: Imported::of(file),
            functions_here: FreeFunctions::of(file),
            depth: Some(0),
            facts,
            bodies: Vec::new(),
            modules: vec![Module::of(&file.items)],
            unsafe_blocks: 0,
            in_static: false,
        }
    }
}

impl Checker<'_> {
    fn report(&mut self, rule: &'static str, message: impl Into<String>, span: Span) {
        self.report_when(rule, message, span, None);
    }

    fn report_when(
        &mut self,
        rule: &'static str,
        message: impl Into<String>,
        span: Span,
        extra: Option<&String>,
    ) {
        let scope = self.scopes.last().expect("a scope");
        let start = span.start();
        let mut finding = Finding::new(rule, message);
        finding.file = Some(self.file.to_string());
        finding.line = Some(start.line);
        finding.column = Some(start.column + 1);
        finding.test_only = scope.test_only;
        finding.within = self.functions.last().copied();
        let conditions: Vec<&String> = scope.when.iter().chain(extra).collect();
        if !conditions.is_empty() {
            let conditions: Vec<&str> = conditions.into_iter().map(String::as_str).collect();
            finding.when = Some(conditions.join(" and "));
        }
        self.findings.push(finding);
    }

    /// Reports a name with `r#` where Rattle doesn't take one. `quoted` says that the name
    /// is a lifetime's or a label's.
    fn raw_name(&mut self, name: &Ident, quoted: bool) {
        let text = name.to_string();
        let Some(word) = text.strip_prefix("r#") else {
            return;
        };
        if quoted {
            self.report("R117", format!("`'{text}`"), name.span());
        } else if !RAW_KEYWORDS.contains(&word) {
            self.report("R117", format!("`{text}`"), name.span());
        }
    }

    /// Enters an item, or says that a `cfg` erases it.
    fn enter(&mut self, attrs: &[Attribute]) -> bool {
        let gate = cfg::gate(attrs);
        if gate.erased {
            self.erased += 1;
            return false;
        }
        let mut scope = self.scopes.last().expect("a scope").inside(&gate);
        scope.test_only |= is_test(&flatten(attrs));
        self.scopes.push(scope);
        true
    }

    fn leave(&mut self) {
        self.scopes.pop();
    }

    /// Reports the derives that aren't built in. Returns whether there was one.
    fn derives(&mut self, flat: &[Flat]) -> bool {
        let mut found = false;
        for attr in flat {
            let Meta::List(list) = &attr.meta else {
                continue;
            };
            if !list.path.is_ident("derive") {
                continue;
            }
            let parser = Punctuated::<syn::Path, Token![,]>::parse_terminated;
            let Ok(paths) = syn::parse::Parser::parse2(parser, list.tokens.clone()) else {
                continue;
            };
            for path in &paths {
                let Some(last) = path.segments.last() else {
                    continue;
                };
                let name = last.ident.to_string();
                if BUILTIN_DERIVES.contains(&name.as_str()) || self.macros.contains(&name) {
                    continue;
                }
                found = true;
                let message = format!("`#[derive({})]`", path_text(path));
                self.report_when("R108", message, path.span(), attr.when.as_ref());
            }
        }
        found
    }

    /// Reports the attributes that only a procedural macro could supply.
    fn attribute_macros(&mut self, flat: &[Flat]) {
        for attr in flat {
            let path = attr.meta.path();
            let Some(first) = path.segments.first() else {
                continue;
            };
            let first = first.ident.to_string();
            let known = if path.segments.len() == 1 {
                BUILTIN_ATTRIBUTES.contains(&first.as_str()) || first.starts_with("rustc_")
            } else {
                TOOLS.contains(&first.as_str())
            };
            if !known {
                self.report_when(
                    "R109",
                    format!("`#[{}]`", path_text(path)),
                    path.span(),
                    attr.when.as_ref(),
                );
            }
        }
    }

    fn reprs(&mut self, flat: &[Flat], on_enum: bool) {
        for attr in flat {
            let Meta::List(list) = &attr.meta else {
                continue;
            };
            if !list.path.is_ident("repr") {
                continue;
            }
            for inner in cfg::nested(&list.tokens).unwrap_or_default() {
                let Some(name) = inner.path().get_ident().map(Ident::to_string) else {
                    continue;
                };
                match (name.as_str(), on_enum) {
                    ("packed", false) => {
                        self.report_when(
                            "R103",
                            "`#[repr(packed)]`",
                            inner.span(),
                            attr.when.as_ref(),
                        );
                    }
                    ("C" | "u128" | "i128", true) => {
                        let message = format!("`#[repr({name})]` on an enum");
                        self.report_when("R104", message, inner.span(), attr.when.as_ref());
                    }
                    _ => {}
                }
            }
        }
    }

    /// A struct, enum or union: its derives, and its other attributes if no
    /// derive could own them as helpers.
    fn data_type(&mut self, attrs: &[Attribute], on_enum: bool) {
        let flat = flatten(attrs);
        self.reprs(&flat, on_enum);
        if !self.derives(&flat) {
            self.attribute_macros(&flat);
        }
    }

    /// Checks the types of a struct's or an enum's fields.
    fn fields<'f>(
        &mut self,
        attrs: &[Attribute],
        fields: impl Iterator<Item = &'f syn::Field> + Clone,
    ) {
        self.derived_fields(attrs, fields.clone());
        for field in fields {
            if !cfg::gate(&field.attrs).erased {
                self.wide_arguments(&field.ty, false);
            }
        }
    }

    fn function(&mut self, attrs: &[Attribute], signature: &syn::Signature) {
        let flat = flatten(attrs);
        self.attribute_macros(&flat);
        // Rattle's runner takes no `#[bench]`.
        if is_test(&flat) && !has(&flat, "bench") {
            self.tests += 1;
        }
        let name = &signature.ident;
        if let Some(abi) = &signature.abi {
            self.abi(abi, &format!(" fn {name}"));
            if has(&flat, "no_mangle") || has(&flat, "export_name") {
                self.report("R403", format!("`fn {name}` is exported"), name.span());
            }
        }
        if let syn::Safety::Unsafe(token) = &signature.safety {
            self.report("R401", format!("`unsafe fn {name}`"), token.span());
        }
        for (parameter, why) in unsized_and_used(signature, self.declared) {
            self.report(
                "R608",
                format!("`{parameter}: ?Sized` in `fn {name}`, {why}"),
                parameter.span(),
            );
        }
    }

    /// Checks the ABI of a function, a `fn` type or a block. `of` is what follows it.
    fn abi(&mut self, abi: &syn::Abi, of: &str) {
        let message = match &abi.name {
            Some(name) if name.value() == "C" => return,
            Some(name) => format!("`extern \"{}\"{of}`", name.value()),
            None => format!("`extern{of}`"),
        };
        self.report("R110", message, abi.span());
    }

    fn foreign_block(&mut self, block: &syn::ItemForeignMod) {
        let abi = block
            .abi
            .name
            .as_ref()
            .map(|name| name.value())
            .unwrap_or_else(|| "C".to_string());
        // A block can say `"Rust"`, which a function can't.
        if abi != "Rust" {
            self.abi(&block.abi, " { .. }");
        }
        if has(&flatten(&block.attrs), "link") {
            // The attribute's own line, which is where Rattle puts its error.
            let span = block
                .attrs
                .iter()
                .find(|attribute| attribute.path().is_ident("link"))
                .map_or_else(|| block.abi.span(), |attribute| attribute.span());
            self.report("R112", "`#[link]` on an `extern` block", span);
        }
        let mut functions = 0;
        for item in &block.items {
            match item {
                ForeignItem::Fn(_) => functions += 1,
                ForeignItem::Static(node) => {
                    self.report(
                        "R111",
                        format!("`static {}` in an `extern` block", node.ident),
                        node.ident.span(),
                    );
                }
                _ => {}
            }
        }
        let message = format!(
            "`extern \"{abi}\"` block with {}",
            crate::manifest::count(functions, "function", "functions")
        );
        self.report("R402", message, block.abi.span());
    }

    fn implementation(&mut self, node: &syn::ItemImpl) {
        self.attribute_macros(&flatten(&node.attrs));
        if let Some(token) = &node.unsafety {
            self.report("R401", "`unsafe impl`", token.span());
        }
        let Some((path, _)) = &node.trait_ else {
            return;
        };
        let Some(last) = path.segments.last() else {
            return;
        };
        let name = last.ident.to_string();
        if name == "GlobalAlloc" {
            self.report("R113", "`impl GlobalAlloc`", path.span());
        }
        // Each list starts with what an impl has to write, or may without a proof.
        let rules: Option<(&[&str], &[&str])> = match name.as_str() {
            "Iterator" => Some((&["next", "size_hint"], &["nth", "count", "last"])),
            "DoubleEndedIterator" => Some((&["next_back"], &["nth_back"])),
            _ => None,
        };
        if let Some((free, owing)) = rules {
            for item in &node.items {
                let ImplItem::Fn(method) = item else { continue };
                if cfg::gate(&method.attrs).erased {
                    continue;
                }
                let method_name = method.sig.ident.to_string();
                if owing.contains(&method_name.as_str()) {
                    self.report(
                        "R404",
                        format!("`fn {method_name}` in an `impl {name}`"),
                        method.sig.ident.span(),
                    );
                } else if !free.contains(&method_name.as_str()) {
                    self.report(
                        "R115",
                        format!("`fn {method_name}` in an `impl {name}`"),
                        method.sig.ident.span(),
                    );
                }
            }
        }
        // The other traits whose provided methods the library has as `final`. A longer
        // path says whose trait it is. A bare name is the library's unless the crate has
        // a trait by it, or the file imports one from another crate.
        let from_library = if path.segments.len() > 1 {
            path.segments
                .iter()
                .rev()
                .skip(1)
                .any(|segment| LIBRARY_MODULES.contains(&segment.ident.to_string().as_str()))
        } else {
            !self.declared.traits.contains_key(&name) && !self.foreign.contains(&name)
        };
        let finals = FINAL_METHODS
            .iter()
            .find(|(of, _)| *of == name)
            .filter(|_| from_library);
        if let Some((_, finals)) = finals {
            for item in &node.items {
                let ImplItem::Fn(method) = item else { continue };
                let method_name = method.sig.ident.to_string();
                if finals.contains(&method_name.as_str()) && !cfg::gate(&method.attrs).erased {
                    self.report(
                        "R115",
                        format!("`fn {method_name}` in an `impl {name}`"),
                        method.sig.ident.span(),
                    );
                }
            }
        }
        let header = format!("impl {} for {}", shown(path), shown(&node.self_ty));
        let own = self.sizeless(&node.self_ty);
        // `str` and a slice have rules of their own, below.
        if own.is_some_and(|kind| kind.is_library() || kind == Sizeless::Dyn) {
            self.report("R118", format!("`{header}`"), node.self_ty.span());
        }
        // An argument of the trait that has no size, as in `PartialEq<str>`.
        for (argument, kind) in self.sizeless_arguments(last) {
            if name == "AsRef" && kind == Sizeless::Path {
                self.report("R406", format!("`{header}`"), argument.span());
            } else if impl_refuses(&name, kind) {
                self.report("R119", format!("`{header}`"), argument.span());
            }
        }
        // An associated type that has no size. `Deref` alone may give `str` or a slice.
        for item in &node.items {
            let ImplItem::Type(given) = item else {
                continue;
            };
            let Some(kind) = self.sizeless(&given.ty) else {
                continue;
            };
            if cfg::gate(&given.attrs).erased {
                continue;
            }
            let target = name == "Deref" && given.ident == "Target";
            let rule = match kind {
                Sizeless::Str | Sizeless::Slice if target => continue,
                _ if target && kind.is_library() => "R122",
                _ => "R126",
            };
            self.report(
                rule,
                format!(
                    "`type {} = {}` for `{}`",
                    given.ident,
                    shown(&given.ty),
                    shown(&node.self_ty)
                ),
                given.ty.span(),
            );
        }
        if matches!(own, Some(Sizeless::Str | Sizeless::Slice)) {
            let rule = match self.takes_for_text(&name, node) {
                true => "R602",
                false => "R120",
            };
            self.report(rule, format!("`{header}`"), node.self_ty.span());
        }
    }

    /// Whether Rattle takes this impl of a trait for `str` or a slice: only of a trait that
    /// this crate declares, with no associated type.
    fn takes_for_text(&self, name: &str, node: &syn::ItemImpl) -> bool {
        let mut items = node.items.iter();
        self.declared.traits.get(name) == Some(&false)
            && !items.any(|item| matches!(item, ImplItem::Type(_)))
    }

    /// Says whether a type is one that has no size. A crate can have its own `OsStr`,
    /// `Path` or `CStr`, so a bare name counts only if the file imports the library's.
    fn sizeless(&self, ty: &syn::Type) -> Option<Sizeless> {
        match ty {
            syn::Type::Slice(_) => Some(Sizeless::Slice),
            syn::Type::TraitObject(_) => Some(Sizeless::Dyn),
            syn::Type::Paren(inner) => self.sizeless(&inner.elem),
            syn::Type::Group(inner) => self.sizeless(&inner.elem),
            syn::Type::Path(path) if path.qself.is_none() => {
                if path.path.is_ident("str") {
                    return Some(Sizeless::Str);
                }
                let segments = &path.path.segments;
                let last = segments.last()?;
                if !last.arguments.is_empty() {
                    return None;
                }
                let kind = match last.ident.to_string().as_str() {
                    "OsStr" => Sizeless::OsStr,
                    "Path" => Sizeless::Path,
                    "CStr" => Sizeless::CStr,
                    _ => return None,
                };
                let name = last.ident.to_string();
                let from_library = if segments.len() == 1 {
                    self.std_names.contains(&name)
                } else {
                    matches!(
                        segments[0].ident.to_string().as_str(),
                        "std" | "core" | "alloc"
                    )
                };
                from_library.then_some(kind)
            }
            _ => None,
        }
    }

    /// The arguments of a trait that have no size: `str` in `PartialEq<str>`, and in
    /// `Deref<Target = str>`.
    fn sizeless_arguments<'s>(
        &self,
        segment: &'s syn::PathSegment,
    ) -> Vec<(&'s syn::Type, Sizeless)> {
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return Vec::new();
        };
        arguments
            .args
            .iter()
            .filter_map(|argument| match argument {
                syn::GenericArgument::Type(ty) => Some(ty),
                syn::GenericArgument::AssocType(binding) => Some(&binding.ty),
                _ => None,
            })
            .filter_map(|ty| self.sizeless(ty).map(|kind| (ty, kind)))
            .collect()
    }

    /// The type parameter of this name, if one is in scope: whether a bound says that it
    /// is `Any`, and whether all its bounds are ones that can't imply that.
    fn param(&self, name: &str) -> Option<(bool, bool)> {
        let (mut any, mut plain) = (false, true);
        for scope in self.params.iter().rev() {
            let mut declared = false;
            for param in scope.iter().filter(|param| param.name == name) {
                any |= param.any;
                plain &= param.plain;
                declared |= param.declared;
            }
            if declared {
                return Some((any, plain));
            }
        }
        None
    }

    /// Checks `TypeId::of::<T>()` and `type_name::<T>()` for a `T` that isn't `Any`.
    fn type_identity(&mut self, path: &syn::Path, text: &str) {
        let Some(last) = path.segments.last() else {
            return;
        };
        let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
            return;
        };
        let Some(syn::GenericArgument::Type(argument)) = arguments.args.first() else {
            return;
        };
        // The type's own name, or one inside it, as in `Vec<T>`.
        let mut named = Named(Vec::new());
        named.visit_type(argument);
        let not_any = named
            .0
            .iter()
            .any(|name| self.param(name) == Some((false, true)));
        if not_any {
            self.report(
                "R123",
                format!("`{text}::<{}>()`", shown(argument)),
                argument.span(),
            );
        }
    }

    fn initializer(&mut self, kind: &str, name: &Ident, expr: &Expr) {
        let mut calls = Calls(false);
        calls.visit_expr(expr);
        if calls.0 || self.borrows_named_text(expr) {
            self.needs_const_eval = true;
            self.report("R503", format!("`{kind} {name}`"), name.span());
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Static(node) => {
                let flat = flatten(&node.attrs);
                if matches!(node.mutability, syn::StaticMutability::Mut(_)) {
                    self.report(
                        "R101",
                        format!("`static mut {}`", node.ident),
                        node.static_token.span(),
                    );
                }
                if has(&flat, "global_allocator") {
                    self.report(
                        "R113",
                        format!("`#[global_allocator] static {}`", node.ident),
                        node.ident.span(),
                    );
                }
                self.attribute_macros(&flat);
                self.initializer("static", &node.ident, &node.expr);
                self.static_with_cell(node);
            }
            Item::Const(node) => {
                self.attribute_macros(&flatten(&node.attrs));
                self.initializer("const", &node.ident, &node.expr);
                self.constant_with_pointer(&node.ident, &node.ty);
            }
            Item::Union(node) => {
                self.report(
                    "R102",
                    format!("`union {}`", node.ident),
                    node.union_token.span(),
                );
                self.data_type(&node.attrs, false);
            }
            Item::Struct(node) => {
                self.data_type(&node.attrs, false);
                self.fields(&node.attrs, node.fields.iter());
            }
            Item::Enum(node) => {
                self.data_type(&node.attrs, true);
                let fields = node.variants.iter().flat_map(|variant| &variant.fields);
                self.fields(&node.attrs, fields);
            }
            Item::ForeignMod(node) => self.foreign_block(node),
            Item::Fn(node) => self.function(&node.attrs, &node.sig),
            Item::Impl(node) => {
                self.implementation(node);
                self.impl_beside_closures(node);
            }
            Item::Trait(node) => self.attribute_macros(&flatten(&node.attrs)),
            Item::Mod(node) => self.attribute_macros(&flatten(&node.attrs)),
            Item::Type(node) => {
                self.attribute_macros(&flatten(&node.attrs));
                // A `type` item can stand for a `dyn`, but not for `str` or a slice.
                if matches!(
                    self.sizeless(&node.ty),
                    Some(Sizeless::Str | Sizeless::Slice)
                ) {
                    self.report(
                        "R126",
                        format!("`type {} = {}`", node.ident, shown(&node.ty)),
                        node.ty.span(),
                    );
                }
            }
            Item::Macro(node) => {
                if let Some(name) = &node.ident
                    && has_ident(node.mac.tokens.clone(), "expr_2021")
                {
                    self.report(
                        "R116",
                        format!("`expr_2021` in `macro_rules! {name}`"),
                        name.span(),
                    );
                }
            }
            Item::Use(node) => {
                let mut paths = Vec::new();
                flatten_use(&node.tree, &mut Vec::new(), &mut paths);
                for (segments, span) in paths {
                    let text = segments.join("::");
                    let last = segments.last().map_or("", String::as_str);
                    if is_arch(&segments) {
                        // The module's macros are inline assembly, and the rest of it
                        // is the intrinsics.
                        let rule = match last {
                            "asm" | "global_asm" | "naked_asm" => "R105",
                            _ => "R106",
                        };
                        self.report(rule, format!("`use {text}`"), span);
                    } else if matches!(segments[0].as_str(), "std" | "core" | "alloc")
                        && let Some(rule) = missing_name(&segments[1..])
                    {
                        self.report(rule, format!("`use {text}`"), span);
                    } else if has_pair(&segments, "process", "Command") {
                        self.report("R201", format!("`use {text}`"), span);
                    }
                }
            }
            _ => {}
        }
    }

    fn path(&mut self, path: &syn::Path) {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        let Some(last) = segments.last().map(String::as_str) else {
            return;
        };
        let count = segments.len();
        let before_last = if count >= 2 {
            segments[count - 2].as_str()
        } else {
            ""
        };
        let text = segments.join("::");
        let span = path.span();
        if is_arch(&segments) {
            self.report("R106", format!("`{text}`"), span);
        } else if has_pair(&segments, "process", "Command") {
            self.report("R201", format!("`{text}`"), span);
        } else if matches!(last, "set_var" | "remove_var") && (count == 1 || before_last == "env") {
            self.report("R202", format!("`{text}`"), span);
        } else if (last == "new_cyclic" && matches!(before_last, "Rc" | "Arc"))
            || matches!(last, "increment_strong_count" | "decrement_strong_count")
        {
            self.report("R204", format!("`{text}`"), span);
        } else if last == "map" && before_last == "Ref" {
            self.report("R205", format!("`{text}`"), span);
        } else if last == "catch_unwind" {
            self.report("R301", format!("`{text}`"), span);
        } else if last == "new" && matches!(before_last, "HashMap" | "HashSet") {
            // Another crate's map of the same name, such as hashbrown's, isn't meant.
            if self.std_hashes.contains(before_last)
                || segments.iter().any(|segment| segment == "collections")
            {
                self.report("R302", format!("`{text}()`"), span);
            }
        } else if matches!(last, "capture" | "force_capture") && before_last == "Backtrace" {
            self.report("R303", format!("`{text}`"), span);
        } else if last == "set_hook" && (count == 1 || before_last == "panic") {
            self.report("R304", format!("`{text}`"), span);
        } else if matches!(last, "read_volatile" | "write_volatile") {
            self.report("R114", format!("`{text}`"), span);
        } else if let Some(rule) = self
            .in_library(&segments)
            .and_then(|below| missing_name(&below))
        {
            self.report(rule, format!("`{text}`"), span);
        } else if count >= 2
            && self.is_library_type(&segments[..count - 1])
            && let Some(rule) = missing_function(before_last, last)
        {
            self.report(rule, format!("`{text}`"), span);
        }

        // What the library has in another shape, lacks, or hasn't proved.
        let Some(segment) = path.segments.last() else {
            return;
        };
        if self.is_library_type(&segments) {
            self.held(last, segment);
        }
        if matches!(last, "Box" | "Rc" | "Arc")
            && let Some((inner, Sizeless::OsStr | Sizeless::CStr)) =
                self.sizeless_arguments(segment).into_iter().next()
        {
            self.report("R121", format!("`{last}<{}>`", shown(inner)), span);
        }
        if count == 1
            && self.declared.unsized_types.contains(last)
            && let Some((inner, Sizeless::Str | Sizeless::Slice)) =
                self.sizeless_arguments(segment).into_iter().next()
        {
            self.report("R124", format!("`{last}<{}>`", shown(inner)), span);
        }
        if count == 2
            && let Some(header) = self.declared.reference_impls.get(before_last)
        {
            self.report(
                "R609",
                format!("`{text}(..)`, if it is given `&str`s or slices: the crate has `{header}`"),
                span,
            );
        }
        if last == "Flatten" && type_arguments(segment) == 1 {
            let from_library = if count == 1 {
                self.std_names.contains("Flatten")
            } else {
                segments.iter().any(|segment| segment == "iter")
            };
            if from_library {
                self.report("R206", format!("`{}`", shown(path)), span);
            }
        }
        if matches!(last, "from_encoded_bytes_unchecked" | "into_boxed_os_str") {
            self.report("R207", format!("`{text}`"), span);
        }
        let unproved = match last {
            "downcast" => matches!(before_last, "Box" | "Rc" | "Arc"),
            "new_uninit" | "new_zeroed" | "write" => before_last == "Box",
            "zeroed" => before_last == "MaybeUninit",
            "spare_capacity_mut" => before_last == "Vec",
            _ => false,
        };
        if unproved {
            self.report("R405", format!("`{text}`"), span);
        }
        if (last == "of" && before_last == "TypeId")
            || (last == "type_name" && matches!(before_last, "" | "any"))
        {
            self.type_identity(path, &text);
        }
    }

    /// A path's place below `std`, if it starts there or at a module that this file
    /// imports from there. A name imported by itself is reported where it is imported.
    fn in_library(&self, segments: &[String]) -> Option<Vec<String>> {
        let (first, rest) = segments.split_first()?;
        if rest.is_empty() {
            return None;
        }
        if let Some(from) = self.imported.library.get(first) {
            return Some(from.iter().chain(rest).cloned().collect());
        }
        matches!(first.as_str(), "std" | "core" | "alloc").then(|| rest.to_vec())
    }

    /// Whether a path to a type can only mean the library's type of that name: it goes
    /// through the library, or nothing in the crate or this file gives the name to another.
    fn is_library_type(&self, segments: &[String]) -> bool {
        match segments {
            [] => false,
            [name] => {
                !self.imported.elsewhere.contains(name) && !self.declared.types.contains(name)
            }
            _ => self.in_library(segments).is_some(),
        }
    }

    /// Checks what one of the library's own types is given: a cell, a lock, a pointer.
    fn held(&mut self, name: &str, segment: &syn::PathSegment) {
        for (inner, kind) in self.sizeless_arguments(segment) {
            let refused = match name {
                "NonNull" | "PhantomData" | "Cell" | "UnsafeCell" | "ManuallyDrop" => true,
                "BufReader" | "BufWriter" => kind == Sizeless::Dyn,
                "RefCell" | "Mutex" | "RwLock" | "Ref" | "RefMut" | "MutexGuard"
                | "RwLockReadGuard" | "RwLockWriteGuard" => kind != Sizeless::Dyn,
                "Weak" => kind.is_library(),
                _ => false,
            };
            if refused {
                self.report("R128", format!("`{name}<{}>`", shown(inner)), inner.span());
            }
        }
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return;
        };
        let Some(inner) = arguments.args.iter().find_map(|argument| match argument {
            syn::GenericArgument::Type(ty) => Some(ty),
            _ => None,
        }) else {
            return;
        };
        if name == "Box" && self.is_lock_of_dyn(inner) {
            self.report("R128", format!("`Box<{}>`", shown(inner)), inner.span());
        }
        if name == "Pin"
            && let syn::Type::Path(pointer) = inner
            && let Some(last) = pointer.path.segments.last()
        {
            match last.ident.to_string().as_str() {
                "Rc" | "Arc" => {
                    self.report("R133", format!("`Pin<{}>`", shown(inner)), inner.span());
                }
                "Box" => {
                    let to = self.sizeless_arguments(last).into_iter().next();
                    if to.is_some_and(|(_, kind)| kind != Sizeless::Dyn) {
                        self.report("R128", format!("`Pin<{}>`", shown(inner)), inner.span());
                    }
                }
                _ => {}
            }
        }
    }

    /// A `RefCell`, a `Mutex` or an `RwLock` of a `dyn`. Rattle has these for an `Rc`, an
    /// `Arc` and a shared reference only.
    fn is_lock_of_dyn(&self, ty: &syn::Type) -> bool {
        let syn::Type::Path(path) = ty else {
            return false;
        };
        let segments: Vec<String> = path
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        path.path.segments.last().is_some_and(|last| {
            matches!(
                last.ident.to_string().as_str(),
                "RefCell" | "Mutex" | "RwLock"
            ) && self.is_library_type(&segments)
                && matches!(
                    self.sizeless_arguments(last).first(),
                    Some((_, Sizeless::Dyn))
                )
        })
    }

    /// Checks an impl for every `Rc<T>` or `Arc<T>`, of a trait that has one for every
    /// closure.
    fn impl_beside_closures(&mut self, node: &syn::ItemImpl) {
        if let Some((of, _)) = &node.trait_
            && let Some(of) = of.segments.last()
            && self.declared.closure_impls.contains(&of.ident.to_string())
            && takes_only_params(of, &node.generics)
            && let syn::Type::Path(own) = &*node.self_ty
            && let Some(own) = own.path.segments.last()
            && matches!(own.ident.to_string().as_str(), "Rc" | "Arc")
            && type_arguments(own) == 1
            && takes_only_params(own, &node.generics)
        {
            self.report(
                "R132",
                format!(
                    "`impl {} for {}`, beside an impl for every closure",
                    of.ident,
                    shown(&node.self_ty)
                ),
                node.self_ty.span(),
            );
        }
    }

    /// Checks the arguments of a call for a trait's method that is given as a function, as
    /// in `.map(ToOwned::to_owned)`.
    fn functions_given(&mut self, arguments: &Punctuated<Expr, Token![,]>) {
        for argument in arguments {
            if let Expr::Path(path) = peeled(argument)
                && path.qself.is_none()
                && let [.., of, method] = &path.path.segments.iter().collect::<Vec<_>>()[..]
                && of.arguments.is_none()
                && TEXT_METHODS
                    .iter()
                    .any(|(a, b)| of.ident == *a && method.ident == *b)
                && !self.declared.traits.contains_key(&of.ident.to_string())
            {
                let message = format!(
                    "`{}` as a function, if a `&str` or a slice goes through it",
                    shown(path)
                );
                self.report("R610", message, path.span());
            }
            if let Expr::Path(path) = peeled(argument)
                && path_text(&path.path) == "char::try_from"
            {
                self.report("R611", "`char::try_from` as a function", path.span());
            }
        }
    }

    /// Whether an expression names one of the crate's functions, and nothing else that has
    /// the name in this file.
    fn names_function(&self, expr: &Expr) -> bool {
        let Expr::Path(path) = peeled(expr) else {
            return false;
        };
        let Some(last) = path.path.segments.last() else {
            return false;
        };
        let name = last.ident.to_string();
        if path.path.segments.len() == 1 {
            return self.functions_here.contains(&name);
        }
        // Through modules alone: `Opcode::add` can be a variant of an enum.
        let lowercase = |name: &str| name.starts_with(|c: char| c.is_lowercase());
        self.declared.methods.contains(&name)
            && path
                .path
                .segments
                .iter()
                .all(|segment| lowercase(&segment.ident.to_string()))
    }

    /// Checks what is inside an item that declares type parameters, or inside a function.
    fn inside(
        &mut self,
        generics: Option<&syn::Generics>,
        function: Option<(&syn::Signature, Option<&syn::Block>)>,
        owner: Option<&Item>,
        check: impl FnOnce(&mut Self),
    ) {
        if let Some(generics) = generics {
            self.params.push(params_of(generics));
            let mut frame = self.frame(generics);
            match owner {
                Some(Item::Impl(node)) => {
                    let open =
                        mentions(node.self_ty.to_token_stream(), &frame.names, SelfCounts::No);
                    frame.owner = Some(Owner::Impl { open });
                    let last =
                        |path: &syn::Path| path.segments.last().map(|it| it.ident.to_string());
                    frame.of = node.trait_.as_ref().and_then(|(path, _)| last(path));
                    if let syn::Type::Path(own) = &*node.self_ty {
                        frame.self_name = last(&own.path);
                    }
                    let own = self.sizeless(&node.self_ty);
                    frame.for_text = matches!(own, Some(Sizeless::Str | Sizeless::Slice))
                        && frame
                            .of
                            .as_ref()
                            .is_some_and(|of| self.takes_for_text(of, node));
                }
                Some(Item::Trait(node)) => {
                    frame.owner = Some(Owner::Trait);
                    frame.of = Some(node.ident.to_string());
                    // In a trait, `Self: Trait` is a bound in scope too.
                    frame.contest |= self.declared.contests(&node.ident.to_string());
                }
                _ => {}
            }
            self.frames.push(frame);
        }
        if let Some((signature, block)) = function {
            self.functions.push(signature.fn_token.span().start().line);
            // A function in an impl or a trait has that around it. A free one has itself.
            let of = match owner {
                Some(_) => None,
                None => self.frames.iter().rev().find(|frame| frame.owner.is_some()),
            };
            // Rattle takes the methods of an impl for `str` or a slice as plain functions.
            let of = of
                .filter(|frame| !frame.for_text)
                .and_then(|frame| frame.of.clone());
            let body = Body::of(signature, block, of, |expr| self.names_function(expr));
            self.bodies.push(body);
        }
        let unsafe_blocks = std::mem::take(&mut self.unsafe_blocks);
        check(self);
        self.unsafe_blocks = unsafe_blocks;
        if function.is_some() {
            self.functions.pop();
            self.bodies.pop();
        }
        if generics.is_some() {
            self.params.pop();
            self.frames.pop();
        }
    }

    /// What an item's generics declare.
    fn frame(&self, generics: &syn::Generics) -> Frame {
        let mut names = Vec::new();
        for param in &generics.params {
            match param {
                syn::GenericParam::Type(param) => names.push(param.ident.to_string()),
                syn::GenericParam::Const(param) => names.push(param.ident.to_string()),
                syn::GenericParam::Lifetime(_) => {}
            }
        }
        let own = generics.type_params().flat_map(|param| &param.bounds);
        let written = generics
            .where_clause
            .iter()
            .flat_map(|clause| &clause.predicates)
            .filter_map(|predicate| match predicate {
                syn::WherePredicate::Type(predicate) => Some(&predicate.bounds),
                _ => None,
            })
            .flatten();
        let contest = own.chain(written).any(|bound| match bound {
            syn::TypeParamBound::Trait(bound) => self.suggests(bound),
            _ => false,
        });
        Frame {
            names,
            owner: None,
            contest,
            ..Frame::default()
        }
    }

    /// Whether a bound in scope lets Rattle take a type from it where Rust would take a
    /// number's default. Its compiler does for a trait of the crate whose supertraits, or
    /// whose associated types' bounds, reach a trait with a type parameter and a blanket
    /// impl, and for `From` of a number that isn't a default.
    fn suggests(&self, bound: &syn::TraitBound) -> bool {
        let Some(last) = bound.path.segments.last() else {
            return false;
        };
        let name = last.ident.to_string();
        if self.declared.traits.contains_key(&name) {
            return self.declared.contests(&name);
        }
        let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
            return false;
        };
        name == "From"
            && arguments.args.iter().any(|argument| {
                matches!(argument, syn::GenericArgument::Type(syn::Type::Path(of))
                    if of.path.get_ident().is_some_and(|of| NOT_DEFAULTS.contains(&of.to_string().as_str())))
            })
    }

    /// Whether `Self` here is a type that depends on a parameter.
    fn open_self(&self) -> bool {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.owner)
            .is_some_and(|owner| owner != Owner::Impl { open: false })
    }

    /// Whether a name is a type parameter in scope.
    fn is_param(&self, name: &str) -> bool {
        self.params
            .iter()
            .flatten()
            .any(|param| param.declared && param.name == name)
    }

    /// Reports a constant that depends on a parameter of the impl or the trait around it.
    /// A value that only forwards a parameter's constant, or a const parameter, is taken.
    /// Says whether it did.
    fn dependent_const(&mut self, name: &Ident, ty: &syn::Type, value: Option<&Expr>) -> bool {
        let (Some(frame), Some(value)) = (self.frames.last(), value) else {
            return false;
        };
        let names = &frame.names;
        let (depends, place) = match frame.owner {
            // A trait's default: `Self` is a parameter, at the start of a path too.
            Some(Owner::Trait) => {
                let depends = mentions(value.to_token_stream(), names, SelfCounts::Always)
                    || mentions(ty.to_token_stream(), names, SelfCounts::Always);
                (depends, "with a default in a trait")
            }
            Some(Owner::Impl { open }) if !names.is_empty() => {
                let forwards = match peeled(value) {
                    Expr::Path(path) if path.qself.is_none() => {
                        let segments = &path.path.segments;
                        segments.len() <= 2 && names.contains(&segments[0].ident.to_string())
                    }
                    _ => false,
                };
                let (in_type, in_value) = match open {
                    true => (SelfCounts::Always, SelfCounts::UnlessPath),
                    false => (SelfCounts::No, SelfCounts::No),
                };
                let depends = !forwards
                    && (mentions(ty.to_token_stream(), names, in_type)
                        || mentions(value.to_token_stream(), names, in_value));
                (depends, "in a generic impl")
            }
            _ => return false,
        };
        if depends {
            self.report("R125", format!("`const {name}` {place}"), name.span());
        }
        depends
    }

    /// Reports a number with no suffix that a call hands to a generic function of a type
    /// parameter, where a bound in scope could also have given its type. `through` is the
    /// call without its arguments, for the message.
    fn open_numbers(
        &mut self,
        through: String,
        name: &Ident,
        arguments: &Punctuated<Expr, Token![,]>,
    ) {
        if !self.frames.iter().any(|frame| frame.contest) {
            return;
        }
        let Some(positions) = self.declared.open_arguments.get(&name.to_string()) else {
            return;
        };
        for (position, argument) in arguments.iter().enumerate() {
            if positions.contains(&position) && is_open_number(argument) {
                self.report(
                    "R127",
                    format!("`{}` given to `{through}`", shown(argument)),
                    argument.span(),
                );
            }
        }
    }

    /// Checks the path that an `include_str!` gets. In a macro's rules it is read from the
    /// file that calls the macro, so `in_rules` leaves out where it points.
    fn included_text(&mut self, span: Span, tokens: &TokenStream, in_rules: bool) {
        let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
        let path = syn::parse::Parser::parse2(parser, tokens.clone())
            .ok()
            .and_then(|arguments| arguments.first().and_then(string_literal));
        let Some(path) = path else {
            let message = format!("`include_str!({})`", cfg::tidy(&tokens.to_string()));
            return self.report("R129", message, span);
        };
        let Some(depth) = self.depth.filter(|_| !in_rules) else {
            return;
        };
        // Rattle looks at the path as it is written: one that leaves the folder and
        // comes back is refused too.
        let mut left = Some(depth);
        for part in path.split('/') {
            left = match part {
                "" | "." => left,
                ".." => left.and_then(|left| left.checked_sub(1)),
                _ => left.map(|left| left + 1),
            };
        }
        if left.is_none() || path.starts_with('/') {
            self.report("R129", format!("`include_str!(\"{path}\")`"), span);
        }
    }

    /// Checks a macro call by its name. `tokens` are its arguments.
    fn macro_call(&mut self, name: &str, span: Span, tokens: &TokenStream, in_rules: bool) {
        match name {
            "asm" | "global_asm" | "naked_asm" => self.report("R105", format!("`{name}!`"), span),
            "include" | "include_bytes" => self.report("R107", format!("`{name}!`"), span),
            "include_str" => self.included_text(span, tokens, in_rules),
            "is_x86_feature_detected" => self.report("R106", format!("`{name}!`"), span),
            "thread_local" => {
                self.needs_const_eval = true;
                self.report("R502", "`thread_local!`", span);
                if !in_rules {
                    self.local_keys(tokens);
                    self.key_types(tokens);
                }
            }
            "addr_of" | "addr_of_mut" if !in_rules => {
                if let Ok(place) = syn::parse2::<Expr>(tokens.clone()) {
                    let text = format!("{name}!({})", shown(&place));
                    self.raw_borrow(&place, name == "addr_of_mut", &text, span);
                }
            }
            "env" | "option_env" => {
                let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
                let variable = syn::parse::Parser::parse2(parser, tokens.clone())
                    .ok()
                    .and_then(|arguments| arguments.first().and_then(string_literal));
                match variable {
                    Some(variable) => {
                        self.report("R501", format!("`{name}!(\"{variable}\")`"), span);
                        self.env_names.push(variable);
                    }
                    None => self.report("R501", format!("`{name}!`"), span),
                }
            }
            _ => {}
        }
    }

    /// Looks through tokens that didn't parse as code, such as a macro's rules.
    fn tokens(&mut self, tokens: TokenStream) {
        let mut previous: Option<Ident> = None;
        let mut after_tick = false;
        let mut trees = tokens.into_iter().peekable();
        while let Some(tree) = trees.next() {
            match tree {
                TokenTree::Ident(ident) => {
                    let quoted = std::mem::take(&mut after_tick);
                    self.raw_name(&ident, quoted);
                    // `'static` is a lifetime, not the keyword.
                    if quoted {
                        previous = None;
                        continue;
                    }
                    if ident == "mut"
                        && previous
                            .as_ref()
                            .is_some_and(|previous| previous == "static")
                    {
                        self.report("R101", "`static mut` in a macro", ident.span());
                    }
                    if ident == "unsafe" {
                        let only_cast = matches!(trees.peek(), Some(TokenTree::Group(block))
                            if only_casts_float_tokens(block.stream()));
                        if !only_cast {
                            self.report("R401", "`unsafe` in a macro", ident.span());
                        }
                    }
                    previous = Some(ident);
                }
                TokenTree::Punct(punct) => {
                    after_tick = punct.as_char() == '\'';
                    let name = previous.take();
                    if punct.as_char() == '!'
                        && let (Some(name), Some(TokenTree::Group(group))) = (name, trees.peek())
                    {
                        self.macro_call(&name.to_string(), name.span(), &group.stream(), true);
                    }
                }
                TokenTree::Group(group) => {
                    previous = None;
                    after_tick = false;
                    // The scan reads no attribute, and a `#[doc = ..]` may include any text.
                    if !is_doc(&group) {
                        self.tokens(group.stream());
                    }
                }
                TokenTree::Literal(_) => {
                    previous = None;
                    after_tick = false;
                }
            }
        }
    }
}

/// Whether these are the brackets of a `#[doc = ..]`.
fn is_doc(group: &proc_macro2::Group) -> bool {
    let mut inside = group.stream().into_iter();
    group.delimiter() == proc_macro2::Delimiter::Bracket
        && matches!(inside.next(), Some(TokenTree::Ident(name)) if name == "doc")
        && matches!(inside.next(), Some(TokenTree::Punct(is)) if is.as_char() == '=')
}

/// Whether every type that a path's last segment is given is a parameter, as in
/// `Handler<A>` or `Rc<T>`. It is so too if there are none.
fn takes_only_params(segment: &syn::PathSegment, generics: &syn::Generics) -> bool {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return segment.arguments.is_none();
    };
    arguments.args.iter().all(|argument| match argument {
        syn::GenericArgument::Type(syn::Type::Path(ty)) => ty
            .path
            .get_ident()
            .is_some_and(|name| generics.type_params().any(|param| param.ident == *name)),
        syn::GenericArgument::Lifetime(_) => true,
        _ => false,
    })
}

/// Whether some bounds say that a type is a closure.
fn is_closure_bound<'a>(bounds: impl IntoIterator<Item = &'a syn::TypeParamBound>) -> bool {
    bound_names(bounds).any(|name| matches!(name.as_str(), "Fn" | "FnMut" | "FnOnce"))
}

fn is_primitive(name: &str) -> bool {
    matches!(
        name,
        "str"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
    )
}

/// A type that has no size.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sizeless {
    Str,
    Slice,
    Dyn,
    OsStr,
    Path,
    CStr,
}

impl Sizeless {
    /// One of the library's own that Rattle has only as its pointers.
    fn is_library(self) -> bool {
        matches!(self, Sizeless::OsStr | Sizeless::Path | Sizeless::CStr)
    }
}

/// Whether Rattle refuses an impl of this trait with an argument of this kind. Every
/// answer here is one that its compiler gave.
fn impl_refuses(name: &str, kind: Sizeless) -> bool {
    match name {
        "AsRef" => kind == Sizeless::CStr,
        "AsMut" => kind == Sizeless::Str,
        "Borrow" => matches!(kind, Sizeless::OsStr | Sizeless::Path),
        "BorrowMut" => false,
        _ => true,
    }
}

/// The same for a bound, as in `T: PartialEq<str>` or `S: Deref<Target = str>`. A `dyn`
/// there, and the conversions that weren't tried, are left alone.
fn bound_refuses(name: &str, kind: Sizeless) -> bool {
    match name {
        "AsRef" | "AsMut" | "BorrowMut" => false,
        "Borrow" => kind == Sizeless::Path,
        _ => kind != Sizeless::Dyn,
    }
}

/// The types that a piece of code names by one word, such as a type parameter.
struct Named(Vec<String>);

impl<'ast> Visit<'ast> for Named {
    fn visit_type_path(&mut self, node: &'ast syn::TypePath) {
        if node.qself.is_none()
            && let Some(name) = node.path.get_ident()
        {
            self.0.push(name.to_string());
        }
        visit::visit_type_path(self, node);
    }
}

/// How many type arguments a path's segment has.
fn type_arguments(segment: &syn::PathSegment) -> usize {
    match &segment.arguments {
        syn::PathArguments::AngleBracketed(arguments) => arguments
            .args
            .iter()
            .filter(|argument| matches!(argument, syn::GenericArgument::Type(_)))
            .count(),
        _ => 0,
    }
}

/// A piece of code as text, without the spaces that printing its tokens adds.
fn shown(code: &impl ToTokens) -> String {
    code.to_token_stream()
        .to_string()
        .replace(" :: ", "::")
        .replace(":: ", "::")
        .replace(" < ", "<")
        .replace("< ", "<")
        .replace(" <", "<")
        .replace(" >", ">")
        .replace("& ", "&")
        .replace(" ,", ",")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace("* const ", "*const ")
        .replace("* mut ", "*mut ")
}

/// Whether an `unsafe` block is only a call of `to_int_unchecked` on a name. Rattle
/// proves that one as it is.
fn only_casts_float(block: &syn::Block) -> bool {
    let [syn::Stmt::Expr(Expr::MethodCall(call), None)] = block.stmts.as_slice() else {
        return false;
    };
    call.method == "to_int_unchecked"
        && call.args.is_empty()
        && matches!(peeled(&call.receiver), Expr::Path(_) | Expr::Field(_))
}

/// The same for a block that is only tokens, as in a macro's rules: a name, the method
/// and its type, and no other call.
fn only_casts_float_tokens(tokens: TokenStream) -> bool {
    let mut names = 0;
    let mut calls = 0;
    let mut casts = false;
    for tree in tokens {
        match tree {
            TokenTree::Ident(ident) if ident == "to_int_unchecked" => casts = true,
            TokenTree::Ident(_) => names += 1,
            TokenTree::Group(group) => {
                calls += 1;
                if !group.stream().is_empty() {
                    return false;
                }
            }
            TokenTree::Punct(punct) if "$.:<>".contains(punct.as_char()) => {}
            _ => return false,
        }
    }
    // The receiver and the type to cast to.
    casts && calls == 1 && names == 2
}

/// Whether tokens name one of these parameters, or `Self` where that counts.
fn mentions(tokens: TokenStream, names: &[String], own: SelfCounts) -> bool {
    let mut trees = tokens.into_iter().peekable();
    while let Some(tree) = trees.next() {
        let found = match tree {
            TokenTree::Ident(ident) if ident == "Self" => {
                let starts_path =
                    matches!(trees.peek(), Some(TokenTree::Punct(next)) if next.as_char() == ':');
                match own {
                    SelfCounts::Always => true,
                    SelfCounts::UnlessPath => !starts_path,
                    SelfCounts::No => false,
                }
            }
            TokenTree::Ident(ident) => names.contains(&ident.to_string()),
            TokenTree::Group(group) => mentions(group.stream(), names, own),
            _ => false,
        };
        if found {
            return true;
        }
    }
    false
}

/// An expression without the parentheses around it.
fn peeled(expr: &Expr) -> &Expr {
    match expr {
        Expr::Paren(inner) => peeled(&inner.expr),
        Expr::Group(inner) => peeled(&inner.expr),
        _ => expr,
    }
}

/// Whether an expression is a number with no suffix, which takes its type from where it
/// is used, or else Rust's default.
fn is_open_number(expr: &Expr) -> bool {
    match peeled(expr) {
        Expr::Lit(literal) => match &literal.lit {
            Lit::Int(number) => number.suffix().is_empty(),
            Lit::Float(number) => number.suffix().is_empty(),
            _ => false,
        },
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => is_open_number(&unary.expr),
        _ => false,
    }
}

/// The number types that a literal never gets by default.
const NOT_DEFAULTS: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i64", "i128", "isize", "f32",
];

/// The provided methods that Rattle's library has as `final`, by trait. An impl can't
/// write its own. `Iterator` and `DoubleEndedIterator` have nearly all of theirs so, and
/// are told by what they may write instead.
const FINAL_METHODS: &[(&str, &[&str])] = &[
    ("Clone", &["clone_from"]),
    ("PartialEq", &["ne"]),
    ("PartialOrd", &["lt", "le", "gt", "ge"]),
    ("Ord", &["min", "max", "clamp"]),
    ("Write", &["write_fmt", "by_ref"]),
    ("Read", &["by_ref", "bytes", "chain", "take"]),
    ("BufRead", &["split", "lines"]),
    ("BuildHasher", &["hash_one"]),
    ("RangeBounds", &["contains"]),
    ("ToOwned", &["clone_into"]),
];

/// The stable names of `std` that Rattle's library lacks, by module, each with its rule.
/// They come from a crate that imports every stable name, and Rattle refuses each.
const MISSING_NAMES: &[(&str, &str, &[&str])] = &[
    ("R113", "alloc", &["GlobalAlloc", "System"]),
    ("R114", "ptr", &["read_volatile", "write_volatile"]),
    (
        "R201",
        "process",
        &[
            "Child",
            "ChildStderr",
            "ChildStdin",
            "ChildStdout",
            "Command",
            "CommandArgs",
            "CommandEnvs",
            "ExitStatus",
            "Output",
            "Stdio",
        ],
    ),
    ("R201", "os::unix", &["process"]),
    // The macro, right below `std`.
    ("R208", "", &["assert_matches"]),
    ("R208", "fs", &["soft_link"]),
    ("R208", "hash", &["SipHasher"]),
    ("R208", "mem", &["uninitialized"]),
    ("R208", "ops", &["AsyncFn", "AsyncFnMut", "AsyncFnOnce"]),
    ("R208", "os::linux", &["raw"]),
    ("R208", "os::unix", &["raw", "thread"]),
    ("R208", "os::unix::fs", &["chroot"]),
    ("R208", "panic", &["PanicInfo"]),
    ("R208", "path", &["Prefix"]),
    ("R208", "primitive", &["str"]),
    (
        "R208",
        "ptr",
        &[
            "slice_from_raw_parts",
            "slice_from_raw_parts_mut",
            "with_exposed_provenance",
            "with_exposed_provenance_mut",
        ],
    ),
    (
        "R208",
        "str",
        &[
            "LinesAny",
            "from_boxed_utf8_unchecked",
            "from_utf8_mut",
            "from_utf8_unchecked_mut",
        ],
    ),
    ("R208", "string", &["ParseError"]),
    ("R208", "sync", &["ONCE_INIT", "OnceState"]),
    (
        "R208",
        "sync::atomic",
        &[
            "ATOMIC_BOOL_INIT",
            "ATOMIC_ISIZE_INIT",
            "ATOMIC_USIZE_INIT",
            "spin_loop_hint",
        ],
    ),
    ("R208", "thread", &["sleep_ms"]),
];

/// The rule about a path below `std`, if it starts with a name that Rattle lacks.
fn missing_name(below: &[String]) -> Option<&'static str> {
    (0..below.len()).find_map(|at| {
        let module = below[..at].join("::");
        MISSING_NAMES
            .iter()
            .find(|(_, of, names)| *of == module && names.contains(&below[at].as_str()))
            .map(|(rule, _, _)| *rule)
    })
}

/// The rule about a function of one of the library's types that Rattle's lacks.
fn missing_function(of: &str, name: &str) -> Option<&'static str> {
    let atomic = of.starts_with("Atomic");
    match (of, name) {
        ("Rc" | "Arc", "pin") => Some("R133"),
        (
            "Pin",
            "as_deref_mut"
            | "as_mut"
            | "as_ref"
            | "get_mut"
            | "get_ref"
            | "get_unchecked_mut"
            | "into_inner"
            | "into_inner_unchecked"
            | "into_ref"
            | "map_unchecked"
            | "map_unchecked_mut"
            | "new_unchecked"
            | "set"
            | "static_mut"
            | "static_ref",
        )
        | ("Option", "as_pin_mut" | "as_pin_ref") => Some("R133"),
        ("Rc" | "Arc", "new_uninit" | "new_zeroed")
        | ("Box" | "Rc" | "Arc", "new_uninit_slice" | "new_zeroed_slice")
        | ("Weak", "into_raw" | "from_raw")
        | ("Vec", "as_ptr" | "as_mut_ptr")
        | ("String", "from_raw_parts")
        | ("Ref", "map_split")
        | ("RefMut", "filter_map")
        | ("UnsafeCell", "from_mut")
        | ("Error", "last_os_error") => Some("R209"),
        (_, "from_ptr" | "from_mut") if atomic => Some("R209"),
        _ if is_primitive(of) && MISSING_METHODS.contains(&name) => Some("R209"),
        _ => None,
    }
}

/// The library's methods that Rattle's lacks on every type that has them, and that have
/// a name which nothing else is likely to have.
const MISSING_METHODS: &[&str] = &[
    "as_array_of_cells",
    "as_chunks_unchecked",
    "byte_offset_from",
    "byte_offset_from_unsigned",
    "compare_and_swap",
    "expose_provenance",
    "get_disjoint_unchecked_mut",
    "next_if_map",
    "overflowing_div_euclid",
    "overflowing_rem_euclid",
    "sign_minus",
    "strip_circumfix",
    "subslice_range",
    "trim_left",
    "trim_left_matches",
    "trim_right",
    "trim_right_matches",
    "try_borrow_unguarded",
    "wrapping_byte_add",
    "wrapping_byte_offset",
    "wrapping_byte_sub",
    "wrapping_div_euclid",
    "wrapping_rem_euclid",
];

/// The methods of traits that Rattle doesn't take as a function if a `&str` or a slice
/// goes in or comes out.
const TEXT_METHODS: &[(&str, &str)] = &[
    ("AsMut", "as_mut"),
    ("AsRef", "as_ref"),
    ("Borrow", "borrow"),
    ("Deref", "deref"),
    ("DerefMut", "deref_mut"),
    ("ToOwned", "to_owned"),
];

/// What a file's `use` items bring in, by the name that the file gives it.
#[derive(Default)]
struct Imported {
    /// From the library, each with its path below `std`, `core` or `alloc`.
    library: HashMap<String, Vec<String>>,
    /// From anywhere else, the crate itself included.
    elsewhere: HashSet<String>,
    /// Those of them that don't come by `crate`, `self` or `super`.
    outside: HashSet<String>,
    /// Something in the file is about the library's `Pin`.
    pin: bool,
}

impl Imported {
    fn of(file: &syn::File) -> Imported {
        let mut imported = Imported::default();
        imported.visit_file(file);
        imported
    }

    fn add(&mut self, tree: &UseTree, prefix: &mut Vec<String>) {
        let (name, alias) = match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.add(&path.tree, prefix);
                prefix.pop();
                return;
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.add(tree, prefix);
                }
                return;
            }
            UseTree::Glob(_) => return,
            UseTree::Name(name) => (&name.ident, &name.ident),
            UseTree::Rename(rename) => (&rename.ident, &rename.rename),
        };
        let mut path = prefix.clone();
        // `std::ptr::{self}` is `std::ptr`.
        if name != "self" {
            path.push(name.to_string());
        }
        let alias = match alias == "self" {
            true => path.last().cloned().unwrap_or_default(),
            false => alias.to_string(),
        };
        match path.split_first() {
            Some((first, below)) if matches!(first.as_str(), "std" | "core" | "alloc") => {
                if !below.is_empty() {
                    self.library.insert(alias, below.to_vec());
                }
            }
            first => {
                let ours =
                    |(first, _): (&String, _)| matches!(first.as_str(), "crate" | "self" | "super");
                if !first.is_some_and(ours) {
                    self.outside.insert(alias.clone());
                }
                self.elsewhere.insert(alias);
            }
        }
    }
}

impl<'ast> Visit<'ast> for Imported {
    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        self.add(&node.tree, &mut Vec::new());
        visit::visit_item_use(self, node);
    }

    fn visit_ident(&mut self, name: &'ast Ident) {
        self.pin |= name == "Pin";
    }
}

/// The names of a file's free functions, and every other name that its code gives.
#[derive(Default)]
struct FreeFunctions {
    functions: HashSet<String>,
    others: HashSet<String>,
}

impl FreeFunctions {
    /// The functions whose name means nothing else in the file.
    fn of(file: &syn::File) -> HashSet<String> {
        let mut names = FreeFunctions::default();
        names.visit_file(file);
        let others = names.others;
        names.functions.retain(|name| !others.contains(name));
        names.functions
    }
}

impl<'ast> Visit<'ast> for FreeFunctions {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.functions.insert(node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
    }

    fn visit_foreign_item_fn(&mut self, node: &'ast syn::ForeignItemFn) {
        self.functions.insert(node.sig.ident.to_string());
        visit::visit_foreign_item_fn(self, node);
    }

    fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
        self.others.insert(node.ident.to_string());
        visit::visit_pat_ident(self, node);
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        self.others.insert(node.ident.to_string());
        visit::visit_item_const(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        self.others.insert(node.ident.to_string());
        visit::visit_item_static(self, node);
    }

    // A macro can bind any name that it is given.
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        bound_in(node.tokens.clone(), &mut |name| {
            self.others.insert(name);
        });
    }
}

/// Finds the names that a macro's tokens bind with a `let`.
fn bound_in(tokens: TokenStream, found: &mut dyn FnMut(String)) {
    let mut after_let = false;
    for tree in tokens {
        match tree {
            TokenTree::Ident(name) if name == "let" || name == "mut" => after_let = true,
            TokenTree::Ident(name) if std::mem::take(&mut after_let) => found(name.to_string()),
            TokenTree::Group(group) => bound_in(group.stream(), found),
            _ => after_let = false,
        }
    }
}

/// The traits of [`FINAL_METHODS`] that a file imports from another crate, as in
/// `use embedded_io::Write`.
fn foreign_names(file: &syn::File) -> HashSet<String> {
    struct Imports(HashSet<String>);

    impl<'ast> Visit<'ast> for Imports {
        fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
            let mut paths = Vec::new();
            flatten_use(&node.tree, &mut Vec::new(), &mut paths);
            for (segments, _) in paths {
                let ours = ["std", "core", "alloc", "crate", "self", "super"];
                let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
                    continue;
                };
                if segments.len() > 1
                    && !ours.contains(&first.as_str())
                    && FINAL_METHODS.iter().any(|(of, _)| of == last)
                {
                    self.0.insert(last.clone());
                }
            }
        }
    }

    let mut imports = Imports(HashSet::new());
    imports.visit_file(file);
    imports.0
}

/// The library's modules that those traits are in. A path through one names the
/// library's trait even if the crate has a trait of the same name.
const LIBRARY_MODULES: &[&str] = &[
    "std", "core", "alloc", "clone", "cmp", "fmt", "io", "iter", "hash", "ops", "borrow",
];

/// What the whole crate declares, for the rules that one file can't decide.
#[derive(Default)]
struct Declared {
    /// Each trait of the crate, and whether it has an associated type.
    traits: HashMap<String, bool>,
    /// The crate's types that dereference to `str` or a slice.
    text_derefs: Vec<String>,
    /// The names of all the crate's functions and methods. One of its own by a name that
    /// the library has too isn't the library's.
    methods: HashSet<String>,
    /// The names of the crate's own types.
    types: HashSet<String>,
    /// The traits with an impl for every closure, as in `impl<F: Fn()> Handler for F`,
    /// whose own arguments are only parameters.
    closure_impls: HashSet<String>,
    /// The crate's types that have a `?Sized` parameter.
    unsized_types: HashSet<String>,
    /// The traits that the crate implements for `&str` or `&[T]`, each with one such impl.
    reference_impls: HashMap<String, String>,
    /// For each trait of the crate, the traits that its supertraits and the bounds of its
    /// associated types name.
    parts: HashMap<String, Vec<String>>,
    /// The crate's traits that have a type parameter.
    with_params: HashSet<String>,
    /// The traits with an impl for every type, as in `impl<T> Ops for T`.
    blanket_impls: HashSet<String>,
    /// The crate's traits that have a supertrait under a `for<..>`.
    for_supertraits: HashSet<String>,
    /// The crate's functions that take an argument of a type parameter of their own:
    /// each name, with the positions of such arguments after `self`.
    open_arguments: HashMap<String, HashSet<usize>>,
}

impl Declared {
    /// Whether a bound of this trait reaches, through supertraits or the bounds of
    /// associated types, a trait with a type parameter and a blanket impl. The trait
    /// itself doesn't count: Rattle's compiler looks at what an assumed trait declares.
    fn contests(&self, name: &str) -> bool {
        let mut seen = vec![name];
        let mut position = 0;
        while let Some(current) = seen.get(position).copied() {
            for part in self.parts.get(current).into_iter().flatten() {
                if self.with_params.contains(part) && self.blanket_impls.contains(part) {
                    return true;
                }
                if !seen.contains(&part.as_str()) {
                    seen.push(part);
                }
            }
            position += 1;
        }
        false
    }
}

/// The name of each trait among some bounds.
fn bound_names<'a>(
    bounds: impl IntoIterator<Item = &'a syn::TypeParamBound>,
) -> impl Iterator<Item = String> {
    bounds.into_iter().filter_map(|bound| match bound {
        syn::TypeParamBound::Trait(bound) => bound
            .path
            .segments
            .last()
            .map(|last| last.ident.to_string()),
        _ => None,
    })
}

impl<'ast> Visit<'ast> for Declared {
    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        let has_type = node
            .items
            .iter()
            .any(|item| matches!(item, TraitItem::Type(_)));
        let name = node.ident.to_string();
        let mut parts: Vec<String> = bound_names(&node.supertraits).collect();
        for item in &node.items {
            if let TraitItem::Type(item) = item {
                parts.extend(bound_names(&item.bounds));
            }
        }
        self.parts.entry(name.clone()).or_default().extend(parts);
        if node.generics.type_params().next().is_some() {
            self.with_params.insert(name.clone());
        }
        let under_for = node.supertraits.iter().any(
            |bound| matches!(bound, syn::TypeParamBound::Trait(bound) if bound.lifetimes.is_some()),
        );
        if under_for {
            self.for_supertraits.insert(name.clone());
        }
        self.traits.insert(name, has_type);
        visit::visit_item_trait(self, node);
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        self.types.insert(node.ident.to_string());
        visit::visit_item_type(self, node);
    }

    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        self.types.insert(node.ident.to_string());
        visit::visit_item_union(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        self.types.insert(node.ident.to_string());
        if has_unsized(&node.generics) {
            self.unsized_types.insert(node.ident.to_string());
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        self.types.insert(node.ident.to_string());
        if has_unsized(&node.generics) {
            self.unsized_types.insert(node.ident.to_string());
        }
        visit::visit_item_enum(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if let Some((path, _)) = &node.trait_
            && let Some(last) = path.segments.last()
            && let syn::Type::Path(own) = &*node.self_ty
            && let Some(own) = own.path.get_ident()
            && node.generics.type_params().any(|param| param.ident == *own)
        {
            self.blanket_impls.insert(last.ident.to_string());
            let in_params = node
                .generics
                .type_params()
                .any(|param| param.ident == *own && is_closure_bound(&param.bounds));
            let in_where = node.generics.where_clause.iter().any(|clause| {
                clause.predicates.iter().any(|predicate| {
                    matches!(predicate, syn::WherePredicate::Type(predicate)
                        if matches!(&predicate.bounded_ty, syn::Type::Path(ty) if ty.path.is_ident(own))
                            && is_closure_bound(&predicate.bounds))
                })
            });
            if (in_params || in_where) && takes_only_params(last, &node.generics) {
                self.closure_impls.insert(last.ident.to_string());
            }
        }
        if let Some((path, _)) = &node.trait_
            && let Some(last) = path.segments.last()
            && let syn::Type::Reference(reference) = &*node.self_ty
            && (matches!(&*reference.elem, syn::Type::Slice(_))
                || matches!(&*reference.elem, syn::Type::Path(to) if to.path.is_ident("str")))
        {
            self.reference_impls
                .entry(last.ident.to_string())
                .or_insert_with(|| format!("impl {} for {}", shown(path), shown(&node.self_ty)));
        }
        let derefs = node
            .trait_
            .as_ref()
            .and_then(|(path, _)| path.segments.last())
            .is_some_and(|last| last.ident == "Deref");
        let to_text = node.items.iter().any(|item| match item {
            ImplItem::Type(target) if target.ident == "Target" => match &target.ty {
                syn::Type::Slice(_) => true,
                syn::Type::Path(path) => path.path.is_ident("str"),
                _ => false,
            },
            _ => false,
        });
        if derefs
            && to_text
            && let syn::Type::Path(own) = &*node.self_ty
            && let Some(last) = own.path.segments.last()
        {
            let name = last.ident.to_string();
            if !self.text_derefs.contains(&name) {
                self.text_derefs.push(name);
            }
        }
        visit::visit_item_impl(self, node);
    }

    fn visit_signature(&mut self, node: &'ast syn::Signature) {
        let name = node.ident.to_string();
        self.methods.insert(name.clone());
        let arguments = node
            .inputs
            .iter()
            .filter_map(|input| match input {
                syn::FnArg::Typed(input) => Some(&*input.ty),
                syn::FnArg::Receiver(_) => None,
            })
            .enumerate();
        for (position, ty) in arguments {
            let open = match ty {
                syn::Type::ImplTrait(_) => true,
                syn::Type::Path(of) => of
                    .path
                    .get_ident()
                    .is_some_and(|of| node.generics.type_params().any(|param| param.ident == *of)),
                _ => false,
            };
            if open {
                self.open_arguments
                    .entry(name.clone())
                    .or_default()
                    .insert(position);
            }
        }
        visit::visit_signature(self, node);
    }
}

/// A type parameter, or a `where` clause about one from further out.
struct Param {
    name: String,
    /// It is declared here, not only bound here.
    declared: bool,
    /// A bound says that it is `Any`.
    any: bool,
    /// Its bounds here are all ones that can't imply `Any`.
    plain: bool,
}

/// The library's traits that say nothing about `Any`. A trait of a crate can have `Any`
/// above it, so a parameter with any other bound is left alone.
const NOT_ANY: &[&str] = &[
    "Send",
    "Sync",
    "Sized",
    "Clone",
    "Copy",
    "Debug",
    "Display",
    "Default",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
    "Unpin",
];

fn params_of(generics: &syn::Generics) -> Vec<Param> {
    fn read(bounds: &Punctuated<syn::TypeParamBound, Token![+]>) -> (bool, bool) {
        let (mut any, mut plain) = (false, true);
        for bound in bounds {
            match bound {
                syn::TypeParamBound::Trait(bound) => {
                    let name = bound
                        .path
                        .segments
                        .last()
                        .map(|last| last.ident.to_string())
                        .unwrap_or_default();
                    any |= name == "Any";
                    plain &= NOT_ANY.contains(&name.as_str());
                }
                syn::TypeParamBound::Lifetime(_) => {}
                _ => plain = false,
            }
        }
        (any, plain)
    }

    let mut params = Vec::new();
    for param in generics.type_params() {
        let (any, plain) = read(&param.bounds);
        params.push(Param {
            name: param.ident.to_string(),
            declared: true,
            any,
            plain,
        });
    }
    let predicates = generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates);
    for predicate in predicates {
        if let syn::WherePredicate::Type(predicate) = predicate
            && let syn::Type::Path(subject) = &predicate.bounded_ty
            && let Some(name) = subject.path.get_ident()
        {
            let (any, plain) = read(&predicate.bounds);
            params.push(Param {
                name: name.to_string(),
                declared: false,
                any,
                plain,
            });
        }
    }
    params
}

/// Whether a bound is `?Sized`.
fn is_maybe_sized(bound: &syn::TypeParamBound) -> bool {
    matches!(bound, syn::TypeParamBound::Trait(bound)
        if bound.maybe.is_some() && bound.path.is_ident("Sized"))
}

/// Whether an item has a `?Sized` type parameter.
fn has_unsized(generics: &syn::Generics) -> bool {
    let in_where = generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates)
        .any(|predicate| match predicate {
            syn::WherePredicate::Type(predicate) => predicate.bounds.iter().any(is_maybe_sized),
            _ => false,
        });
    in_where
        || generics
            .type_params()
            .any(|param| param.bounds.iter().any(is_maybe_sized))
}

/// The `?Sized` type parameters of a function that a `&str` can't stand in for, each with
/// the reason. Rattle takes one only where the function just borrows the parameter, and
/// bounds it by library traits alone.
fn unsized_and_used(signature: &syn::Signature, declared: &Declared) -> Vec<(Ident, String)> {
    let generics = &signature.generics;
    let names = |code: &dyn Fn(&mut Named), name: &str| {
        let mut named = Named(Vec::new());
        code(&mut named);
        named.0.iter().any(|one| one == name)
    };

    // Each bound, with what it is on: as text, and as a name if it is just a name.
    let mut bounds: Vec<(String, Option<String>, &syn::TypeParamBound)> = Vec::new();
    for param in generics.type_params() {
        let name = param.ident.to_string();
        for bound in &param.bounds {
            bounds.push((name.clone(), Some(name.clone()), bound));
        }
    }
    let predicates = generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates);
    for predicate in predicates {
        if let syn::WherePredicate::Type(predicate) = predicate {
            let name = match &predicate.bounded_ty {
                syn::Type::Path(subject) => subject.path.get_ident().map(Ident::to_string),
                _ => None,
            };
            for bound in &predicate.bounds {
                bounds.push((shown(&predicate.bounded_ty), name.clone(), bound));
            }
        }
    }

    let mut found = Vec::new();
    for param in generics.type_params() {
        let name = param.ident.to_string();
        let own = |subject: &Option<String>| subject.as_deref() == Some(name.as_str());
        if !bounds
            .iter()
            .any(|(_, subject, bound)| own(subject) && is_maybe_sized(bound))
        {
            continue;
        }
        // A bound on something else that names it.
        let other = bounds.iter().find(|(_, subject, bound)| {
            !own(subject) && names(&|named| named.visit_type_param_bound(bound), &name)
        });
        // A bound of its own that is a trait of this crate.
        let local = bounds.iter().find_map(|(_, subject, bound)| match bound {
            syn::TypeParamBound::Trait(bound) if own(subject) => bound
                .path
                .get_ident()
                .map(Ident::to_string)
                .filter(|one| declared.traits.contains_key(one)),
            _ => None,
        });
        // An argument that isn't just `&Q`, or the result.
        let held = signature.inputs.iter().find_map(|input| {
            let syn::FnArg::Typed(input) = input else {
                return None;
            };
            let borrowed = matches!(&*input.ty, syn::Type::Reference(reference)
                if matches!(&*reference.elem, syn::Type::Path(to) if to.path.is_ident(&name)));
            (!borrowed && names(&|named| named.visit_type(&input.ty), &name))
                .then(|| format!("which is in `{}`", shown(&input.ty)))
        });
        let returned = match &signature.output {
            syn::ReturnType::Type(_, output) if names(&|named| named.visit_type(output), &name) => {
                Some(format!("which is in the result, `{}`", shown(&**output)))
            }
            _ => None,
        };
        let why = if let Some((subject, _, bound)) = other {
            Some(format!("which `{subject}: {}` names", shown(*bound)))
        } else if let Some(local) = local {
            Some(format!("bounded by this crate's `{local}`"))
        } else {
            held.or(returned)
        };
        if let Some(why) = why {
            found.push((param.ident.clone(), why));
        }
    }
    found
}

/// Which of `OsStr`, `Path`, `CStr` and `Flatten` a file imports from the library.
fn std_names(file: &syn::File) -> HashSet<String> {
    struct Imports(HashSet<String>);

    impl<'ast> Visit<'ast> for Imports {
        fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
            let mut paths = Vec::new();
            flatten_use(&node.tree, &mut Vec::new(), &mut paths);
            for (segments, _) in paths {
                let count = segments.len();
                if count < 2 || !matches!(segments[0].as_str(), "std" | "core" | "alloc") {
                    continue;
                }
                let names: &[&str] =
                    match (segments[count - 2].as_str(), segments[count - 1].as_str()) {
                        ("ffi", "*") => &["OsStr", "CStr"],
                        ("path", "*") => &["Path"],
                        ("iter", "*") => &["Flatten"],
                        (_, "OsStr") => &["OsStr"],
                        (_, "Path") => &["Path"],
                        (_, "CStr") => &["CStr"],
                        (_, "Flatten") => &["Flatten"],
                        _ => &[],
                    };
                self.0.extend(names.iter().map(|name| name.to_string()));
            }
        }
    }

    let mut imports = Imports(HashSet::new());
    imports.visit_file(file);
    imports.0
}

fn is_arch(segments: &[String]) -> bool {
    segments.len() >= 2 && matches!(segments[0].as_str(), "std" | "core") && segments[1] == "arch"
}

fn has_pair(segments: &[String], first: &str, second: &str) -> bool {
    segments
        .windows(2)
        .any(|pair| pair[0] == first && pair[1] == second)
}

fn has_ident(tokens: TokenStream, name: &str) -> bool {
    tokens.into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => has_ident(group.stream(), name),
        _ => false,
    })
}

fn flatten_use(tree: &UseTree, prefix: &mut Vec<String>, paths: &mut Vec<(Vec<String>, Span)>) {
    let mut push = |last: String, span: Span, prefix: &Vec<String>| {
        let mut full = prefix.clone();
        full.push(last);
        paths.push((full, span));
    };
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            flatten_use(&path.tree, prefix, paths);
            prefix.pop();
        }
        UseTree::Name(name) => push(name.ident.to_string(), name.ident.span(), prefix),
        UseTree::Rename(rename) => push(rename.ident.to_string(), rename.ident.span(), prefix),
        UseTree::Glob(glob) => push("*".to_string(), glob.star_token.span(), prefix),
        UseTree::Group(group) => {
            for tree in &group.items {
                flatten_use(tree, prefix, paths);
            }
        }
    }
}

/// Which of `HashMap` and `HashSet` a file imports from `std::collections`.
fn std_hashes(file: &syn::File) -> HashSet<String> {
    struct Imports(HashSet<String>);

    impl<'ast> Visit<'ast> for Imports {
        fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
            let mut paths = Vec::new();
            flatten_use(&node.tree, &mut Vec::new(), &mut paths);
            for (segments, _) in paths {
                if !segments.iter().any(|segment| segment == "collections") {
                    continue;
                }
                match segments.last().map(String::as_str) {
                    Some("*") => self
                        .0
                        .extend(["HashMap".to_string(), "HashSet".to_string()]),
                    Some(name @ ("HashMap" | "HashSet")) => {
                        self.0.insert(name.to_string());
                    }
                    _ => {}
                }
            }
        }
    }

    let mut imports = Imports(HashSet::new());
    imports.visit_file(file);
    imports.0
}

/// Whether an initializer calls a function. A constructor such as `Some(1)`
/// or `Point(0, 0)` looks like a call, so only lowercase names count.
struct Calls(bool);

impl<'ast> Visit<'ast> for Calls {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let Expr::Path(function) = &*node.func
            && let Some(last) = function.path.segments.last()
        {
            let name = last.ident.to_string();
            if name.starts_with(|first: char| first.is_lowercase() || first == '_') {
                self.0 = true;
            }
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        self.0 = true;
        visit::visit_expr_method_call(self, node);
    }

    // An item inside the initializer, as in `const _: () = { impl .. };`, isn't run for it.
    fn visit_item(&mut self, _: &'ast Item) {}
}

impl<'ast> Visit<'ast> for Checker<'_> {
    fn visit_file(&mut self, file: &'ast syn::File) {
        for attr in flatten(&file.attrs) {
            if let Meta::List(list) = &attr.meta
                && list.path.is_ident("feature")
            {
                let message = format!("`#![feature({})]`", cfg::tidy(&list.tokens.to_string()));
                self.report_when("R601", message, list.path.span(), attr.when.as_ref());
            }
            if attr.meta.path().is_ident("no_std") {
                self.report_when("R603", "`#![no_std]`", attr.meta.span(), attr.when.as_ref());
            }
        }
        visit::visit_file(self, file);
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if !self.enter(item_attrs(item)) {
            return;
        }
        self.item(item);
        let (generics, function) = match item {
            Item::Fn(node) => (
                Some(&node.sig.generics),
                Some((&node.sig, Some(&*node.block))),
            ),
            Item::Impl(node) => (Some(&node.generics), None),
            Item::Trait(node) => (Some(&node.generics), None),
            _ => (None, None),
        };
        if let Item::Mod(node) = item
            && let Some((_, items)) = &node.content
        {
            self.modules.push(Module::of(items));
        }
        let in_static = std::mem::replace(&mut self.in_static, matches!(item, Item::Static(_)));
        self.inside(generics, function, Some(item), |checker| {
            visit::visit_item(checker, item)
        });
        self.in_static = in_static;
        if matches!(item, Item::Mod(node) if node.content.is_some()) {
            self.modules.pop();
        }
        self.leave();
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        let attrs: &[Attribute] = match item {
            ImplItem::Const(node) => &node.attrs,
            ImplItem::Fn(node) => &node.attrs,
            ImplItem::Type(node) => &node.attrs,
            ImplItem::Macro(node) => &node.attrs,
            _ => &[],
        };
        if !self.enter(attrs) {
            return;
        }
        match item {
            ImplItem::Fn(node) => self.function(&node.attrs, &node.sig),
            ImplItem::Const(node) => {
                self.initializer("const", &node.ident, &node.expr);
                if !self.dependent_const(&node.ident, &node.ty, Some(&node.expr)) {
                    self.constant_with_pointer(&node.ident, &node.ty);
                }
            }
            _ => {}
        }
        let function = match item {
            ImplItem::Fn(node) => Some((&node.sig, Some(&node.block))),
            _ => None,
        };
        let generics = function.map(|(signature, _)| &signature.generics);
        self.inside(generics, function, None, |checker| {
            visit::visit_impl_item(checker, item)
        });
        self.leave();
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        let attrs: &[Attribute] = match item {
            TraitItem::Const(node) => &node.attrs,
            TraitItem::Fn(node) => &node.attrs,
            TraitItem::Type(node) => &node.attrs,
            TraitItem::Macro(node) => &node.attrs,
            _ => &[],
        };
        if !self.enter(attrs) {
            return;
        }
        if let TraitItem::Const(node) = item {
            let value = node.default.as_ref().map(|(_, value)| value);
            self.dependent_const(&node.ident, &node.ty, value);
        }
        let function = match item {
            TraitItem::Fn(node) => Some((&node.sig, node.default.as_ref())),
            _ => None,
        };
        let generics = function.map(|(signature, _)| &signature.generics);
        self.inside(generics, function, None, |checker| {
            visit::visit_trait_item(checker, item)
        });
        self.leave();
    }

    fn visit_foreign_item(&mut self, item: &'ast ForeignItem) {
        let attrs: &[Attribute] = match item {
            ForeignItem::Fn(node) => &node.attrs,
            ForeignItem::Static(node) => &node.attrs,
            ForeignItem::Type(node) => &node.attrs,
            ForeignItem::Macro(node) => &node.attrs,
            _ => &[],
        };
        if !self.enter(attrs) {
            return;
        }
        visit::visit_foreign_item(self, item);
        self.leave();
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if !self.enter(&arm.attrs) {
            return;
        }
        visit::visit_arm(self, arm);
        self.leave();
    }

    fn visit_expr_unsafe(&mut self, node: &'ast syn::ExprUnsafe) {
        if !only_casts_float(&node.block) {
            self.report("R401", "`unsafe` block", node.unsafe_token.span());
        }
        self.unsafe_blocks += 1;
        visit::visit_expr_unsafe(self, node);
        self.unsafe_blocks -= 1;
    }

    fn visit_expr_const(&mut self, node: &'ast syn::ExprConst) {
        // Type parameters only: that is what Rattle's documentation and the cases show.
        let names: Vec<String> = self
            .params
            .iter()
            .flatten()
            .filter(|param| param.declared)
            .map(|param| param.name.clone())
            .collect();
        if mentions(node.block.to_token_stream(), &names, SelfCounts::No) {
            self.report(
                "R125",
                "`const { .. }` that names a parameter",
                node.const_token.span(),
            );
        }
        visit::visit_expr_const(self, node);
    }

    fn visit_expr_repeat(&mut self, node: &'ast syn::ExprRepeat) {
        self.repeat(node);
        visit::visit_expr_repeat(self, node);
    }

    fn visit_expr_raw_addr(&mut self, node: &'ast syn::ExprRawAddr) {
        let mutable = matches!(node.mutability, syn::PointerMutability::Mut(_));
        self.raw_borrow(&node.expr, mutable, &shown(node), node.and_token.span());
        visit::visit_expr_raw_addr(self, node);
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        for input in &node.inputs {
            if let syn::Pat::Type(input) = input {
                self.wide_arguments(&input.ty, true);
            }
        }
        visit::visit_expr_closure(self, node);
    }

    fn visit_type_path(&mut self, node: &'ast syn::TypePath) {
        if self.through_text(node.qself.as_ref(), &node.path, 0) {
            self.report("R135", format!("`{}`", shown(node)), node.span());
        }
        visit::visit_type_path(self, node);
    }

    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        if self.through_text(node.qself.as_ref(), &node.path, 1) {
            self.report("R135", format!("`{}`", shown(node)), node.span());
        }
        visit::visit_expr_path(self, node);
    }

    fn visit_const_param(&mut self, node: &'ast syn::ConstParam) {
        if matches!(&node.ty, syn::Type::Path(ty) if ty.path.is_ident("u128") || ty.path.is_ident("i128"))
        {
            let message = format!("`const {}: {}`", node.ident, shown(&node.ty));
            self.report("R136", message, node.ident.span());
        }
        visit::visit_const_param(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        self.functions_given(&node.args);
        self.try_from_call(node);
        self.trait_loop_by_call(node);
        // `Box::leak(list.into_boxed_slice())`: the argument says what the `Box` holds.
        if let Expr::Path(callee) = peeled(&node.func)
            && let [.., of, last] = &callee.path.segments.iter().collect::<Vec<_>>()[..]
            && of.ident == "Box"
            && (last.ident == "leak" || last.ident == "into_raw" || last.ident == "into_pin")
            && let Some(Expr::MethodCall(argument)) = node.args.first().map(peeled)
            && (argument.method == "into_boxed_slice" || argument.method == "into_boxed_str")
        {
            self.report(
                "R209",
                format!("`Box::{}(.. .{}())`", last.ident, argument.method),
                callee.path.span(),
            );
        }
        // `F::cast(0.5)` and `<F as Cast>::cast(0.5)`, where `F` is a parameter or an
        // open `Self`. The type of any other callee isn't known here.
        if let Expr::Path(callee) = peeled(&node.func)
            && let Some(last) = callee.path.segments.last()
            && last.arguments.is_empty()
        {
            let first = match &callee.qself {
                Some(qself) => match &*qself.ty {
                    syn::Type::Path(of) => of.path.get_ident().cloned(),
                    _ => None,
                },
                None if callee.path.segments.len() > 1 => {
                    Some(callee.path.segments[0].ident.clone())
                }
                None => None,
            };
            let through_param = first.is_some_and(|first| match first.to_string().as_str() {
                "Self" => self.open_self(),
                name => self.is_param(name),
            });
            if through_param {
                self.open_numbers(shown(&node.func), &last.ident, &node.args);
            }
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_cast(&mut self, node: &'ast syn::ExprCast) {
        let from = peeled(&node.expr);
        let to_pointer = matches!(&*node.ty, syn::Type::Ptr(_));
        let to_number = matches!(&*node.ty, syn::Type::Path(ty)
            if ty.path.get_ident().is_some_and(|ty| ty != "str" && is_primitive(&ty.to_string())));
        let through_type =
            matches!(from, Expr::Cast(first) if matches!(&*first.ty, syn::Type::FnPtr(_)));
        let function = through_type || self.names_function(from) || self.holds_function(from);
        if (to_pointer || to_number) && function {
            self.report("R130", format!("`{}`", shown(node)), node.as_token.span());
        }
        if to_pointer {
            self.cast_to_pointer(node);
        }
        if to_pointer
            && let Expr::Call(call) = from
            && let Expr::Path(callee) = peeled(&call.func)
            && let Some(last) = callee.path.segments.last()
            && (last.ident == "null" || last.ident == "null_mut")
            && last.arguments.is_none()
            && !self.declared.methods.contains(&last.ident.to_string())
        {
            self.report("R131", format!("`{}`", shown(node)), node.as_token.span());
        }
        visit::visit_expr_cast(self, node);
    }

    fn visit_type_ptr(&mut self, node: &'ast syn::TypePtr) {
        if self.sizeless(&node.elem).is_some() {
            self.report("R128", format!("`{}`", shown(node)), node.span());
        }
        visit::visit_type_ptr(self, node);
    }

    fn visit_type_reference(&mut self, node: &'ast syn::TypeReference) {
        let refused = match self.sizeless(&node.elem) {
            Some(Sizeless::Slice | Sizeless::Dyn) => false,
            Some(_) => true,
            None => self.is_lock_of_dyn(&node.elem),
        };
        if node.mutability.is_some() && refused {
            self.report("R128", format!("`{}`", shown(node)), node.span());
        }
        visit::visit_type_reference(self, node);
    }

    fn visit_type_fn_ptr(&mut self, node: &'ast syn::TypeFnPtr) {
        if let Some(abi) = &node.abi {
            self.abi(abi, " fn(..)");
        }
        visit::visit_type_fn_ptr(self, node);
    }

    fn visit_predicate_type(&mut self, node: &'ast syn::PredicateType) {
        if node.lifetimes.is_some() {
            for bound in &node.bounds {
                if let syn::TypeParamBound::Trait(bound) = bound
                    && let Some(last) = bound.path.segments.last()
                    && self
                        .declared
                        .for_supertraits
                        .contains(&last.ident.to_string())
                {
                    self.report(
                        "R407",
                        format!(
                            "`for<..> {}: {}`",
                            shown(&node.bounded_ty),
                            shown(&bound.path)
                        ),
                        bound.path.span(),
                    );
                }
            }
        }
        visit::visit_predicate_type(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if node.turbofish.is_none()
            && matches!(peeled(&node.receiver), Expr::Path(receiver) if receiver.path.is_ident("self"))
            && self.open_self()
        {
            self.open_numbers(format!("self.{name}"), &node.method, &node.args);
        }
        self.functions_given(&node.args);
        self.trait_loop_by_method(node);
        match name.as_str() {
            "wait_timeout" | "wait_timeout_while" | "wait_timeout_ms" => {
                self.report(
                    "R203",
                    format!("`.{name}(..)`, if this is a `Condvar`"),
                    node.method.span(),
                );
            }
            // A method of the crate's own by one of these names isn't the library's.
            _ if self.declared.methods.contains(&name) => {}
            "read_volatile" | "write_volatile" => {
                self.report("R114", format!("`.{name}(..)`"), node.method.span());
            }
            "get_unchecked_mut" | "as_pin_mut" | "as_pin_ref"
                if self.imported.pin && node.args.is_empty() =>
            {
                self.report("R133", format!("`.{name}()`"), node.method.span());
            }
            "map_unchecked" | "map_unchecked_mut" if self.imported.pin => {
                self.report("R133", format!("`.{name}(..)`"), node.method.span());
            }
            _ if MISSING_METHODS.contains(&name.as_str()) => {
                self.report("R209", format!("`.{name}(..)`"), node.method.span());
            }
            // With no `::<T>` it is rarely the library's, whose result nothing else says.
            "downcast" if node.turbofish.is_some() => {
                let to = node.turbofish.as_ref().map(shown).unwrap_or_default();
                self.report("R405", format!("`.downcast{to}()`"), node.method.span());
            }
            "spare_capacity_mut" => {
                self.report("R405", "`.spare_capacity_mut()`", node.method.span());
            }
            "into_boxed_os_str" => {
                self.report("R207", "`.into_boxed_os_str()`", node.method.span());
            }
            "as_deref" | "as_deref_mut" if !self.declared.text_derefs.is_empty() => {
                let types = self.declared.text_derefs.join("` or `");
                self.report(
                    "R607",
                    format!("`.{name}()`, if this is an `Option` of `{types}`"),
                    node.method.span(),
                );
            }
            _ => {}
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_trait_bound(&mut self, node: &'ast syn::TraitBound) {
        if let Some(last) = node.path.segments.last() {
            let name = last.ident.to_string();
            // Only the language's own traits are written with parentheses.
            if matches!(name.as_str(), "AsyncFn" | "AsyncFnMut" | "AsyncFnOnce")
                && matches!(last.arguments, syn::PathArguments::Parenthesized(_))
                && node.path.segments.len() == 1
            {
                let message = format!("`{}` in a bound", shown(&node.path));
                self.report("R208", message, node.path.span());
            }
            for (argument, kind) in self.sizeless_arguments(last) {
                if bound_refuses(&name, kind) {
                    self.report(
                        "R119",
                        format!("`{}` in a bound", shown(&node.path)),
                        argument.span(),
                    );
                }
            }
        }
        visit::visit_trait_bound(self, node);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.path(path);
        visit::visit_path(self, path);
    }

    fn visit_ident(&mut self, name: &'ast Ident) {
        self.raw_name(name, false);
    }

    // A lifetime or a label. Its name isn't visited again as a plain one.
    fn visit_lifetime(&mut self, lifetime: &'ast syn::Lifetime) {
        self.raw_name(&lifetime.ident, true);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let name = node
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string())
            .unwrap_or_default();
        // How many tests such a call makes doesn't matter, but that it makes one does.
        if self.facts.makes_tests(&name) {
            self.tests += 1;
        }
        self.macro_call(&name, node.path.span(), &node.tokens, false);
        let path: Vec<String> = node
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        if let Some(rule) = self
            .in_library(&path)
            .and_then(|below| missing_name(&below))
        {
            self.report(rule, format!("`{}!`", path.join("::")), node.path.span());
        }
        if name == "macro_rules" {
            return self.tokens(node.tokens.clone());
        }
        // Most macros take expressions, so read them as code where that works.
        let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
        if let Ok(arguments) = node.parse_body_with(parser) {
            for argument in &arguments {
                self.visit_expr(argument);
            }
            return;
        }
        // A macro of the crate's own may take whole items, as in `cfg_digit!(impl .. {})`.
        // The library's that do, such as `thread_local!`, give them another meaning.
        let items = |input: syn::parse::ParseStream| {
            let mut items = Vec::new();
            while !input.is_empty() {
                items.push(input.parse::<Item>()?);
            }
            Ok(items)
        };
        match node.parse_body_with(items) {
            Ok(items) if self.macros.contains(&name) => {
                for item in &items {
                    self.visit_item(item);
                }
            }
            _ => self.tokens(node.tokens.clone()),
        }
    }

    // An attribute's path isn't code, so nothing in it is checked as a path.
    fn visit_attribute(&mut self, _: &'ast Attribute) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks a piece of source as if it were a crate's `src/lib.rs`.
    fn check(source: &str) -> (Vec<Finding>, usize) {
        let file = syn::parse_file(source).expect("the test's source parses");
        let macros: HashSet<String> = file
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Macro(item) => item.ident.as_ref().map(Ident::to_string),
                _ => None,
            })
            .collect();
        let mut declared = Declared::default();
        declared.visit_file(&file);
        let mut facts = Facts::default();
        facts.visit_file(&file);
        let mut checker = Checker::new("src/lib.rs", &file, &macros, &declared, &facts);
        checker.visit_file(&file);
        (checker.findings, checker.erased)
    }

    /// The rules that a piece of source sets off, in order.
    fn rules(source: &str) -> Vec<&'static str> {
        check(source).0.iter().map(|finding| finding.rule).collect()
    }

    #[test]
    fn language_blockers() {
        assert_eq!(rules("static mut COUNT: u32 = 0;"), ["R101"]);
        assert_eq!(rules("union Bits { int: u32, float: f32 }"), ["R102"]);
        assert_eq!(
            rules("#[repr(C, packed)] struct Header { tag: u8, size: u32 }"),
            ["R103"]
        );
        assert_eq!(rules("#[repr(C)] enum Kind { A, B }"), ["R104"]);
        assert_eq!(rules("#[repr(C)] struct Fine { a: u8 }"), [""; 0]);
        assert_eq!(rules("#[repr(u8)] enum Fine { A, B }"), [""; 0]);
        assert_eq!(
            rules("fn f() { unsafe { core::arch::asm!(\"nop\") } }"),
            ["R401", "R105"]
        );
        assert_eq!(rules("use std::arch::x86_64::*;"), ["R106"]);
        assert_eq!(rules("use std::arch::asm;"), ["R105"]);
        assert_eq!(
            rules("use core::arch::{global_asm, x86_64::_mm_pause};"),
            ["R105", "R106"]
        );
        assert_eq!(
            rules("const DATA: &[u8] = include_bytes!(\"data.bin\");"),
            ["R107"]
        );
    }

    #[test]
    fn raw_names() {
        let none: [&str; 0] = [];
        assert_eq!(
            rules("fn f(r#type: u8, r#gen: u8) -> u8 { r#type + r#gen }"),
            none
        );
        assert_eq!(rules("fn f(r#foo: u8) -> u8 { r#foo }"), ["R117", "R117"]);
        assert_eq!(
            rules("fn f(r#ensures: u8, r#union: u8) {}"),
            ["R117", "R117"]
        );
        assert_eq!(
            rules("struct S { r#name: u8 } mod r#inner {}"),
            ["R117", "R117"]
        );
        // A lifetime or a label takes no `r#` at all, even before a keyword.
        assert_eq!(
            rules("fn f<'r#type>(x: &'r#type u8) -> &'r#type u8 { x }"),
            ["R117", "R117", "R117"]
        );
        assert_eq!(
            rules("fn f() { 'r#out: loop { break 'r#out; } }"),
            ["R117", "R117"]
        );
        // Inside a macro's rules, where the code is only tokens.
        assert_eq!(
            rules("macro_rules! m { () => { let r#foo = 1; let r#type = 2; }; }"),
            ["R117"]
        );
        let (found, _) = check("fn f(r#foo: u8) {}");
        assert_eq!(found[0].message, "`r#foo`");
        assert_eq!((found[0].line, found[0].column), (Some(1), Some(6)));
    }

    #[test]
    fn procedural_macros() {
        assert_eq!(
            rules("#[derive(Debug, Clone, Serialize)] struct S;"),
            ["R108"]
        );
        assert_eq!(
            rules("#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)] struct S;"),
            [""; 0]
        );
        // A helper attribute belongs to its derive, and isn't a macro of its own.
        assert_eq!(
            rules("#[derive(serde::Deserialize)] #[serde(rename_all = \"snake_case\")] struct S;"),
            ["R108"]
        );
        assert_eq!(rules("#[tokio::main] async fn main() {}"), ["R109"]);
        assert_eq!(
            rules("#[inline] #[must_use] #[rustfmt::skip] fn f() -> u8 { 1 }"),
            [""; 0]
        );
        assert_eq!(
            rules("#[unsafe(no_mangle)] pub extern \"C\" fn init() {}"),
            ["R403"]
        );
    }

    #[test]
    fn conditions_are_carried() {
        let (findings, erased) = check(
            "#[cfg_attr(feature = \"serde\", derive(Serialize))] struct S;\n\
             #[cfg(windows)] static mut HANDLE: usize = 0;\n\
             #[cfg(test)] mod tests { static mut SEEN: bool = false; }",
        );
        assert_eq!(erased, 1);
        let [derive, test_static] = &findings[..] else {
            panic!("{findings:?}")
        };
        assert_eq!(derive.rule, "R108");
        assert_eq!(derive.when.as_deref(), Some("feature = \"serde\""));
        assert!(!derive.blocks());
        assert_eq!(test_static.rule, "R101");
        assert!(test_static.test_only && !test_static.blocks());
    }

    #[test]
    fn foreign_code() {
        assert_eq!(
            rules("extern \"C\" { fn strlen(text: *const u8) -> usize; }"),
            ["R402"]
        );
        assert_eq!(
            rules("#[link(name = \"z\")] extern \"C\" { static VERSION: u32; }"),
            ["R112", "R111", "R402"]
        );
        // Each is reported where Rattle's own error is: the attribute, and the block.
        let found =
            check("#[link(name = \"z\")]\nextern \"C\" {\n    fn zlibVersion() -> *const u8;\n}").0;
        let lines: Vec<_> = found.iter().map(|one| (one.rule, one.line)).collect();
        assert_eq!(lines, [("R112", Some(1)), ("R402", Some(2))]);
        assert_eq!(
            rules("extern \"system\" { fn GetTickCount() -> u32; }"),
            ["R110", "R402"]
        );
    }

    #[test]
    fn library_gaps_and_behavior() {
        assert_eq!(rules("use std::process::Command;"), ["R201"]);
        // clap's builder has the same name, so a bare `Command` says nothing.
        assert_eq!(
            rules("fn f() { let app = Command::new(\"app\"); }"),
            [""; 0]
        );
        assert_eq!(
            rules("fn f() { std::env::set_var(\"A\", \"1\"); }"),
            ["R202"]
        );
        assert_eq!(
            rules(
                "use std::collections::HashMap; fn f() { let map: HashMap<u8, u8> = HashMap::new(); }"
            ),
            ["R302"]
        );
        assert_eq!(
            rules("fn f() { let set = std::collections::HashSet::<u8>::new(); }"),
            ["R302"]
        );
        // hashbrown's map has the same name, and isn't the one that the rule is about.
        assert_eq!(
            rules("use hashbrown::HashMap; fn f() { let map: HashMap<u8, u8> = HashMap::new(); }"),
            [""; 0]
        );
        assert_eq!(
            rules("fn f() { let _ = std::panic::catch_unwind(|| ()); }"),
            ["R301"]
        );
        assert_eq!(
            rules("fn f(pair: &Condvar, guard: G) { pair.wait_timeout(guard, LIMIT); }"),
            ["R203"]
        );
    }

    #[test]
    fn iterators() {
        let source = "impl Iterator for Counter { type Item = u8;
            fn next(&mut self) -> Option<u8> { None }
            fn size_hint(&self) -> (usize, Option<usize>) { (0, None) }
            fn fold<B, F>(self, init: B, f: F) -> B { init }
            fn nth(&mut self, n: usize) -> Option<u8> { None } }";
        assert_eq!(rules(source), ["R115", "R404"]);
    }

    #[test]
    fn overrides_of_final_methods() {
        let clone = "impl Clone for Big { fn clone(&self) -> Self { Big(self.0.clone()) }
            fn clone_from(&mut self, other: &Self) { self.0.clone_from(&other.0); } }";
        let (findings, _) = check(clone);
        let found: Vec<_> = findings
            .iter()
            .map(|one| (one.rule, &*one.message))
            .collect();
        assert_eq!(found, [("R115", "`fn clone_from` in an `impl Clone`")]);
        assert_eq!(
            rules(
                "impl PartialEq for Id { fn eq(&self, o: &Self) -> bool { true } fn ne(&self, o: &Self) -> bool { false } }"
            ),
            ["R115"]
        );
        assert_eq!(
            rules(
                "impl PartialOrd for Id { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { None } fn lt(&self, o: &Self) -> bool { false } }"
            ),
            ["R115"]
        );
        assert_eq!(
            rules(
                "impl Ord for Id { fn cmp(&self, o: &Self) -> Ordering { EQ } fn max(self, o: Self) -> Self { self } fn clamp(self, a: Self, b: Self) -> Self { self } }"
            ),
            ["R115", "R115"]
        );
        assert_eq!(
            rules(
                "impl std::fmt::Write for Sink { fn write_str(&mut self, s: &str) -> Result { Ok(()) } fn write_fmt(&mut self, a: Arguments<'_>) -> Result { Ok(()) } }"
            ),
            ["R115"]
        );
        // What an impl may write: the required methods, and the provided ones that aren't final.
        assert_eq!(
            rules("impl PartialEq for Id { fn eq(&self, o: &Self) -> bool { true } }"),
            [""; 0]
        );
        assert_eq!(
            rules(
                "impl io::Write for Sink { fn write(&mut self, b: &[u8]) -> io::Result<usize> { Ok(0) } fn flush(&mut self) -> io::Result<()> { Ok(()) } fn write_all(&mut self, b: &[u8]) -> io::Result<()> { Ok(()) } }"
            ),
            [""; 0]
        );
        assert_eq!(
            rules("impl Big { fn clone_from(&mut self, other: &Self) {} }"),
            [""; 0]
        );
        // A trait of the crate's own by the same name, unless the path is the library's.
        let own = "trait Write { fn write_fmt(&mut self, text: &str); }";
        assert_eq!(
            rules(&format!(
                "{own} impl Write for Sink {{ fn write_fmt(&mut self, text: &str) {{}} }}"
            )),
            [""; 0]
        );
        assert_eq!(
            rules(&format!(
                "{own} impl fmt::Write for Sink {{ fn write_fmt(&mut self, a: Arguments<'_>) -> Result {{ Ok(()) }} }}"
            )),
            ["R115"]
        );
        // Another crate's trait by such a name, by its path or by the file's import.
        let other = "impl Write for Sink { fn write_fmt(&mut self, a: Arguments<'_>) -> Result { Ok(()) } }";
        assert_eq!(rules(&format!("use embedded_io::Write; {other}")), [""; 0]);
        assert_eq!(
            rules(&other.replace("impl Write", "impl embedded_io::Write")),
            [""; 0]
        );
        assert_eq!(rules(&format!("use std::fmt::Write; {other}")), ["R115"]);
        assert_eq!(
            rules(&format!("use core::fmt::{{self, Write}}; {other}")),
            ["R115"]
        );
    }

    #[test]
    fn constants_that_depend_on_a_parameter() {
        let refused = [
            "impl<T: Zero> Zero for Wrap<T> { const ZERO: Self = Wrap(T::ZERO); }",
            "impl<T: Width> Width for Wrap<T> { const N: usize = T::N + 1; }",
            "impl<const N: usize> Buf<N> { pub const MASK: usize = N - 1; }",
            "impl<T> Wrap<T> { pub const NONE: Option<T> = None; }",
            "impl<T> Tagged<T> { pub const BASE: Self = Tagged { tag: 0, of: PhantomData }; }",
            "trait Width { const N: usize; const DOUBLE: usize = Self::N * 2; }",
            "trait Width { const N: usize; const SAME: usize = Self::N; }",
            "fn slot<T>() -> MaybeUninit<T> { const { MaybeUninit::<T>::uninit() } }",
        ];
        for source in refused {
            assert_eq!(rules(source), ["R125"], "{source}");
        }
        let taken = [
            // A value that only forwards a parameter's constant, or a const parameter.
            "impl<T: Width> Width for Wrap<T> { const N: usize = T::N; }",
            "impl<const N: usize> Buf<N> { pub const LEN: usize = N; }",
            "impl<T: Zero> Wrap<T> { pub const INNER: T = T::ZERO; }",
            // Nothing of a parameter's.
            "impl<T> Wrap<T> { pub const LIMIT: usize = 16; }",
            "impl<T> Pair<T> { pub const TAG: u8 = 7; pub const NEXT: u8 = Self::TAG + 1; }",
            "impl<'a> View<'a> { pub const LIMIT: usize = 4 * 2; }",
            "impl<T: Width> Width for u8 { const N: usize = 1; }",
            "impl Zero for u32 { const ZERO: Self = 0; }",
            "trait Width { const N: usize = 8; }",
            "trait Width { const N: usize; }",
            "fn pick<T>(items: &[T]) -> Option<&T> { const AT: usize = 4; items.get(const { 2 + 2 }) }",
        ];
        for source in taken {
            assert_eq!(rules(source), [""; 0], "{source}");
        }
        // A call in the value also needs the setting that runs constants.
        assert_eq!(
            rules("impl<T> Wrap<T> { pub const SIZE: usize = core::mem::size_of::<T>(); }"),
            ["R503", "R125"]
        );
        let (findings, _) = check(refused[0]);
        assert_eq!(findings[0].message, "`const ZERO` in a generic impl");
        let (findings, _) = check(refused[5]);
        assert_eq!(
            findings[0].message,
            "`const DOUBLE` with a default in a trait"
        );
    }

    #[test]
    fn associated_types_with_no_size() {
        let (findings, _) = check("impl FromBytes for Big { type Bytes = [u8]; }");
        let found: Vec<_> = findings
            .iter()
            .map(|one| (one.rule, &*one.message))
            .collect();
        assert_eq!(found, [("R126", "`type Bytes = [u8]` for `Big`")]);
        assert_eq!(
            rules("impl FromText for Name { type Text = str; }"),
            ["R126"]
        );
        assert_eq!(
            rules("impl Shown for Name { type As = dyn Debug; }"),
            ["R126"]
        );
        assert_eq!(
            rules(
                "impl Index<usize> for Names { type Output = str; fn index(&self, at: usize) -> &str { &self.0[at] } }"
            ),
            ["R126"]
        );
        assert_eq!(
            rules("impl Deref for Holds { type Target = dyn Debug; }"),
            ["R126"]
        );
        assert_eq!(rules("pub type Bytes = [u8];"), ["R126"]);
        assert_eq!(rules("pub type Text = str;"), ["R126"]);
        // `Deref` may give `str` or a slice, and any trait a sized type.
        assert_eq!(rules("impl Deref for Buf { type Target = [u8]; }"), [""; 0]);
        assert_eq!(rules("impl Deref for Name { type Target = str; }"), [""; 0]);
        assert_eq!(
            rules("impl FromBytes for Word { type Bytes = [u8; 4]; }"),
            [""; 0]
        );
        assert_eq!(
            rules("impl Keyed for Entry { type Key = Box<str>; }"),
            [""; 0]
        );
        assert_eq!(rules("pub type Shown = dyn Debug;"), [""; 0]);
        assert_eq!(rules("pub type Bytes = Vec<u8>;"), [""; 0]);
    }

    /// num-traits in small: `Num` reaches `Ops`, which has a parameter and a blanket impl.
    const NUMBERS: &str = "pub trait Ops<Rhs = Self> {}
        impl<T, Rhs> Ops<Rhs> for T {}
        pub trait Num: Sized + Ops {}
        pub trait Cast: Sized { fn cast<T: ToPrim>(n: T) -> Option<Self>; fn fixed(n: f64) -> Self; }";

    #[test]
    fn numbers_with_no_suffix_under_a_bound_that_suggests() {
        let refused = [
            "pub fn half<F: Num + Cast>() -> Option<F> { F::cast(0.5) }",
            "pub fn two<F: Num + Cast>() -> Option<F> { F::cast(2) }",
            "pub fn low<F>() -> Option<F> where F: Num + Cast { <F as Cast>::cast(-1.5) }",
            "pub trait Fl: Num + Cast { fn half() -> Option<Self> { Self::cast(0.5) } }",
            "impl<F: Num + Cast> Wrap<F> { pub fn half() -> Option<F> { F::cast(0.5) } }",
            "pub trait Holder { type Item: Ops<u8>; } pub fn half<F: Holder + Cast>() -> Option<F> { F::cast(0.5) }",
            "pub fn half<F: From<u8> + Cast>() -> Option<F> { F::cast(0.5) }",
        ];
        for source in refused {
            assert_eq!(rules(&format!("{NUMBERS} {source}")), ["R127"], "{source}");
        }
        let taken = [
            // The suffix, or a type from elsewhere.
            "pub fn half<F: Num + Cast>() -> Option<F> { F::cast(0.5f64) }",
            "pub fn half<F: Num + Cast>() -> Option<F> { let h: f32 = 0.5; F::cast(h) }",
            // A function that isn't generic in that argument.
            "pub fn half<F: Num + Cast>() -> F { F::fixed(0.5) }",
            // No bound that reaches the blanket impl: none, the trait itself, or `f64`.
            "pub fn half<F: Cast>() -> Option<F> { F::cast(0.5) }",
            "pub fn half<F: Ops + Cast>() -> Option<F> { F::cast(0.5) }",
            "pub fn half<F: From<f64> + Cast>() -> Option<F> { F::cast(0.5) }",
            // Not through a parameter.
            "pub fn half<F: Num>(_f: F) -> Option<f64> { <f64 as Cast>::cast(0.5) }",
            "pub fn half<F: Num>(_f: F) -> Option<f64> { f64::cast(0.5) }",
        ];
        for source in taken {
            assert_eq!(rules(&format!("{NUMBERS} {source}")), [""; 0], "{source}");
        }
        // Without the blanket impl, or without the parameter, nothing suggests a type.
        let no_blanket =
            NUMBERS.replace("impl<T, Rhs> Ops<Rhs> for T {}", "impl Ops<f64> for f64 {}");
        assert_eq!(rules(&format!("{no_blanket} {}", refused[0])), [""; 0]);
        let no_param = NUMBERS
            .replace("Ops<Rhs = Self>", "Ops")
            .replace("impl<T, Rhs> Ops<Rhs> for T {}", "impl<T> Ops for T {}");
        assert_eq!(rules(&format!("{no_param} {}", refused[0])), [""; 0]);

        let (findings, _) = check(&format!("{NUMBERS} {}", refused[3]));
        assert_eq!(findings[0].message, "`0.5` given to `Self::cast`");
    }

    #[test]
    fn a_for_bound_on_a_trait_with_a_for_supertrait() {
        let both = "pub trait Both<Base>: Mul<Base, Output = Base> + for<'r> Mul<&'r Base, Output = Base> {}";
        let (findings, _) = check(&format!(
            "{both}\npub fn compute<T: Copy>(x: &T, y: T) -> T\nwhere\n    for<'a> &'a T: Both<T>,\n{{ x * y }}"
        ));
        let found: Vec<_> = findings
            .iter()
            .map(|one| (one.rule, &*one.message, one.line, one.within))
            .collect();
        assert_eq!(
            found,
            [("R407", "`for<..> &'a T: Both<T>`", Some(4), Some(2))]
        );
        assert_eq!(
            rules(&format!(
                "{both} impl<T: Copy> Wrap<T> where for<'a> &'a T: Both<T> {{}}"
            )),
            ["R407"]
        );
        // The bound on the parameter itself, a named lifetime, and a trait with no such supertrait.
        assert_eq!(
            rules(&format!(
                "{both} pub fn compute<T: Copy + Both<T>>(x: T, y: &T) -> T {{ x * y }}"
            )),
            [""; 0]
        );
        assert_eq!(
            rules(&format!(
                "{both} pub fn compute<'a, T: Copy>(x: &'a T, y: T) -> T where &'a T: Both<T> {{ x * y }}"
            )),
            [""; 0]
        );
        assert_eq!(
            rules(
                "pub trait Both<Base>: Mul<Base, Output = Base> {} pub fn compute<T: Copy>(x: &T, y: T) -> T where for<'a> &'a T: Both<T> { x * y }"
            ),
            [""; 0]
        );
        assert_eq!(
            rules(
                "pub fn compute<T: Copy>(x: &T, y: T) -> T where for<'a> &'a T: Mul<T, Output = T> { x * y }"
            ),
            [""; 0]
        );
    }

    #[test]
    fn items_inside_a_call_of_the_crates_own_macro() {
        let digits = "macro_rules! cfg_digit { ($a:item $b:item) => { $b }; }";
        let impls =
            "impl Iterator for Digits { type Item = u8; fn next(&mut self) -> Option<u8> { None } }
            impl Iterator for Digits { type Item = u8; fn next(&mut self) -> Option<u8> { None }
                fn count(self) -> usize { 0 } fn last(self) -> Option<u8> { None } }";
        assert_eq!(
            rules(&format!("{digits} cfg_digit!({impls});")),
            ["R404", "R404"]
        );
        // Another crate's macro may give the items another meaning, as `thread_local!` does.
        assert_eq!(rules(&format!("other::cfg_digit!({impls});")), [""; 0]);
        assert_eq!(
            rules("thread_local! { static DEPTH: Cell<u32> = Cell::new(0); }"),
            ["R502"]
        );
        // An item inside a constant isn't part of what the constant runs.
        assert_eq!(
            rules("const _: () = { impl Digits { fn len(&self) -> usize { self.0.len() } } };"),
            [""; 0]
        );
    }

    #[test]
    fn a_float_cast_that_needs_no_proof() {
        assert_eq!(
            rules("fn conv(x: f64) -> i32 { unsafe { x.to_int_unchecked::<i32>() } }"),
            [""; 0]
        );
        assert_eq!(
            rules(
                "macro_rules! conv { ($f:ident, $i:ty) => { unsafe { $f.to_int_unchecked::<$i>() } }; }"
            ),
            [""; 0]
        );
        assert_eq!(
            rules(
                "fn conv(v: &[f64]) -> i32 { unsafe { v.get_unchecked(0).to_int_unchecked::<i32>() } }"
            ),
            ["R401"]
        );
        assert_eq!(
            rules("macro_rules! conv { ($f:ident) => { unsafe { *$f.get_unchecked(0) } }; }"),
            ["R401"]
        );
    }

    #[test]
    fn setup() {
        assert_eq!(
            rules("static COUNT: AtomicUsize = AtomicUsize::new(0);"),
            ["R503"]
        );
        assert_eq!(
            rules("const LIMIT: usize = 4 * 1024; const NONE: Option<u8> = Some(1);"),
            [""; 0]
        );
        assert_eq!(
            rules("const VERSION: &str = env!(\"CARGO_PKG_VERSION\");"),
            ["R501"]
        );
        assert_eq!(
            rules("thread_local! { static DEPTH: Cell<u32> = Cell::new(0); }"),
            ["R502"]
        );
    }

    #[test]
    fn code_inside_macros_is_read() {
        assert_eq!(rules("fn f() { assert!(unsafe { check() }); }"), ["R401"]);
        assert_eq!(
            rules("macro_rules! peek { ($p:expr) => { unsafe { *$p } }; }"),
            ["R401"]
        );
        assert_eq!(
            rules("macro_rules! text { () => { &'static mut str }; }"),
            [""; 0]
        );
    }

    #[test]
    fn impls_for_what_has_no_size() {
        // The library's `OsStr`, `Path` and `CStr`, by a path or by an import.
        assert_eq!(
            rules("use std::ffi::OsStr; trait Named {} impl Named for OsStr {}"),
            ["R118"]
        );
        assert_eq!(
            rules("trait Named {} impl Named for std::path::Path {}"),
            ["R118"]
        );
        assert_eq!(
            rules("use std::ffi::OsStr; trait Named {} impl Named for &OsStr {}"),
            [""; 0]
        );
        // A crate can have a type of its own by that name.
        assert_eq!(
            rules("struct OsStr(String); trait Named {} impl Named for OsStr {}"),
            [""; 0]
        );
        // A `dyn` is refused in the same way, and its reference or `Box` isn't.
        assert_eq!(
            rules("trait Shape {} trait Named {} impl Named for dyn Shape {}"),
            ["R118"]
        );
        assert_eq!(
            rules(
                "trait Shape {} trait Named {} impl Named for Box<dyn Shape> {} impl Named for &dyn Shape {}"
            ),
            [""; 0]
        );
        // A `dyn` as the target of a `Deref` is refused as an associated type with no size.
        assert_eq!(
            rules(
                "trait Shape {} struct Holds(Box<dyn Shape>); impl std::ops::Deref for Holds { type Target = dyn Shape; fn deref(&self) -> &dyn Shape { &*self.0 } }"
            ),
            ["R126"]
        );
        // For `str` and a slice, the trait decides.
        let own = "trait Named { fn n(&self) -> usize; }";
        assert_eq!(
            rules(&format!(
                "{own} impl Named for str {{ fn n(&self) -> usize {{ 0 }} }}"
            )),
            ["R602"]
        );
        assert_eq!(
            rules(&format!(
                "{own} impl Named for [u8] {{ fn n(&self) -> usize {{ 0 }} }}"
            )),
            ["R602"]
        );
        assert_eq!(
            rules(
                "struct Name(String); impl PartialEq<Name> for str { fn eq(&self, other: &Name) -> bool { *self == other.0 } }"
            ),
            ["R120"]
        );
        assert_eq!(
            rules(
                "trait Named { type Out; fn n(&self) -> Self::Out; } impl Named for str { type Out = usize; fn n(&self) -> usize { 0 } }"
            ),
            ["R120"]
        );
    }

    #[test]
    fn trait_arguments_with_no_size() {
        let name = "struct Name(String);";
        let refused = [
            "impl PartialEq<str> for Name { fn eq(&self, other: &str) -> bool { self.0 == other } }",
            "impl PartialEq<[u8]> for Name { fn eq(&self, other: &[u8]) -> bool { self.0.as_bytes() == other } }",
            "impl PartialEq<std::ffi::OsStr> for Name { fn eq(&self, other: &std::ffi::OsStr) -> bool { false } }",
            "impl PartialEq<dyn std::fmt::Debug> for Name { fn eq(&self, other: &dyn std::fmt::Debug) -> bool { false } }",
            "impl std::borrow::Borrow<std::path::Path> for Name { fn borrow(&self) -> &std::path::Path { todo!() } }",
            "impl AsRef<std::ffi::CStr> for Name { fn as_ref(&self) -> &std::ffi::CStr { todo!() } }",
        ];
        for one in refused {
            assert_eq!(rules(&format!("{name} {one}")), ["R119"], "{one}");
        }
        // The `&mut str` that it gives is refused by itself too.
        assert_eq!(
            rules(&format!(
                "{name} impl AsMut<str> for Name {{ fn as_mut(&mut self) -> &mut str {{ &mut self.0 }} }}"
            )),
            ["R119", "R128"]
        );
        let taken = [
            "impl PartialEq<&str> for Name { fn eq(&self, other: &&str) -> bool { self.0 == *other } }",
            "impl AsRef<str> for Name { fn as_ref(&self) -> &str { &self.0 } }",
            "impl AsRef<[u8]> for Name { fn as_ref(&self) -> &[u8] { self.0.as_bytes() } }",
            "impl AsRef<std::ffi::OsStr> for Name { fn as_ref(&self) -> &std::ffi::OsStr { self.0.as_ref() } }",
            "impl std::borrow::Borrow<str> for Name { fn borrow(&self) -> &str { &self.0 } }",
            "impl From<Box<str>> for Name { fn from(text: Box<str>) -> Name { Name(text.into()) } }",
            "impl<'a> From<&'a str> for Name { fn from(text: &'a str) -> Name { Name(text.into()) } }",
        ];
        for one in taken {
            assert_eq!(rules(&format!("{name} {one}")), [""; 0], "{one}");
        }
        // An impl of `AsRef<Path>` builds, and owes a contract once the crate is proved.
        assert_eq!(
            rules(&format!(
                "{name} impl AsRef<std::path::Path> for Name {{ fn as_ref(&self) -> &std::path::Path {{ std::path::Path::new(&self.0) }} }}"
            )),
            ["R406"]
        );

        // A bound is refused in the same way.
        assert_eq!(
            rules("fn same<T: PartialEq<str>>(item: &T) -> bool { *item == *\"x\" }"),
            ["R119"]
        );
        assert_eq!(
            rules("fn n<S: std::ops::Deref<Target = str>>(item: S) -> usize { item.len() }"),
            ["R119"]
        );
        assert_eq!(
            rules(
                "fn n<S>(item: S) -> usize where S: std::ops::Deref<Target = [u8]> { item.len() }"
            ),
            ["R119"]
        );
        assert_eq!(
            rules(
                "fn n<T: std::borrow::Borrow<std::path::Path>>(item: T) -> bool { item.borrow().is_absolute() }"
            ),
            ["R119"]
        );
        let taken = [
            "fn n<T: AsRef<str>>(item: T) -> usize { item.as_ref().len() }",
            "fn n<T: AsRef<std::path::Path>>(item: T) -> bool { item.as_ref().is_absolute() }",
            "fn n<T: std::borrow::Borrow<str>>(item: T) -> usize { item.borrow().len() }",
            "fn n(item: impl Into<std::borrow::Cow<'static, str>>) -> usize { item.into().len() }",
            "fn n(f: &dyn Fn(&str) -> usize) -> usize { f(\"abc\") }",
            "fn fill<'a, C: Extend<&'a str>>(c: &mut C) { c.extend([\"a\"]); }",
        ];
        for one in taken {
            assert_eq!(rules(one), [""; 0], "{one}");
        }
    }

    #[test]
    fn pointers_and_targets_with_no_size() {
        assert_eq!(
            rules("struct Holds { text: Box<std::ffi::OsStr> }"),
            ["R121"]
        );
        assert_eq!(
            rules("use std::ffi::CStr; use std::sync::Arc; struct Holds { text: Arc<CStr> }"),
            ["R121"]
        );
        assert_eq!(
            rules(
                "use std::borrow::Cow; use std::ffi::OsStr; struct Holds<'a> { a: Box<std::path::Path>, b: Cow<'a, OsStr>, c: Box<str>, d: std::rc::Rc<[u8]> }"
            ),
            [""; 0]
        );
        let deref = |target: &str| {
            format!(
                "use std::ffi::OsStr; struct Name(std::ffi::OsString); impl std::ops::Deref for Name {{ type Target = {target}; fn deref(&self) -> &{target} {{ todo!() }} }}"
            )
        };
        assert_eq!(rules(&deref("OsStr")), ["R122"]);
        assert_eq!(rules(&deref("std::path::Path")), ["R122"]);
        assert_eq!(rules(&deref("str")), [""; 0]);
        assert_eq!(rules(&deref("[u8]")), [""; 0]);

        // A type of the crate with a `?Sized` parameter can't be given `str`.
        let wrap = "struct Wrap<T: ?Sized> { inner: Box<T> }";
        assert_eq!(
            rules(&format!("{wrap} fn make() -> Wrap<str> {{ todo!() }}")),
            ["R124"]
        );
        assert_eq!(
            rules(&format!("{wrap} fn make() -> Wrap<[u8]> {{ todo!() }}")),
            ["R124"]
        );
        assert_eq!(
            rules(&format!("{wrap} fn make() -> Wrap<String> {{ todo!() }}")),
            [""; 0]
        );
        assert_eq!(
            rules("struct Wrap<T> { inner: Box<T> } fn make() -> Wrap<Box<str>> { todo!() }"),
            [""; 0]
        );
    }

    #[test]
    fn type_ids_need_any() {
        let refused = [
            "use std::any::TypeId; fn id<T: 'static>() -> TypeId { TypeId::of::<T>() }",
            "use std::any::TypeId; fn id<T: Send + Sync + Clone + 'static>() -> TypeId { TypeId::of::<T>() }",
            "use std::any::TypeId; fn id<T: 'static>() -> TypeId { TypeId::of::<Vec<T>>() }",
            "fn name<T>() -> &'static str { std::any::type_name::<T>() }",
            "use std::any::TypeId; struct Slot<T>(T); impl<T: 'static> Slot<T> { fn id(&self) -> TypeId { TypeId::of::<T>() } }",
        ];
        for one in refused {
            assert_eq!(rules(one), ["R123"], "{one}");
        }
        let taken = [
            "use std::any::{Any, TypeId}; fn id<T: Any>() -> TypeId { TypeId::of::<T>() }",
            "use std::any::{Any, TypeId}; fn id<T>() -> TypeId where T: Any { TypeId::of::<T>() }",
            "use std::any::TypeId; fn id() -> TypeId { TypeId::of::<u32>() }",
            "fn name() -> &'static str { std::any::type_name::<Vec<u8>>() }",
            // A trait of the crate can have `Any` above it.
            "use std::any::{Any, TypeId}; trait Kind: Any {} fn id<T: Kind>() -> TypeId { TypeId::of::<T>() }",
            // The method's own parameter hides the impl's.
            "use std::any::{Any, TypeId}; struct Slot<T>(T); impl<T: 'static> Slot<T> { fn id<T: Any>(&self) -> TypeId { TypeId::of::<T>() } }",
        ];
        for one in taken {
            assert_eq!(rules(one), [""; 0], "{one}");
        }
    }

    #[test]
    fn the_library_in_another_shape() {
        assert_eq!(
            rules(
                "use std::iter::Flatten; use std::slice::Iter; struct Walk<'a> { inner: Flatten<Iter<'a, Vec<u8>>> }"
            ),
            ["R206"]
        );
        assert_eq!(
            rules("struct Walk<'a> { inner: std::iter::Flatten<std::slice::Iter<'a, Vec<u8>>> }"),
            ["R206"]
        );
        assert_eq!(
            rules(
                "use std::iter::Flatten; use std::slice::Iter; struct Walk<'a> { inner: Flatten<Iter<'a, Vec<u8>>, Iter<'a, u8>> }"
            ),
            [""; 0]
        );
        // A type of the crate's own by that name.
        assert_eq!(
            rules("struct Flatten<I>(I); struct Walk { inner: Flatten<u8> }"),
            [""; 0]
        );
        assert_eq!(
            rules(
                "fn all(items: &[Vec<u8>]) -> impl Iterator<Item = &u8> { items.iter().flatten() }"
            ),
            [""; 0]
        );

        assert_eq!(
            rules(
                "fn text(bytes: &[u8]) -> &std::ffi::OsStr { unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(bytes) } }"
            ),
            ["R401", "R207"]
        );
        assert_eq!(
            rules("fn boxed(text: std::ffi::OsString) -> usize { text.into_boxed_os_str().len() }"),
            ["R207"]
        );
        assert_eq!(
            rules(
                "use std::os::unix::ffi::OsStrExt; fn text(bytes: &[u8]) -> &std::ffi::OsStr { std::ffi::OsStr::from_bytes(bytes) }"
            ),
            [""; 0]
        );
    }

    #[test]
    fn library_functions_without_a_proof() {
        let unproved = [
            "fn n(value: Box<dyn std::any::Any>) -> Option<u32> { value.downcast::<u32>().ok().map(|n| *n) }",
            "use std::sync::Arc; fn n(value: Arc<dyn std::any::Any + Send + Sync>) -> bool { Arc::downcast::<u32>(value).is_ok() }",
            "fn room() -> Box<std::mem::MaybeUninit<u32>> { Box::new_uninit() }",
            "fn room() -> Box<std::mem::MaybeUninit<u32>> { Box::<u32>::new_zeroed() }",
            "fn fill(room: Box<std::mem::MaybeUninit<u32>>) -> Box<u32> { Box::write(room, 7) }",
            "fn room(items: &mut Vec<u8>) -> usize { items.spare_capacity_mut().len() }",
            "use std::mem::MaybeUninit; fn zero() -> MaybeUninit<u32> { MaybeUninit::zeroed() }",
        ];
        for one in unproved {
            assert_eq!(rules(one), ["R405"], "{one}");
        }
        let proved = [
            "fn n(value: &dyn std::any::Any) -> bool { value.downcast_ref::<u32>().is_some() }",
            "fn n(value: &dyn std::any::Any) -> bool { value.is::<u32>() }",
            "use std::mem::MaybeUninit; fn room() -> MaybeUninit<u32> { MaybeUninit::uninit() }",
            // A method of the crate's own by that name.
            "struct Thing(u32); impl Thing { fn downcast<T>(&self) -> u32 { self.0 } } fn n(thing: &Thing) -> u32 { thing.downcast::<u8>() }",
            // Another function named `write`.
            "fn put(place: &mut u32) { unsafe_free::write(place, 7); }",
        ];
        for one in proved {
            assert_eq!(rules(one), [""; 0], "{one}");
        }
    }

    #[test]
    fn an_unsafe_block_knows_its_function() {
        let (findings, _) = check(
            "struct Buffer;\nimpl Buffer {\n    fn text(&self) -> &str {\n        let bytes = self.bytes();\n        unsafe { std::str::from_utf8_unchecked(bytes) }\n    }\n}\nstatic mut COUNT: u32 = 0;\n",
        );
        let of = |rule: &str| findings.iter().find(|one| one.rule == rule).unwrap();
        assert_eq!((of("R401").line, of("R401").within), (Some(5), Some(3)));
        assert_eq!(of("R101").within, None);
    }

    #[test]
    fn as_deref_on_the_crates_own_type() {
        let own = "struct Name(String); impl std::ops::Deref for Name { type Target = str; fn deref(&self) -> &str { &self.0 } }";
        let call = "fn text(name: &Option<Name>) -> Option<&str> { name.as_deref() }";
        assert_eq!(rules(&format!("{own} {call}")), ["R607"]);
        let (findings, _) = check(&format!("{own} {call}"));
        assert_eq!(
            findings[0].message,
            "`.as_deref()`, if this is an `Option` of `Name`"
        );
        // With no such type in the crate, the `Option` holds a library type.
        assert_eq!(
            rules("fn text(name: &Option<String>) -> Option<&str> { name.as_deref() }"),
            [""; 0]
        );
    }

    #[test]
    fn unsized_parameters_that_text_cant_stand_in_for() {
        let message = |source: &str| {
            let (findings, _) = check(source);
            let found: Vec<_> = findings
                .iter()
                .map(|one| (one.rule, one.message.clone()))
                .collect();
            assert_eq!(found.len(), 1, "{source}: {found:?}");
            assert_eq!(found[0].0, "R608", "{source}");
            found[0].1.clone()
        };
        assert_eq!(
            message(
                "use std::borrow::Borrow; fn has<K: Borrow<Q>, Q: ?Sized + Eq>(keys: &[K], key: &Q) -> bool { keys.iter().any(|k| k.borrow() == key) }"
            ),
            "`Q: ?Sized` in `fn has`, which `K: Borrow<Q>` names"
        );
        assert_eq!(
            message(
                "use std::borrow::Borrow; fn has<K, Q>(keys: &[K], key: &Q) -> bool where K: Borrow<Q>, Q: ?Sized + Eq { keys.iter().any(|k| k.borrow() == key) }"
            ),
            "`Q: ?Sized` in `fn has`, which `K: Borrow<Q>` names"
        );
        assert_eq!(
            message("fn has<Q: ?Sized + Eq>(a: Option<&Q>, b: &Q) -> bool { a == Some(b) }"),
            "`Q: ?Sized` in `fn has`, which is in `Option<&Q>`"
        );
        assert_eq!(
            message("fn same<Q: ?Sized>(a: &Q) -> &Q { a }"),
            "`Q: ?Sized` in `fn same`, which is in the result, `&Q`"
        );
        assert_eq!(
            message(
                "trait Shout { fn shout(&self) -> String; } fn loud<T: Shout + ?Sized>(text: &T) -> String { text.shout() }"
            ),
            "`T: ?Sized` in `fn loud`, bounded by this crate's `Shout`"
        );
        // Just borrowed, and bounded by the library's traits alone.
        let taken = [
            "fn show<P: ?Sized + std::fmt::Display>(p: &P) -> String { p.to_string() }",
            "fn eq<Q: ?Sized + Eq>(a: &Q, b: &Q) -> bool { a == b }",
            "fn n<S: AsRef<str> + ?Sized>(s: &S) -> usize { s.as_ref().len() }",
            "fn n<S: AsRef<str>>(s: &S) -> usize { s.as_ref().len() }",
        ];
        for one in taken {
            assert_eq!(rules(one), [""; 0], "{one}");
        }
    }

    /// Checks that each piece of source sets off one rule, once.
    fn each(rule: &str, sources: &[&str]) {
        for source in sources {
            assert_eq!(rules(source), [rule], "{source}");
        }
    }

    /// Checks that none of these sets off any rule.
    fn none(sources: &[&str]) {
        for source in sources {
            assert_eq!(rules(source), [""; 0], "{source}");
        }
    }

    #[test]
    fn abis() {
        each(
            "R110",
            &[
                "pub extern fn f() {}",
                "pub extern \"C-unwind\" fn f() {}",
                "struct A; impl A { extern \"sysv64\" fn f() {} }",
                "fn f(g: extern fn(u8)) {}",
                "type Handler = extern \"system\" fn(u8);",
            ],
        );
        assert_eq!(rules("extern { fn abs(n: i32) -> i32; }"), ["R110", "R402"]);
        assert_eq!(
            rules("extern \"Rust\" { fn abs(n: i32) -> i32; }"),
            ["R402"]
        );
        none(&["pub extern \"C\" fn f(g: extern \"C\" fn(u8)) {}"]);
    }

    #[test]
    fn places_that_need_a_size() {
        each(
            "R128",
            &[
                "fn f(p: *const [u8]) {}",
                "fn f(p: *mut str) {}",
                "fn f(p: *const dyn Fn()) {}",
                "struct A(core::ptr::NonNull<[u8]>);",
                "struct A<T>(core::marker::PhantomData<[T]>);",
                "struct A<T>(core::marker::PhantomData<dyn Fn() -> T>);",
                "use std::cell::Cell; fn f(p: &Cell<[u8]>) {}",
                "use std::sync::{Arc, Mutex}; fn f(p: Arc<Mutex<[u8]>>) {}",
                "use std::cell::{Ref, RefCell}; fn f(p: Ref<'_, str>) {}",
                "use std::cell::RefCell; fn f(p: Box<RefCell<dyn Fn()>>) {}",
                "use std::cell::RefCell; fn f(p: &mut RefCell<dyn Fn()>) {}",
                "use std::{path::Path, rc::Weak}; fn f(p: Weak<Path>) {}",
                "use std::pin::Pin; fn f(p: Pin<Box<[u8]>>) {}",
                "fn f(p: &mut str) {}",
                "use std::path::Path; fn f(p: &mut Path) {}",
            ],
        );
        none(&[
            "fn f(p: *const [u8; 4], q: *const u8) {}",
            "struct A<'a, T>(core::marker::PhantomData<&'a [T]>);",
            "use std::cell::{Ref, RefCell}; fn f(p: &RefCell<dyn Fn()>, q: Ref<'_, dyn Fn()>) {}",
            "use std::{cell::RefCell, rc::Rc}; fn f(p: Rc<RefCell<dyn Fn()>>) {}",
            "use std::sync::{Mutex, Weak}; fn f(p: Weak<Mutex<dyn Fn()>>, q: Weak<str>) {}",
            "fn f(p: &mut [u8], q: &mut dyn Fn(), r: &mut Box<str>) {}",
            "use std::pin::Pin; fn f(p: Pin<Box<dyn Fn()>>, q: Pin<&mut [u8]>) {}",
            // Another crate's type, and one of the crate's own.
            "use parking_lot::Mutex; fn f(p: &Mutex<[u8]>) {}",
            "struct Cell<T>(T); fn f(p: &Cell<dyn Fn()>) {}",
        ]);
    }

    #[test]
    fn a_pointer_is_shown_as_it_is_written() {
        let (findings, _) = check("fn f(p: *const [u8]) -> *mut str { p as *mut str }");
        let found: Vec<_> = findings.iter().map(|one| &*one.message).collect();
        assert_eq!(found, ["`*const [u8]`", "`*mut str`", "`*mut str`"]);
    }

    #[test]
    fn included_files() {
        each("R107", &["include!(\"more.rs\");"]);
        each(
            "R129",
            &[
                "const A: &str = include_str!(\"../README.md\");",
                "const A: &str = include_str!(\"../src/a.txt\");",
                "const A: &str = include_str!(\"/etc/hostname\");",
                "const A: &str = include_str!(concat!(\"a\", \".txt\"));",
                "macro_rules! text { ($p:literal) => { include_str!($p) } }",
            ],
        );
        none(&[
            "const A: &str = include_str!(\"a.txt\");",
            "const A: &str = include_str!(\"./text/../a.txt\",);",
            "#![doc = include_str!(\"../README.md\")]",
            "macro_rules! text { ($p:literal) => { #[doc = include_str!($p)] pub fn f() {} } }",
            // The file that calls the macro decides where this is.
            "macro_rules! text { () => { include_str!(\"../a.txt\") } }",
        ]);
    }

    #[test]
    fn casts() {
        each(
            "R130",
            &[
                "fn g() {} fn f() -> usize { g as usize }",
                "fn g() {} fn f() -> *const () { g as *const () }",
                "fn f(g: fn()) -> usize { g as fn() as usize }",
                "mod m { pub fn g() {} } fn f() -> usize { m::g as usize }",
            ],
        );
        each(
            "R131",
            &[
                "fn f() -> *mut u8 { std::ptr::null_mut() as *mut u8 }",
                "use std::ptr::null; fn f() -> *const u8 { null() as *const u8 }",
            ],
        );
        none(&[
            "fn g() {} fn f() -> fn() { g as fn() }",
            // A variable has the name in one place, so the scan can't say what it means.
            "fn size() -> u8 { 1 } fn f(size: u8) -> usize { size as usize }",
            "fn size() -> u8 { 1 } fn f() -> usize { let size = size(); size as usize }",
            "fn size() -> u8 { 1 } fn f() -> usize { size() as usize }",
            "struct A; impl A { fn len(&self) {} } fn f(a: &A) -> usize { LEN as usize }",
            "enum Op { add } fn add() {} fn f() -> u8 { Op::add as u8 }",
            "fn f() -> *mut u8 { std::ptr::null_mut::<u16>() as *mut u8 }",
        ]);
    }

    #[test]
    fn a_pointer_beside_every_closure() {
        let own = "use std::{rc::Rc, sync::Arc}; trait Run { fn run(&self); } struct Own;";
        let closure = "impl<F: Fn()> Run for F { fn run(&self) { self() } }";
        let shared = "impl<T: Run> Run for Arc<T> { fn run(&self) { (**self).run() } }";
        each(
            "R132",
            &[
                &format!("{own} {closure} {shared}"),
                &format!(
                    "{own} impl<F> Run for F where F: FnMut() {{ fn run(&self) {{}} }} impl<T> Run for Rc<T> {{ fn run(&self) {{}} }}"
                ),
            ],
        );
        none(&[
            &format!("{own} {shared}"),
            &format!("{own} {closure} impl Run for Arc<Own> {{ fn run(&self) {{}} }}"),
            &format!("{own} {closure} impl Run for Rc<dyn Run> {{ fn run(&self) {{}} }}"),
            &format!(
                "{own} trait Not<A> {{}} impl<F: Fn()> Not<u8> for F {{}} impl<T> Not<u16> for Rc<T> {{}}"
            ),
        ]);
    }

    #[test]
    fn parts_of_pin() {
        each(
            "R133",
            &[
                "use std::pin::Pin; fn f(p: &mut u8) { let _ = Pin::new_unchecked(p); }",
                "use std::pin::Pin; fn f(p: Pin<&mut u8>) { p.get_unchecked_mut(); }",
                "use std::pin::Pin; fn f(p: Pin<&mut A>) { p.map_unchecked_mut(|a| &mut a.0); }",
                "use std::pin::Pin; fn f(p: Pin<&mut u8>) { Pin::set(&mut p, 1); }",
                "use std::pin::Pin; fn f(p: Pin<&mut Option<u8>>) { p.as_pin_mut(); }",
                "use std::pin::Pin; struct A(Pin<std::rc::Rc<u8>>);",
                "fn f() { let _ = std::sync::Arc::pin(1); }",
            ],
        );
        none(&[
            "use std::pin::Pin; fn f(p: Pin<&mut u8>) { p.as_mut().set(1); Pin::new(p.get_mut()); }",
            "use std::pin::Pin; fn f(p: Pin<Box<u8>>, list: &mut [u8]) { list.get_unchecked_mut(1); }",
            // Nothing here says that it is a `Pin`.
            "fn f(slot: Slot) { slot.get_unchecked_mut(); }",
            "use std::pin::Pin; struct A; impl A { fn as_pin_mut(self) {} } fn f(p: Pin<A>) { p.as_pin_mut(); }",
        ]);
    }

    #[test]
    fn names_that_the_library_lacks() {
        each(
            "R208",
            &[
                "use std::panic::PanicInfo;",
                "use std::{sync::atomic::{AtomicBool, ATOMIC_BOOL_INIT}};",
                "use std::os::unix::thread::JoinHandleExt;",
                "use core::primitive::str as text;",
                "use std::assert_matches;",
                "fn f(n: Option<u8>) { std::assert_matches!(n, Some(_)); }",
                "fn f() { std::thread::sleep_ms(1); }",
                "use std::ptr; fn f(p: *const u8) { ptr::slice_from_raw_parts(p, 1); }",
                "use std::ptr::{self as raw}; fn f(p: *const u8) { raw::slice_from_raw_parts(p, 1); }",
                "async fn f<F: AsyncFn(u8) -> u8>(g: F) {}",
                "async fn f<F>(g: F) where F: AsyncFnMut() {}",
                "async fn f(g: impl AsyncFnOnce()) {}",
            ],
        );
        each(
            "R201",
            &[
                "use std::process::Stdio;",
                "use std::os::unix::process::CommandExt;",
                "use std::process; fn f() { process::Stdio::null(); }",
            ],
        );
        each("R113", &["use std::alloc::System;"]);
        each(
            "R106",
            &["fn f() -> bool { is_x86_feature_detected!(\"avx2\") }"],
        );
        none(&[
            "use std::process::{self, ExitCode}; fn f() { process::exit(1) }",
            "use std::{path::PrefixComponent, panic::PanicHookInfo, ptr::NonNull};",
            // These are other crates' and the crate's own.
            "use tokio::process::Stdio; use crate::ptr; fn f() { ptr::slice_from_raw_parts(1); }",
            "use async_fns::AsyncFn; fn f<F: AsyncFn<u8>>(g: F) {}",
            "use assert_matches::assert_matches; fn f(n: Option<u8>) { assert_matches!(n, Some(_)); }",
        ]);
    }

    #[test]
    fn functions_that_the_library_lacks() {
        each(
            "R209",
            &[
                "fn f(s: &str) -> &str { s.trim_left() }",
                "fn f(s: Option<&str>) { s.map(str::trim_right); }",
                "fn f(n: i32) -> i32 { i32::wrapping_rem_euclid(n, 3) }",
                "fn f() { let _ = std::io::Error::last_os_error(); }",
                "use std::io; fn f() { let _ = io::Error::last_os_error(); }",
                "use std::io::Error; fn f() { let _ = Error::last_os_error(); }",
                "use std::sync::Arc; fn f() { Arc::<[u8]>::new_uninit_slice(2); }",
                "fn f(v: Vec<u8>) { let _ = Vec::as_ptr(&v); }",
                "fn f(v: Vec<u8>) -> &'static [u8] { Box::leak(v.into_boxed_slice()) }",
                "use std::sync::atomic::AtomicU32; fn f(p: *mut u32) { AtomicU32::from_ptr(p); }",
            ],
        );
        none(&[
            "fn f(s: &str) -> &str { s.trim_start().trim_end() }",
            "fn f(v: Vec<u8>) { v.as_ptr(); Vec::leak(v); }",
            "fn f(b: Box<u8>) -> &'static u8 { Box::leak(b) }",
            // The crate's own, and another crate's.
            "struct Text; impl Text { fn trim_left(&self) {} } fn f(t: Text) { t.trim_left(); }",
            "use crate::sync::Arc; fn f() { Arc::new_uninit(); }",
            "use crate::Error; fn f() { Error::last_os_error(); }",
            "struct Vec; impl Vec { fn as_ptr() {} } fn f() { Vec::as_ptr(); }",
        ]);
        each("R114", &["fn f(p: *mut u8) { p.write_volatile(1); }"]);
        // A register of the crate's own can have the name.
        none(&[
            "struct Port; impl Port { fn read_volatile(&self) {} } fn f(p: Port) { p.read_volatile(); }",
        ]);
    }

    #[test]
    fn methods_of_traits_as_functions() {
        each(
            "R610",
            &[
                "fn f(v: Option<&str>) { v.map(ToOwned::to_owned); }",
                "use std::ops::Deref; fn f(v: Option<&String>) { v.map(Deref::deref); }",
                "fn f(v: Option<&String>) { Option::map(v, AsRef::as_ref); }",
            ],
        );
        none(&[
            "fn f(v: Option<&str>) { v.map(str::to_owned); }",
            "fn f(v: Option<&str>) { v.map(|s| s.to_owned()); }",
            "fn f(v: Option<&u8>) { v.map(Clone::clone); }",
            "trait AsRef { fn as_ref(&self); } fn f(v: Option<A>) { v.map(AsRef::as_ref); }",
        ]);
    }

    #[test]
    fn a_path_to_a_method_of_a_trait_with_an_impl_for_a_reference() {
        let name = "struct Name(String);";
        let call = "fn same(a: &str, b: &str) -> bool { PartialEq::eq(a, b) }";
        let (findings, _) = check(&format!(
            "{name} impl PartialEq<Name> for &str {{ fn eq(&self, other: &Name) -> bool {{ *self == other.0 }} }} {call}"
        ));
        let found: Vec<_> = findings
            .iter()
            .map(|one| (one.rule, &*one.message))
            .collect();
        assert_eq!(
            found,
            [(
                "R609",
                "`PartialEq::eq(..)`, if it is given `&str`s or slices: the crate has `impl PartialEq<Name> for &str`"
            )]
        );
        // An impl for the crate's own type doesn't get in the way.
        assert_eq!(
            rules(&format!(
                "{name} impl PartialEq<&str> for Name {{ fn eq(&self, other: &&str) -> bool {{ self.0 == *other }} }} {call}"
            )),
            [""; 0]
        );
        assert_eq!(rules(call), [""; 0]);
    }

    #[test]
    fn a_type_of_another_module_in_a_thread_local() {
        let local = "thread_local! { static COUNT: Cell<u32> = const { Cell::new(0) }; }";
        let outside = format!("use std::cell::Cell; fn f() {{ {local} }}");
        let inside = format!("fn f() {{ use std::cell::Cell; {local} }}");
        assert_eq!(rules(&inside), ["R502", "R134"]);
        assert_eq!(rules(&outside), ["R502"]);
        let whole_path = inside.replace("COUNT: Cell", "COUNT: std::cell::Cell");
        assert_eq!(rules(&whole_path), ["R502"]);
    }

    #[test]
    fn what_a_trait_names_for_text() {
        // An impl for `str` is something to look at, whatever it says.
        assert_eq!(
            rules(
                "trait T: ToOwned { fn f(&self) -> Self::Owned; } impl T for str { fn f(&self) -> Self::Owned { loop {} } }"
            ),
            ["R602", "R135"]
        );
        each(
            "R135",
            &["fn f(x: &str) -> <str as ToOwned>::Owned { loop {} }"],
        );
        none(&[
            "trait T { type O; fn f(&self) -> Self::O; } impl T for u8 { type O = u8; fn f(&self) -> Self::O { *self } }",
            "fn f(x: &str) -> <&str as ToOwned>::Owned { x }",
        ]);
    }

    #[test]
    fn a_derive_over_a_field_that_lacks_the_trait() {
        let cell = "use std::sync::OnceLock; #[derive(PartialEq)] struct A { x: OnceLock<u8> }";
        each(
            "R210",
            &[cell, &cell.replace("OnceLock<u8> }", "Vec<OnceLock<u8>> }")],
        );
        none(&[
            &cell.replace("PartialEq", "Debug"),
            &cell.replace(
                "use std::sync::OnceLock;",
                "#[derive(PartialEq)] struct OnceLock<T>(T);",
            ),
            &cell.replace("OnceLock<u8> }", "std::marker::PhantomData<OnceLock<u8>> }"),
        ]);
    }

    #[test]
    fn a_conversion_that_only_from_gives() {
        each(
            "R211",
            &[
                "fn f(x: u8) -> bool { char::try_from(x).is_ok() }",
                "struct A; impl From<u8> for A { fn from(_: u8) -> A { A } } fn f(x: u8) -> bool { A::try_from(x).is_ok() }",
            ],
        );
        none(&[
            "fn f(x: u32) -> bool { char::try_from(x).is_ok() }",
            "fn f() -> bool { f64::try_from(0.5f32).is_ok() }",
            "struct A; impl TryFrom<u8> for A { type Error = (); fn try_from(_: u8) -> Result<A, ()> { Ok(A) } } fn f(x: u8) -> bool { A::try_from(x).is_ok() }",
        ]);
        // The type of a field's value isn't in the function.
        each(
            "R611",
            &["fn f(x: &S) -> bool { char::try_from(x.byte).is_ok() } struct S { byte: u8 }"],
        );
    }

    #[test]
    fn traits_whose_generic_methods_lead_back_to_each_other() {
        let traits = "trait V { fn w<S: K>(&self, s: &mut S); } trait K { fn b(&mut self); fn v<T: V>(&mut self, x: &T); }";
        let one = |body: &str| {
            format!(
                "{traits} struct A; impl V for A {{ fn w<S: K>(&self, s: &mut S) {{ {body} }} }}"
            )
        };
        each("R408", &[&one("s.v(&A)")]);
        none(&[&one("s.b()")]);
        // `K`'s method isn't generic over a trait that leads back.
        none(&[&one("s.v(&1)").replace("<T: V>", "<T: Copy>")]);
    }

    #[test]
    fn values_that_only_a_proof_refuses() {
        each(
            "R411",
            &[
                "fn f(x: &mut u8) -> *mut u8 { x as *mut u8 }",
                "fn f() -> *const u8 { 8 as *const u8 }",
            ],
        );
        each(
            "R413",
            &["fn f() -> [Vec<u8>; 2] { [const { Vec::new() }; 2] }"],
        );
        each(
            "R414",
            &["struct M<const N: u64>; struct A { m: M<4294967296> }"],
        );
        none(&[
            "fn f(x: &u8) -> *const u8 { x as *const u8 }",
            "fn f() -> [u8; 2] { [const { 1 }; 2] }",
            "struct M<const N: u64>; struct A { m: M<4294967295> }",
            "struct M<const N: u64>; fn f(_: M<4294967296>) {}",
        ]);
        each("R136", &["struct M<const N: u128>;"]);
        none(&["struct M<const N: usize>;"]);
    }

    /// How many tests a scan counts in a piece of source.
    fn tests_in(source: &str) -> usize {
        let file = syn::parse_file(source).expect("the test's source parses");
        let mut facts = Facts::default();
        facts.visit_file(&file);
        let macros = HashSet::new();
        let declared = Declared::default();
        let mut checker = Checker::new("src/lib.rs", &file, &macros, &declared, &facts);
        checker.visit_file(&file);
        checker.tests
    }

    #[test]
    fn tests_that_rattles_runner_would_run() {
        assert_eq!(tests_in("#[test] fn f() {}"), 1);
        assert_eq!(tests_in("#[bench] fn f(b: &mut Bencher) {}"), 0);
        // heck writes its tests with a macro of its own.
        let t = "macro_rules! t { ($t:ident) => { #[test] fn $t() {} }; }";
        assert_eq!(tests_in(t), 0);
        assert_eq!(tests_in(&format!("mod tests {{ {t} t!(one); }}")), 1);
        assert_eq!(tests_in("macro_rules! t { () => {}; } t!();"), 0);
    }
}
