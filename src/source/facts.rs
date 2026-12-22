//! What a crate's own declarations say, for the rules that need more than one line of
//! code: the types of its constants, the fields of its structs, and which of its traits'
//! methods are generic.
//!
//! Two items can have one name, in two modules or under two `cfg`s. Each fact keeps
//! them all, and an answer holds only if it does for every one.

use super::{Declared, bound_names, peeled};
use proc_macro2::{TokenStream, TokenTree};
use std::collections::{HashMap, HashSet};
use syn::visit::{self, Visit};
use syn::{Expr, Item, TraitItem, UnOp};

#[derive(Default)]
pub(super) struct Facts {
    /// The type and the value of each constant.
    constants: HashMap<String, Vec<(syn::Type, Expr)>>,
    /// The types of each struct's fields.
    structs: HashMap<String, Vec<Vec<syn::Type>>>,
    /// What each `type` item stands for.
    aliases: HashMap<String, Vec<syn::Type>>,
    /// The types of a struct's or an enum's const parameters by their position among its
    /// arguments, lifetimes aside.
    const_params: HashMap<String, Vec<Vec<Option<String>>>>,
    /// Each trait's generic methods, with the traits that bound their own parameters.
    generic_methods: HashMap<String, HashMap<String, Vec<String>>>,
    /// The traits with an impl for `str` or a slice, whose methods Rattle takes as plain
    /// functions.
    for_text: HashSet<String>,
    /// The traits that bound each free function's own parameters.
    functions: HashMap<String, Vec<Vec<String>>>,
    /// The crate's structs and enums that have an `impl From<..>`.
    from: HashSet<String>,
    /// Those that may have a `try_from` of their own.
    try_from: HashSet<String>,
    /// A macro of the crate names `TryFrom`, so it may write an impl.
    try_from_in_macro: bool,
    /// The crate's macros that write a `#[test]`.
    test_macros: HashSet<String>,
}

impl Facts {
    /// Whether every constant of this name has a type that this accepts, and there is one.
    pub(super) fn constant_is(&self, name: &str, accept: impl Fn(&syn::Type) -> bool) -> bool {
        self.constants
            .get(name)
            .is_some_and(|all| all.iter().all(|(ty, _)| accept(ty)))
    }

    /// The fields of the crate's one struct of this name.
    pub(super) fn fields(&self, name: &str) -> Option<&[syn::Type]> {
        match self.structs.get(name)?.as_slice() {
            [fields] => Some(fields),
            _ => None,
        }
    }

    /// Whether a type is a `&str` or a `&[T]`, or a `type` item for one.
    pub(super) fn is_text_or_slice(&self, ty: &syn::Type) -> bool {
        match ty {
            syn::Type::Paren(inner) => self.is_text_or_slice(&inner.elem),
            syn::Type::Group(inner) => self.is_text_or_slice(&inner.elem),
            syn::Type::Reference(reference) => match &*reference.elem {
                syn::Type::Slice(_) => true,
                syn::Type::Path(path) => path.path.is_ident("str"),
                _ => false,
            },
            syn::Type::Path(path) => path
                .path
                .get_ident()
                .and_then(|name| self.aliases.get(&name.to_string()))
                .is_some_and(|all| {
                    // One that stands for another by its own name would never end.
                    all.iter().all(|ty| {
                        matches!(ty, syn::Type::Reference(_)) && self.is_text_or_slice(ty)
                    })
                }),
            _ => false,
        }
    }

    /// The type of the const parameter that a type takes at this position.
    pub(super) fn const_param(&self, name: &str, position: usize) -> Option<&str> {
        match self.const_params.get(name)?.as_slice() {
            [params] => params.get(position)?.as_deref(),
            _ => None,
        }
    }

    /// Whether `T::try_from` of this type of the crate can only be the one that Rust
    /// gives to each type that has a `From`.
    pub(super) fn only_from(&self, name: &str) -> bool {
        self.from.contains(name)
            && !self.try_from.contains(name)
            && !self.try_from_in_macro
            && !self.aliases.contains_key(name)
    }

    /// Whether this macro of the crate's own writes a `#[test]`.
    pub(super) fn makes_tests(&self, name: &str) -> bool {
        self.test_macros.contains(name)
    }

    /// The traits that bound the parameters of the crate's free functions of this name.
    pub(super) fn function_bounds(&self, name: &str) -> &[Vec<String>] {
        self.functions.get(name).map_or(&[], Vec::as_slice)
    }

    /// The bounds of a generic method of one of these traits, or of one that they lead to
    /// by a supertrait or an associated type.
    pub(super) fn method_bounds(
        &self,
        declared: &Declared,
        traits: &[String],
        method: &str,
    ) -> Option<&[String]> {
        parts_of(declared, traits)
            .iter()
            .find_map(|of| self.generic_methods.get(of)?.get(method).map(Vec::as_slice))
    }

