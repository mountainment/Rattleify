//! Walks a crate's modules and checks its code against the rules.
//!
//! The walk follows `mod` declarations from each target's root, as rustc
//! does, and leaves out whatever a `cfg` erases on Rattle's target. All the
//! checks read syntax only: nothing here knows a type.

use crate::cfg::{self, Gate};
use crate::model::{Finding, Stats};
use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use std::collections::HashSet;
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
        let unsized_self = match &*node.self_ty {
            syn::Type::Slice(_) => Some("[T]"),
            syn::Type::Path(self_path) if self_path.path.is_ident("str") => Some("str"),
            _ => None,
        };
        if let Some(target) = unsized_self {
            self.report(
                "R602",
                format!("`impl {name} for {target}`"),
                node.self_ty.span(),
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
        visit::visit_item(self, item);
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
        visit::visit_impl_item(self, item);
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
        visit::visit_trait_item(self, item);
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
            _ => {}
        }
        visit::visit_expr_method_call(self, node);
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
}
