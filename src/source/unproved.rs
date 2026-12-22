//! Checks for code that builds, but that Rattle can't generate a proof for yet. Its
//! README on proof terms lists them under "What is unsupported".

use super::{Checker, peeled, shown};
use proc_macro2::{Ident, Span, TokenStream};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Lit};

/// The library's cells that a type of the crate's own can hold.
const CELLS: &[&str] = &["Cell", "OnceCell", "RefCell", "UnsafeCell"];

/// The library's types that own something, or that a proof treats so.
const OWNERS: &[&str] = &["BTreeMap", "Cell", "Mutex", "RefCell", "String", "Vec"];

/// The library's types that a proof gives a ghost parameter, by their path below `std`.
const HANDLES: &[&str] = &[
    "fs::File",
    "net::TcpListener",
    "net::TcpStream",
    "net::UdpSocket",
];

/// A type without the parentheses and the arrays around it.
fn element(ty: &syn::Type) -> &syn::Type {
    match ty {
        syn::Type::Paren(inner) => element(&inner.elem),
        syn::Type::Group(inner) => element(&inner.elem),
        syn::Type::Array(array) => element(&array.elem),
        _ => ty,
    }
}

/// The last name of a path that is a type.
fn last_of(ty: &syn::Type) -> Option<&syn::PathSegment> {
    match ty {
        syn::Type::Path(path) if path.qself.is_none() => path.path.segments.last(),
        _ => None,
    }
}