    /// The bounds of a generic method that a trait's impl for `str` or a slice has.
    pub(super) fn text_method_bounds(&self, method: &str) -> Option<&[String]> {
        self.for_text.iter().find_map(|of| {
            let bounds = self.generic_methods.get(of)?.get(method)?;
            Some(bounds.as_slice())
        })
    }

    /// Whether a generic method that is bounded by these traits leads to the generic
    /// methods of `target`: by its bounds, by the generic methods of those, and so on.
    pub(super) fn leads_to(&self, declared: &Declared, traits: &[String], target: &str) -> bool {
        let mut seen: Vec<String> = Vec::new();
        let mut next = parts_of(declared, traits);
        while let Some(current) = next.pop() {
            if current == target {
                return true;
            }
            if seen.contains(&current) {
                continue;
            }
            for bounds in self.generic_methods.get(&current).into_iter().flatten() {
                next.extend(parts_of(declared, bounds.1));
            }
            seen.push(current);
        }
        false
    }

    /// Whether a function that is bounded by these traits needs, by a generic method of
    /// one, the generic methods of `target`.
    pub(super) fn needs(&self, declared: &Declared, traits: &[String], target: &str) -> bool {
        parts_of(declared, traits).iter().any(|of| {
            self.generic_methods
                .get(of)
                .into_iter()
                .flatten()
                .any(|(_, bounds)| self.leads_to(declared, bounds, target))
        })
    }

    /// The value of an expression that is only numbers, constants and arithmetic.
    pub(super) fn number(&self, expr: &Expr) -> Option<i128> {
        self.number_within(expr, 8)
    }

