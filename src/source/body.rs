//! What a function's own code says about the names in it: the types of its variables,
//! which of them come from a parameter with a bound, and what its blocks declare.

use super::facts::{given_as_impl, own_bounds};
use super::{Named, peeled, shown};
use proc_macro2::{TokenStream, TokenTree};
use std::collections::{HashMap, HashSet};
use syn::visit::{self, Visit};
use syn::{Expr, Item, Pat, UseTree};

/// What is known of a variable.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Local {
    /// Its type, as the code writes it.
    Type(String),
    /// A function, or a pointer to one.
    Function,
    Other,
}

/// The function around the code being checked.
#[derive(Default)]
pub(super) struct Body {
    /// The variables that the function gives one meaning.
    locals: HashMap<String, Local>,
    /// The variables whose type is a parameter of the function's own, or that come from
    /// one, each with the traits that bound it.
    bounded: HashMap<String, Vec<String>>,
    /// What the function's blocks import and declare.
    pub(super) declares: HashSet<String>,
    /// The trait that this is a method of.
    pub(super) of: Option<String>,
    pub(super) is_unsafe: bool,
}

impl Body {
    /// Reads a function. `is_function` says whether an expression names one.
    pub(super) fn of(
        signature: &syn::Signature,
        block: Option<&syn::Block>,
        of: Option<String>,
        is_function: impl Fn(&Expr) -> bool,
    ) -> Body {
        let mut reader = Reader {
            bound: Vec::new(),
            bounded: HashMap::new(),
            declares: HashSet::new(),
            is_function: &is_function,
        };
        let own = own_bounds(signature);
        for input in &signature.inputs {
            let syn::FnArg::Typed(input) = input else {
                continue;
            };
            reader.visit_pat_type(input);
            let Pat::Ident(name) = &*input.pat else {
                continue;
            };
            let mut named = Named(Vec::new());
            named.visit_type(&input.ty);
            let mut traits = given_as_impl(&input.ty).unwrap_or_default();
            for (param, bounds) in &own {
                if param.as_ref().is_some_and(|param| named.0.contains(param)) {
                    traits.extend(bounds.iter().cloned());
                }
            }
            if !traits.is_empty() {
                reader.bounded.insert(name.ident.to_string(), traits);
            }
        }
        if let Some(block) = block {
            reader.visit_block(block);
        }
        let mut locals = HashMap::new();
        for (name, local) in reader.bound {
            // A name with two meanings has none that text alone can tell.
            locals
                .entry(name)
                .and_modify(|known| *known = Local::Other)
                .or_insert(local);
        }
        Body {
            locals,
            bounded: reader.bounded,
            declares: reader.declares,
            of,
            is_unsafe: matches!(signature.safety, syn::Safety::Unsafe(_)),
        }
    }

    /// What is known of the variable that an expression names.
    pub(super) fn local(&self, expr: &Expr) -> Option<&Local> {
        match peeled(expr) {
            Expr::Path(path) if path.qself.is_none() => {
                self.locals.get(&path.path.get_ident()?.to_string())
            }
            _ => None,
        }
    }

    /// The bounds of the parameter that an expression comes from.
    pub(super) fn bounds(&self, expr: &Expr) -> Option<&[String]> {
        self.bounded.get(&root(expr)?).map(Vec::as_slice)
    }
}

/// The variable that an expression starts from: `s` in `&mut s` and in `s.seq().next()`.
fn root(expr: &Expr) -> Option<String> {
    match peeled(expr) {
        Expr::Path(path) if path.qself.is_none() => path.path.get_ident().map(|it| it.to_string()),
        Expr::Reference(reference) => root(&reference.expr),
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Deref(_)) => root(&unary.expr),
        Expr::MethodCall(call) => root(&call.receiver),
        Expr::Try(tried) => root(&tried.expr),
        _ => None,
    }
}