impl Checker<'_> {
    /// Whether a type is one of the crate's structs and a field, or a field of a field,
    /// has a type that this accepts.
    fn struct_holds(&self, ty: &syn::Type, accept: &dyn Fn(&syn::Type) -> bool) -> bool {
        fn within(
            checker: &Checker,
            ty: &syn::Type,
            accept: &dyn Fn(&syn::Type) -> bool,
            depth: usize,
        ) -> bool {
            let Some(last) = last_of(element(ty)) else {
                return false;
            };
            let Some(fields) = checker.facts.fields(&last.ident.to_string()) else {
                return false;
            };
            depth > 0
                && fields
                    .iter()
                    .any(|ty| accept(element(ty)) || within(checker, ty, accept, depth - 1))
        }
        within(self, ty, accept, 6)
    }

    /// Whether a type's last name is one of the library's, and not one of the crate's own.
    fn is_one_of(&self, ty: &syn::Type, names: &[&str]) -> bool {
        last_of(ty).is_some_and(|last| {
            let name = last.ident.to_string();
            names.contains(&name.as_str()) && !self.declared.types.contains(&name)
        })
    }

    /// Checks a static whose type is the crate's own and holds a cell.
    pub(super) fn static_with_cell(&mut self, node: &syn::ItemStatic) {
        if matches!(node.mutability, syn::StaticMutability::Mut(_)) {
            return;
        }
        if self.struct_holds(&node.ty, &|ty| self.is_one_of(ty, CELLS)) {
            let message = format!(
                "`static {}`, whose `{}` holds a cell",
                node.ident,
                shown(&node.ty)
            );
            self.report("R409", message, node.ident.span());
        }
    }

    /// Checks a constant whose type holds a raw pointer or a `MaybeUninit`.
    pub(super) fn constant_with_pointer(&mut self, name: &Ident, ty: &syn::Type) {
        let holds = |ty: &syn::Type| {
            matches!(ty, syn::Type::Ptr(_)) || self.is_one_of(ty, &["MaybeUninit"])
        };
        if holds(element(ty)) || self.struct_holds(ty, &holds) {
            self.report(
                "R410",
                format!("`const {name}: {}`", shown(ty)),
                name.span(),
            );
        }
    }

    /// Whether the code around is unsafe, which another rule reports as a whole.
    fn in_unsafe(&self) -> bool {
        self.unsafe_blocks > 0 || self.body().is_some_and(|body| body.is_unsafe)
    }

    /// Checks `addr_of!(place)` and `&raw const place`. `mutable` is for the other forms.
    pub(super) fn raw_borrow(&mut self, place: &Expr, mutable: bool, text: &str, span: Span) {
        // A variable starts in lowercase, unlike a static, whose address needs no proof.
        fn starts_at_variable(place: &Expr) -> bool {
            match peeled(place) {
                Expr::Path(path) => path.path.get_ident().is_some_and(|name| {
                    name.to_string()
                        .starts_with(|first: char| first.is_lowercase() || first == '_')
                }),
                Expr::Field(field) => starts_at_variable(&field.base),
                Expr::Index(index) => starts_at_variable(&index.expr),
                Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Deref(_)) => {
                    starts_at_variable(&unary.expr)
                }
                _ => false,
            }
        }
        // `&raw const *x` is the `x` that was there.
        let whole = matches!(peeled(place), Expr::Unary(_)) && !mutable;
        if !self.in_unsafe() && !whole && starts_at_variable(place) {
            self.report("R411", format!("`{text}`"), span);
        }
    }

    /// Checks a cast to a raw pointer: from a `&mut`, or from a number.
    pub(super) fn cast_to_pointer(&mut self, node: &syn::ExprCast) {
        if self.in_unsafe() {
            return;
        }
        let from = peeled(&node.expr);
        let said = self.said_type(from);
        let said = said.as_deref().unwrap_or_default();
        let number = matches!(from, Expr::Lit(literal) if matches!(literal.lit, Lit::Int(_)))
            || said == "usize"
            || matches!(from, Expr::Path(path) if path.path.get_ident().is_some_and(|name| {
                self.facts.constant_is(&name.to_string(), |ty| shown(ty) == "usize")
            }));
        let exclusive = matches!(from, Expr::Reference(reference) if reference.mutability.is_some())
            || (matches!(from, Expr::Path(_)) && said.starts_with("&") && {
                matches!(syn::parse_str::<syn::Type>(said), Ok(syn::Type::Reference(reference))
                    if reference.mutability.is_some())
            });
        if number || exclusive {
            self.report("R411", format!("`{}`", shown(node)), node.as_token.span());
        }
    }

    /// Checks the types of a `thread_local!`.
    pub(super) fn key_types(&mut self, tokens: &TokenStream) {
        for (key, ty) in super::body::keys(tokens) {
            if let Some(what) = self.unstated(&ty, true, 6) {
                self.report("R412", format!("`{key}`, which holds {what}"), ty.span());
            }
        }
    }

    /// What in a thread local's type a proof can't state. A pointer to a function is fine
    /// inside a struct of the crate's own, so `direct` says that this isn't in one.
    fn unstated(&self, ty: &syn::Type, direct: bool, depth: usize) -> Option<String> {
        let depth = depth.checked_sub(1)?;
        match ty {
            syn::Type::Paren(inner) => self.unstated(&inner.elem, direct, depth),
            syn::Type::Array(array) => self.unstated(&array.elem, direct, depth),
            syn::Type::Tuple(tuple) => tuple
                .elems
                .iter()
                .find_map(|ty| self.unstated(ty, direct, depth)),
            syn::Type::FnPtr(_) if direct => Some("a function pointer".into()),
            syn::Type::Path(path) if path.qself.is_none() => {
                if self
                    .library_type(&path.path)
                    .is_some_and(|below| HANDLES.contains(&below.as_str()))
                {
                    return Some(format!("a `{}`", shown(path)));
                }
                let last = path.path.segments.last()?;
                let name = last.ident.to_string();
                if let syn::PathArguments::AngleBracketed(arguments) = &last.arguments {
                    for argument in &arguments.args {
                        let syn::GenericArgument::Type(ty) = argument else {
                            continue;
                        };
                        let owned = matches!(name.as_str(), "Box" | "Rc")
                            && matches!(ty, syn::Type::TraitObject(_));
                        if owned {
                            return Some(format!("a `{}`", shown(path)));
                        }
                        if let Some(what) = self.unstated(ty, direct, depth) {
                            return Some(what);
                        }
                    }
                }
                self.facts
                    .fields(&name)?
                    .iter()
                    .find_map(|ty| self.unstated(ty, false, depth))
            }
            _ => None,
        }
    }

    /// Checks `[const { Vec::new() }; 4]` and `[EMPTY; 4]`.
    pub(super) fn repeat(&mut self, node: &syn::ExprRepeat) {
        if self.in_static {
            return;
        }
        let owns = match peeled(&node.expr) {
            Expr::Const(value) => match value.block.stmts.as_slice() {
                [syn::Stmt::Expr(value, None)] => self.makes_owner(value),
                _ => false,
            },
            Expr::Path(path) => path.path.get_ident().is_some_and(|name| {
                self.facts
                    .constant_is(&name.to_string(), |ty| self.is_one_of(ty, OWNERS))
            }),
            _ => false,
        };
        if owns {
            self.report("R413", format!("`{}`", shown(node)), node.expr.span());
        }
    }

    /// Whether an expression makes a value of a type that owns something.
    fn makes_owner(&self, value: &Expr) -> bool {
        match peeled(value) {
            Expr::Call(call) => match peeled(&call.func) {
                Expr::Path(callee) => match &callee.path.segments.iter().collect::<Vec<_>>()[..] {
                    [.., of, method] => {
                        let of = of.ident.to_string();
                        method.ident == "new"
                            && OWNERS.contains(&of.as_str())
                            && !self.declared.types.contains(&of)
                    }
                    _ => false,
                },
                _ => false,
            },
            Expr::Struct(made) => made.path.get_ident().is_some_and(|name| {
                self.facts
                    .fields(&name.to_string())
                    .is_some_and(|fields| fields.iter().any(|ty| self.is_one_of(ty, OWNERS)))
            }),
            _ => false,
        }
    }

    /// Checks the const arguments in the type of a field or of a closure's parameter. One
    /// behind a reference is fine in a field.
    pub(super) fn wide_arguments(&mut self, ty: &syn::Type, through_references: bool) {
        struct Arguments<'t> {
            through_references: bool,
            /// Each argument with its type's name and its position, lifetimes aside.
            found: Vec<(String, usize, &'t syn::GenericArgument)>,
        }
        impl<'t> Visit<'t> for Arguments<'t> {
            fn visit_path_segment(&mut self, node: &'t syn::PathSegment) {
                if let syn::PathArguments::AngleBracketed(arguments) = &node.arguments {
                    let arguments = arguments
                        .args
                        .iter()
                        .filter(|argument| !matches!(argument, syn::GenericArgument::Lifetime(_)));
                    for (position, argument) in arguments.enumerate() {
                        self.found
                            .push((node.ident.to_string(), position, argument));
                    }
                }
                visit::visit_path_segment(self, node);
            }
            fn visit_type_reference(&mut self, node: &'t syn::TypeReference) {
                if self.through_references {
                    visit::visit_type_reference(self, node);
                }
            }
            fn visit_type_fn_ptr(&mut self, _: &'t syn::TypeFnPtr) {}
            fn visit_type_ptr(&mut self, _: &'t syn::TypePtr) {}
        }
        let mut arguments = Arguments {
            through_references,
            found: Vec::new(),
        };
        arguments.visit_type(ty);
        for (of, position, argument) in arguments.found {
            let value = match argument {
                syn::GenericArgument::Const(value) => self.facts.number(value),
                // A constant's name reads as a type.
                syn::GenericArgument::Type(syn::Type::Path(path)) if path.qself.is_none() => {
                    let value = Expr::Path(syn::ExprPath {
                        attrs: Vec::new(),
                        qself: None,
                        path: path.path.clone(),
                    });
                    self.facts.number(&value)
                }
                _ => None,
            };
            let wide = value.is_some_and(|value| {
                value > i128::from(u32::MAX)
                    || (value < 0
                        && matches!(self.facts.const_param(&of, position), Some("i64" | "isize")))
            });
            if wide {
                let message = format!("`{}` as an argument of `{of}`", shown(argument));
                self.report("R414", message, argument.span());
            }
        }
    }

    /// Checks a method call in a generic method of a trait: one that needs a generic
    /// method of its own bound, which leads back to it.
    pub(super) fn trait_loop_by_method(&mut self, node: &syn::ExprMethodCall) {
        let found = self.body().and_then(|body| {
            let of = body.of.as_ref()?;
            let method = node.method.to_string();
            let needed = body
                .bounds(&node.receiver)
                .and_then(|bounds| self.facts.method_bounds(self.declared, bounds, &method));
            // `self.as_str().write(sink)` calls the impl for `str`, which is a function.
            let is_text = matches!(peeled(&node.receiver), Expr::MethodCall(text)
                if text.method == "as_str" || text.method == "as_slice");
            let handed = node
                .args
                .iter()
                .any(|argument| body.bounds(argument).is_some());
            let leads = needed.is_some_and(|it| self.facts.leads_to(self.declared, it, of))
                || (is_text && handed && {
                    let bounds = self.facts.text_method_bounds(&method);
                    bounds.is_some_and(|it| self.facts.needs(self.declared, it, of))
                });
            leads.then(|| format!("`.{method}(..)` in a generic method of `{of}`"))
        });
        if let Some(message) = found {
            self.report("R408", message, node.method.span());
        }
    }

    /// The same for a call of a function that is handed such a parameter.
    pub(super) fn trait_loop_by_call(&mut self, node: &syn::ExprCall) {
        let Expr::Path(callee) = peeled(&node.func) else {
            return;
        };
        let found = self.body().and_then(|body| {
            let of = body.of.as_ref()?;
            let given = node
                .args
                .iter()
                .find_map(|argument| body.bounds(argument))?;
            let segments = &callee.path.segments;
            let last = segments.last()?.ident.to_string();
            let leads = match segments.len() {
                1 => {
                    let all = self.facts.function_bounds(&last);
                    !all.is_empty()
                        && all.iter().all(|bounds| {
                            bounds.iter().any(|bound| given.contains(bound))
                                && self.facts.needs(self.declared, bounds, of)
                        })
                }
                // `Ser::ser(value, self)`, with the parameter as its `self`.
                2 if self
                    .declared
                    .traits
                    .contains_key(&segments[0].ident.to_string()) =>
                {
                    let bounds = body.bounds(node.args.first()?)?;
                    self.facts
                        .method_bounds(self.declared, bounds, &last)
                        .is_some_and(|needed| self.facts.leads_to(self.declared, needed, of))
                }
                _ => false,
            };
            leads.then(|| format!("`{}(..)` in a generic method of `{of}`", shown(callee)))
        });
        if let Some(message) = found {
            self.report("R408", message, callee.path.span());
        }
    }

    /// Whether a constant's value borrows something that holds a named `&str` or `&[T]`,
    /// as in `&[("a", A)]`.
    pub(super) fn borrows_named_text(&self, value: &Expr) -> bool {
        struct Borrows<'c, 'a>(&'c Checker<'a>, bool);
        impl Borrows<'_, '_> {
            fn holds(&self, expr: &Expr) -> bool {
                match peeled(expr) {
                    Expr::Array(array) => array.elems.iter().any(|it| self.holds(it)),
                    Expr::Tuple(tuple) => tuple.elems.iter().any(|it| self.holds(it)),
                    Expr::Struct(made) => made.fields.iter().any(|it| self.holds(&it.expr)),
                    Expr::Call(call) => call.args.iter().any(|it| self.holds(it)),
                    // `&*A` is `A`.
                    Expr::Reference(reference) => match peeled(&reference.expr) {
                        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Deref(_)) => {
                            self.holds(&unary.expr)
                        }
                        _ => false,
                    },
                    Expr::Path(path) if path.qself.is_none() => {
                        let facts = self.0.facts;
                        let is_text =
                            |name: &str| facts.constant_is(name, |ty| facts.is_text_or_slice(ty));
                        let segments = &path.path.segments;
                        segments.last().is_some_and(|last| {
                            is_text(&last.ident.to_string())
                                || (segments.len() > 1 && is_text(&format!("::{}", last.ident)))
                        })
                    }
                    _ => false,
                }
            }
        }
        impl<'ast> Visit<'ast> for Borrows<'_, '_> {
            fn visit_expr_reference(&mut self, node: &'ast syn::ExprReference) {
                self.1 |= !matches!(peeled(&node.expr), Expr::Path(_)) && self.holds(&node.expr);
                visit::visit_expr_reference(self, node);
            }
            fn visit_item(&mut self, _: &'ast syn::Item) {}
        }
        let mut borrows = Borrows(self, false);
        borrows.visit_expr(value);
        borrows.1
    }
}