    fn number_within(&self, expr: &Expr, depth: usize) -> Option<i128> {
        let depth = depth.checked_sub(1)?;
        let only = |block: &syn::Block| match block.stmts.as_slice() {
            [syn::Stmt::Expr(value, None)] => self.number_within(value, depth),
            _ => None,
        };
        match peeled(expr) {
            Expr::Lit(literal) => match &literal.lit {
                syn::Lit::Int(number) => number.base10_parse().ok(),
                _ => None,
            },
            Expr::Block(block) => only(&block.block),
            Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => {
                self.number_within(&unary.expr, depth)?.checked_neg()
            }
            Expr::Binary(binary) => {
                let left = self.number_within(&binary.left, depth)?;
                let right = self.number_within(&binary.right, depth)?;
                match binary.op {
                    syn::BinOp::Add(_) => left.checked_add(right),
                    syn::BinOp::Sub(_) => left.checked_sub(right),
                    syn::BinOp::Mul(_) => left.checked_mul(right),
                    syn::BinOp::BitOr(_) => Some(left | right),
                    syn::BinOp::Shl(_) => {
                        // Past a number's own bits Rust refuses it, so it stands for none.
                        let shift = u32::try_from(right).ok().filter(|shift| *shift < 64)?;
                        left.checked_mul(1 << shift)
                    }
                    _ => None,
                }
            }
            Expr::Path(path) => {
                let name = path.path.get_ident()?.to_string();
                match self.constants.get(&name)?.as_slice() {
                    [(_, value)] => self.number_within(value, depth),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn data(&mut self, name: String, generics: &syn::Generics, attrs: &[syn::Attribute]) {
        let params = generics
            .params
            .iter()
            .filter_map(|param| match param {
                syn::GenericParam::Type(_) => Some(None),
                syn::GenericParam::Const(param) => Some(Some(super::shown(&param.ty))),
                _ => None,
            })
            .collect();
        self.const_params
            .entry(name.clone())
            .or_default()
            .push(params);
        // A derive that isn't built in, as `num_enum`'s, may write a `TryFrom`.
        if super::derived(&super::flatten(attrs))
            .iter()
            .any(|derive| !super::BUILTIN_DERIVES.contains(&derive.as_str()))
        {
            self.try_from.insert(name);
        }
    }
}

/// These traits, and those that they lead to by a supertrait or an associated type.
fn parts_of(declared: &Declared, traits: &[String]) -> Vec<String> {
    let mut all = traits.to_vec();
    let mut position = 0;
    while let Some(current) = all.get(position).cloned() {
        for part in declared.parts.get(&current).into_iter().flatten() {
            if !all.contains(part) {
                all.push(part.clone());
            }
        }
        position += 1;
    }
    all
}

/// The traits that bound each type parameter of a function's own, `impl Trait` included.
pub(super) fn own_bounds(signature: &syn::Signature) -> Vec<(Option<String>, Vec<String>)> {
    let mut bounds: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for param in signature.generics.type_params() {
        let name = param.ident.to_string();
        let mut traits: Vec<String> = bound_names(&param.bounds).collect();
        let clauses = signature.generics.where_clause.iter();
        for predicate in clauses.flat_map(|clause| &clause.predicates) {
            if let syn::WherePredicate::Type(predicate) = predicate
                && matches!(&predicate.bounded_ty, syn::Type::Path(ty) if ty.path.is_ident(&name))
            {
                traits.extend(bound_names(&predicate.bounds));
            }
        }
        bounds.push((Some(name), traits));
    }
    for input in &signature.inputs {
        if let syn::FnArg::Typed(input) = input
            && let Some(traits) = given_as_impl(&input.ty)
        {
            bounds.push((None, traits));
        }
    }
    bounds
}

/// The traits of an `impl Trait`, or of one behind a reference.
pub(super) fn given_as_impl(ty: &syn::Type) -> Option<Vec<String>> {
    match ty {
        syn::Type::ImplTrait(given) => Some(bound_names(&given.bounds).collect()),
        syn::Type::Reference(reference) => given_as_impl(&reference.elem),
        syn::Type::Paren(inner) => given_as_impl(&inner.elem),
        _ => None,
    }
}

fn names(tokens: TokenStream, name: &str) -> bool {
    tokens.into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => names(group.stream(), name),
        _ => false,
    })
}

/// Whether a macro's rules have a `#[test]` in them.
fn writes_test(tokens: TokenStream) -> bool {
    let mut after_hash = false;
    tokens.into_iter().any(|tree| match tree {
        TokenTree::Group(group) => {
            let is_test = after_hash && group.stream().to_string() == "test";
            after_hash = false;
            is_test || writes_test(group.stream())
        }
        TokenTree::Punct(punct) => {
            after_hash = punct.as_char() == '#';
            false
        }
        _ => {
            after_hash = false;
            false
        }
    })
}

impl<'ast> Visit<'ast> for Facts {
    fn visit_item(&mut self, item: &'ast Item) {
        match item {
            Item::Const(node) => self
                .constants
                .entry(node.ident.to_string())
                .or_default()
                .push(((*node.ty).clone(), (*node.expr).clone())),
            Item::Macro(node) => {
                if let Some(name) = &node.ident
                    && writes_test(node.mac.tokens.clone())
                {
                    self.test_macros.insert(name.to_string());
                }
            }
            Item::Type(node) => self
                .aliases
                .entry(node.ident.to_string())
                .or_default()
                .push((*node.ty).clone()),
            Item::Struct(node) => {
                let name = node.ident.to_string();
                let fields = node.fields.iter().map(|field| field.ty.clone()).collect();
                self.structs.entry(name.clone()).or_default().push(fields);
                self.data(name, &node.generics, &node.attrs);
            }
            Item::Enum(node) => self.data(node.ident.to_string(), &node.generics, &node.attrs),
            Item::Trait(node) => {
                let of = self.generic_methods.entry(node.ident.to_string());
                let methods = of.or_default();
                for item in &node.items {
                    if let TraitItem::Fn(method) = item {
                        let bounds = own_bounds(&method.sig);
                        if !bounds.is_empty() {
                            methods.insert(
                                method.sig.ident.to_string(),
                                bounds.into_iter().flat_map(|(_, traits)| traits).collect(),
                            );
                        }
                    }
                }
            }
            Item::Fn(node) => {
                let bounds = own_bounds(&node.sig);
                self.functions
                    .entry(node.sig.ident.to_string())
                    .or_default()
                    .push(bounds.into_iter().flat_map(|(_, traits)| traits).collect());
            }
            Item::Impl(node) => {
                let is_text = matches!(&*node.self_ty, syn::Type::Slice(_))
                    || matches!(&*node.self_ty, syn::Type::Path(own) if own.path.is_ident("str"));
                if is_text
                    && let Some((path, _)) = &node.trait_
                    && let Some(of) = path.segments.last()
                {
                    self.for_text.insert(of.ident.to_string());
                }
                if let syn::Type::Path(own) = &*node.self_ty
                    && let Some(own) = own.path.segments.last()
                {
                    let own = own.ident.to_string();
                    let of = node.trait_.as_ref();
                    let of = of.and_then(|(path, _)| path.segments.last());
                    match of.map(|of| of.ident.to_string()).as_deref() {
                        Some("From") => {
                            self.from.insert(own);
                        }
                        Some("TryFrom") => {
                            // One for a parameter, as in `impl<T> TryFrom<Raw> for T`, is
                            // for every type.
                            let open = node.generics.type_params().any(|param| param.ident == own);
                            self.try_from_in_macro |= open;
                            self.try_from.insert(own);
                        }
                        _ => {
                            let has = node.items.iter().any(|item| {
                                matches!(item, syn::ImplItem::Fn(method)
                                    if method.sig.ident == "try_from")
                            });
                            if has {
                                self.try_from.insert(own);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        visit::visit_item(self, item);
    }

    // An associated constant's name starts with `::`, since it is only used by a path.
    fn visit_impl_item_const(&mut self, node: &'ast syn::ImplItemConst) {
        self.constants
            .entry(format!("::{}", node.ident))
            .or_default()
            .push((node.ty.clone(), node.expr.clone()));
        visit::visit_impl_item_const(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        self.try_from_in_macro |= names(node.tokens.clone(), "TryFrom");
    }
}