struct Reader<'a> {
    bound: Vec<(String, Local)>,
    bounded: HashMap<String, Vec<String>>,
    declares: HashSet<String>,
    is_function: &'a dyn Fn(&Expr) -> bool,
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_pat_type(&mut self, node: &'ast syn::PatType) {
        let mut ty = &*node.ty;
        while let syn::Type::Paren(inner) = ty {
            ty = &inner.elem;
        }
        match &*node.pat {
            Pat::Ident(name) if name.subpat.is_none() => {
                let local = match ty {
                    syn::Type::FnPtr(_) => Local::Function,
                    syn::Type::Infer(_) => Local::Other,
                    _ => Local::Type(shown(ty)),
                };
                self.bounded.remove(&name.ident.to_string());
                self.bound.push((name.ident.to_string(), local));
            }
            pat => self.visit_pat(pat),
        }
    }

    fn visit_local(&mut self, node: &'ast syn::Local) {
        let value = node.init.as_ref().map(|init| &*init.expr);
        if let (Pat::Ident(name), Some(value)) = (&node.pat, value) {
            let through_type = matches!(peeled(value), Expr::Cast(cast) if matches!(&*cast.ty, syn::Type::FnPtr(_)));
            let local = match through_type || (self.is_function)(value) {
                true => Local::Function,
                false => Local::Other,
            };
            let name = name.ident.to_string();
            self.bound.push((name.clone(), local));
            let from = match matches!(peeled(value), Expr::MethodCall(_) | Expr::Try(_)) {
                true => root(value).and_then(|root| self.bounded.get(&root).cloned()),
                false => None,
            };
            match from {
                Some(bounds) => self.bounded.insert(name, bounds),
                None => self.bounded.remove(&name),
            };
        } else {
            self.visit_pat(&node.pat);
        }
        if let Some(init) = &node.init {
            visit::visit_local_init(self, init);
        }
    }

    fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
        let name = node.ident.to_string();
        self.bounded.remove(&name);
        self.bound.push((name, Local::Other));
        visit::visit_pat_ident(self, node);
    }

    // A nested item's own names aren't this function's.
    fn visit_item(&mut self, item: &'ast Item) {
        declared_by(item, &mut self.declares);
    }

    // A macro can bind any name that it is given.
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        super::bound_in(node.tokens.clone(), &mut |name| {
            self.bound.push((name, Local::Other));
        });
    }
}

/// Adds the types and modules that an item brings into scope where it is.
pub(super) fn declared_by(item: &Item, names: &mut HashSet<String>) {
    fn used(tree: &UseTree, names: &mut HashSet<String>, parent: Option<String>) {
        match tree {
            UseTree::Path(path) => used(&path.tree, names, Some(path.ident.to_string())),
            UseTree::Name(name) if name.ident == "self" => names.extend(parent),
            UseTree::Name(name) => {
                names.insert(name.ident.to_string());
            }
            UseTree::Rename(rename) => {
                names.insert(rename.rename.to_string());
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    used(tree, names, parent.clone());
                }
            }
            UseTree::Glob(_) => {}
        }
    }
    let name = match item {
        Item::Use(node) => return used(&node.tree, names, None),
        Item::Struct(node) => &node.ident,
        Item::Enum(node) => &node.ident,
        Item::Union(node) => &node.ident,
        Item::Type(node) => &node.ident,
        Item::Trait(node) => &node.ident,
        Item::Mod(node) => &node.ident,
        _ => return,
    };
    names.insert(name.to_string());
}

/// The types that a module's own items bring into scope, and whether a glob may add any.
#[derive(Default)]
pub(super) struct Module {
    pub(super) names: HashSet<String>,
    pub(super) glob: bool,
}

impl Module {
    pub(super) fn of(items: &[Item]) -> Module {
        fn globs(tree: &UseTree) -> bool {
            match tree {
                UseTree::Path(path) => globs(&path.tree),
                UseTree::Group(group) => group.items.iter().any(globs),
                UseTree::Glob(_) => true,
                _ => false,
            }
        }
        let mut module = Module::default();
        for item in items {
            declared_by(item, &mut module.names);
            // A macro may expand to any item.
            module.glob |= match item {
                Item::Use(node) => globs(&node.tree),
                Item::Macro(node) => {
                    node.ident.is_none() && !node.mac.path.is_ident("thread_local")
                }
                _ => false,
            };
        }
        module
    }
}

/// The first name of each path in a type.
pub(super) fn first_names(ty: &syn::Type) -> Vec<String> {
    struct First(Vec<String>);
    impl<'ast> Visit<'ast> for First {
        fn visit_type_path(&mut self, node: &'ast syn::TypePath) {
            if node.qself.is_none()
                && node.path.leading_colon.is_none()
                && let Some(first) = node.path.segments.first()
            {
                self.0.push(first.ident.to_string());
            }
            visit::visit_type_path(self, node);
        }
    }
    let mut first = First(Vec::new());
    first.visit_type(ty);
    first.0
}

/// The name and the type of each key that a `thread_local!` declares.
pub(super) fn keys(tokens: &TokenStream) -> Vec<(syn::Ident, syn::Type)> {
    let parser = |input: syn::parse::ParseStream| {
        let mut keys = Vec::new();
        while !input.is_empty() {
            input.call(syn::Attribute::parse_outer)?;
            input.parse::<syn::Visibility>()?;
            input.parse::<syn::Token![static]>()?;
            let name: syn::Ident = input.parse()?;
            input.parse::<syn::Token![:]>()?;
            keys.push((name, input.parse()?));
            // The value: what it is doesn't matter here.
            while !input.is_empty() && !input.peek(syn::Token![;]) {
                input.parse::<TokenTree>()?;
            }
            input.parse::<Option<syn::Token![;]>>()?;
        }
        Ok(keys)
    };
    syn::parse::Parser::parse2(parser, tokens.clone()).unwrap_or_default()
}
