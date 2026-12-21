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
    };
    for start in starts {
        loader.root = start.root;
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
    for loaded in &loader.loaded {
        declared.visit_file(&loaded.file);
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
        let mut checker = Checker {
            file: &loaded.shown,
            scopes: vec![loaded.scope.inside(&gate)],
            macros: &loader.macros,
            findings: Vec::new(),
            erased: 0,
            env_names: Vec::new(),
            needs_const_eval: false,
            tests: 0,
            std_hashes: std_hashes(&loaded.file),
            std_names: std_names(&loaded.file),
            declared: &declared,
            functions: Vec::new(),
            params: Vec::new(),
        };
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
        self.loaded.push(Loaded {
            shown,
            file,
            scope,
            root: self.root,
            module,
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

    fn function(&mut self, attrs: &[Attribute], signature: &syn::Signature) {
        let flat = flatten(attrs);
        self.attribute_macros(&flat);
        if is_test(&flat) {
            self.tests += 1;
        }
        let name = &signature.ident;
        if let Some(abi) = &signature.abi {
            let abi_name = abi
                .name
                .as_ref()
                .map(|name| name.value())
                .unwrap_or_else(|| "C".to_string());
            if abi_name == "system" {
                self.report("R110", format!("`extern \"system\" fn {name}`"), abi.span());
            }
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

    fn foreign_block(&mut self, block: &syn::ItemForeignMod) {
        let abi = block
            .abi
            .name
            .as_ref()
            .map(|name| name.value())
            .unwrap_or_else(|| "C".to_string());
        if abi == "system" {
            self.report("R110", "`extern \"system\"` block", block.abi.span());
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
        if name == "Deref" {
            for item in &node.items {
                if let ImplItem::Type(target) = item
                    && target.ident == "Target"
                    && self.sizeless(&target.ty).is_some_and(Sizeless::is_library)
                {
                    self.report(
                        "R122",
                        format!(
                            "`type Target = {}` for `{}`",
                            shown(&target.ty),
                            shown(&node.self_ty)
                        ),
                        target.ty.span(),
                    );
                }
            }
        }
        if matches!(own, Some(Sizeless::Str | Sizeless::Slice)) {
            // Rattle takes one only of a trait that this crate declares, with no associated type.
            let has_type = node
                .items
                .iter()
                .any(|item| matches!(item, ImplItem::Type(_)));
            let rule = match self.declared.traits.get(&name) {
                Some(false) if !has_type => "R602",
                _ => "R120",
            };
            self.report(rule, format!("`{header}`"), node.self_ty.span());
        }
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
        if calls.0 {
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
            }
            Item::Const(node) => {
                self.attribute_macros(&flatten(&node.attrs));
                self.initializer("const", &node.ident, &node.expr);
            }
            Item::Union(node) => {
                self.report(
                    "R102",
                    format!("`union {}`", node.ident),
                    node.union_token.span(),
                );
                self.data_type(&node.attrs, false);
            }
            Item::Struct(node) => self.data_type(&node.attrs, false),
            Item::Enum(node) => self.data_type(&node.attrs, true),
            Item::ForeignMod(node) => self.foreign_block(node),
            Item::Fn(node) => self.function(&node.attrs, &node.sig),
            Item::Impl(node) => self.implementation(node),
            Item::Trait(node) => self.attribute_macros(&flatten(&node.attrs)),
            Item::Mod(node) => self.attribute_macros(&flatten(&node.attrs)),
            Item::Type(node) => self.attribute_macros(&flatten(&node.attrs)),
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
            || last == "increment_strong_count"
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
        } else if last == "read_volatile" {
            self.report("R114", format!("`{text}`"), span);
        }

        // What the library has in another shape, lacks, or hasn't proved.
        let Some(segment) = path.segments.last() else {
            return;
        };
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

    /// Checks what is inside an item that declares type parameters, or inside a function.
    fn inside(
        &mut self,
        generics: Option<&syn::Generics>,
        function: Option<&syn::Signature>,
        check: impl FnOnce(&mut Self),
    ) {
        if let Some(generics) = generics {
            self.params.push(params_of(generics));
        }
        if let Some(signature) = function {
            self.functions.push(signature.fn_token.span().start().line);
        }
        check(self);
        if function.is_some() {
            self.functions.pop();
        }
        if generics.is_some() {
            self.params.pop();
        }
    }

    /// Checks a macro call by its name. `tokens` are its arguments.
    fn macro_call(&mut self, name: &str, span: Span, tokens: &TokenStream) {
        match name {
            "asm" | "global_asm" | "naked_asm" => self.report("R105", format!("`{name}!`"), span),
            "include_bytes" => self.report("R107", "`include_bytes!`", span),
            "thread_local" => {
                self.needs_const_eval = true;
                self.report("R502", "`thread_local!`", span);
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
                        self.report("R401", "`unsafe` in a macro", ident.span());
                    }
                    previous = Some(ident);
                }
                TokenTree::Punct(punct) => {
                    after_tick = punct.as_char() == '\'';
                    let name = previous.take();
                    if punct.as_char() == '!'
                        && let (Some(name), Some(TokenTree::Group(group))) = (name, trees.peek())
                    {
                        self.macro_call(&name.to_string(), name.span(), &group.stream());
                    }
                }
                TokenTree::Group(group) => {
                    previous = None;
                    after_tick = false;
                    self.tokens(group.stream());
                }
                TokenTree::Literal(_) => {
                    previous = None;
                    after_tick = false;
                }
            }
        }
    }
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
}

/// What the whole crate declares, for the rules that one file can't decide.
#[derive(Default)]
struct Declared {
    /// Each trait of the crate, and whether it has an associated type.
    traits: HashMap<String, bool>,
    /// The crate's types that dereference to `str` or a slice.
    text_derefs: Vec<String>,
    /// The crate's own methods whose names a rule would take for the library's.
    methods: HashSet<String>,
    /// The crate's types that have a `?Sized` parameter.
    unsized_types: HashSet<String>,
    /// The traits that the crate implements for `&str` or `&[T]`, each with one such impl.
    reference_impls: HashMap<String, String>,
}

/// The library's methods that a rule finds by name in a method call.
const LIBRARY_METHODS: &[&str] = &["downcast", "spare_capacity_mut", "into_boxed_os_str"];

impl<'ast> Visit<'ast> for Declared {
    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        let has_type = node
            .items
            .iter()
            .any(|item| matches!(item, TraitItem::Type(_)));
        self.traits.insert(node.ident.to_string(), has_type);
        visit::visit_item_trait(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        if has_unsized(&node.generics) {
            self.unsized_types.insert(node.ident.to_string());
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        if has_unsized(&node.generics) {
            self.unsized_types.insert(node.ident.to_string());
        }
        visit::visit_item_enum(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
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
        if LIBRARY_METHODS.contains(&name.as_str()) {
            self.methods.insert(name);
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
            Item::Fn(node) => (Some(&node.sig.generics), Some(&node.sig)),
            Item::Impl(node) => (Some(&node.generics), None),
            Item::Trait(node) => (Some(&node.generics), None),
            _ => (None, None),
        };
        self.inside(generics, function, |checker| {
            visit::visit_item(checker, item)
        });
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
            ImplItem::Const(node) => self.initializer("const", &node.ident, &node.expr),
            _ => {}
        }
        let signature = match item {
            ImplItem::Fn(node) => Some(&node.sig),
            _ => None,
        };
        let generics = signature.map(|signature| &signature.generics);
        self.inside(generics, signature, |checker| {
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
        let signature = match item {
            TraitItem::Fn(node) => Some(&node.sig),
            _ => None,
        };
        let generics = signature.map(|signature| &signature.generics);
        self.inside(generics, signature, |checker| {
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
        self.report("R401", "`unsafe` block", node.unsafe_token.span());
        visit::visit_expr_unsafe(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        match name.as_str() {
            "wait_timeout" | "wait_timeout_while" | "wait_timeout_ms" => {
                self.report(
                    "R203",
                    format!("`.{name}(..)`, if this is a `Condvar`"),
                    node.method.span(),
                );
            }
            "read_volatile" => self.report("R114", "`.read_volatile()`", node.method.span()),
            // A method of the crate's own by one of these names isn't the library's.
            _ if self.declared.methods.contains(&name) => {}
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
        self.macro_call(&name, node.path.span(), &node.tokens);
        // Most macros take expressions, so read them as code where that works.
        let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
        match node.parse_body_with(parser) {
            Ok(arguments) if name != "macro_rules" => {
                for argument in &arguments {
                    self.visit_expr(argument);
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
        let macros = HashSet::new();
        let mut declared = Declared::default();
        declared.visit_file(&file);
        let mut checker = Checker {
            file: "src/lib.rs",
            scopes: vec![Scope::default()],
            macros: &macros,
            findings: Vec::new(),
            erased: 0,
            env_names: Vec::new(),
            needs_const_eval: false,
            tests: 0,
            std_hashes: std_hashes(&file),
            std_names: std_names(&file),
            declared: &declared,
            functions: Vec::new(),
            params: Vec::new(),
        };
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
        // A `dyn` as the target of a `Deref` is another matter, which no rule is about.
        assert_eq!(
            rules(
                "trait Shape {} struct Holds(Box<dyn Shape>); impl std::ops::Deref for Holds { type Target = dyn Shape; fn deref(&self) -> &dyn Shape { &*self.0 } }"
            ),
            [""; 0]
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
            "impl AsMut<str> for Name { fn as_mut(&mut self) -> &mut str { &mut self.0 } }",
        ];
        for one in refused {
            assert_eq!(rules(&format!("{name} {one}")), ["R119"], "{one}");
        }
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
}
