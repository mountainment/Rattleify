//! Checks for code that Rattle refuses and whose reason is somewhere else in the crate:
//! what a type implements, what a function's own block imports, what a variable holds.

use super::body::{Body, Local, first_names, keys};
use super::{Checker, Sizeless, peeled, shown};
use proc_macro2::{Ident, TokenStream};
use std::collections::HashSet;
use syn::spanned::Spanned;
use syn::{Expr, Lit};

/// The traits that a derive can ask of a field and that Rattle's library lacks for one of
/// its types, though Rust's has them: the type's path below `std`, and the traits. They
/// come from a crate that asks for every derivable trait of 200 of the library's types.
const MISSING_IMPLS: &[(&str, &[&str])] = &[
    ("cell::LazyCell", &["Debug", "Default"]),
    ("hash::BuildHasherDefault", &["PartialEq", "Eq"]),
    ("mem::MaybeUninit", &["Debug"]),
    ("num::IntErrorKind", &["Hash"]),
    (
        "panic::Location",
        &["PartialEq", "Eq", "PartialOrd", "Ord", "Hash"],
    ),
    (
        "path::Components",
        &["PartialEq", "Eq", "PartialOrd", "Ord"],
    ),
    ("sync::LazyLock", &["Default"]),
    ("sync::Once", &["Default"]),
    ("sync::OnceLock", &["PartialEq", "Eq"]),
    ("task::Poll", &["PartialOrd", "Ord", "Hash"]),
    ("thread::Builder", &["Debug"]),
];

/// The library's types whose `try_from` is only the one that a `From` gives, which Rattle
/// doesn't have.
const NO_TRY_FROM: &[&str] = &[
    "Arc", "Box", "IpAddr", "Ipv4Addr", "Ipv6Addr", "Option", "OsString", "PathBuf", "Rc", "Vec",
];

/// The types that are in scope everywhere.
const PRELUDE: &[&str] = &[
    "Box", "Option", "Result", "String", "Vec", "bool", "char", "f32", "f64", "i8", "i16", "i32",
    "i64", "i128", "isize", "str", "u8", "u16", "u32", "u64", "u128", "usize", "Self",
];

impl Checker<'_> {
    /// The body of the function around the code, if there is one.
    pub(super) fn body(&self) -> Option<&Body> {
        self.bodies.last()
    }

    /// Whether an expression names a variable that holds a function.
    pub(super) fn holds_function(&self, expr: &Expr) -> bool {
        self.body().and_then(|body| body.local(expr)) == Some(&Local::Function)
    }

    /// The type of an expression, where the text says it.
    pub(super) fn said_type(&self, expr: &Expr) -> Option<String> {
        match peeled(expr) {
            Expr::Lit(literal) => match &literal.lit {
                Lit::Byte(_) => Some("u8".into()),
                Lit::Char(_) => Some("char".into()),
                Lit::Bool(_) => Some("bool".into()),
                Lit::Str(_) => Some("&str".into()),
                Lit::Int(number) if !number.suffix().is_empty() => Some(number.suffix().into()),
                Lit::Float(number) if !number.suffix().is_empty() => Some(number.suffix().into()),
                Lit::Float(_) => Some("f64".into()),
                _ => None,
            },
            Expr::Cast(cast) => Some(shown(&cast.ty)),
            Expr::Path(_) => match self.body()?.local(expr)? {
                Local::Type(ty) => Some(ty.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// A type's path below `std`, if the code says that it is the library's.
    pub(super) fn library_type(&self, path: &syn::Path) -> Option<String> {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        match segments.as_slice() {
            [name] => self.imported.library.get(name).map(|path| path.join("::")),
            _ => self.in_library(&segments).map(|path| path.join("::")),
        }
    }

    /// Checks the fields of a struct or an enum against its derives.
    pub(super) fn derived_fields<'f>(
        &mut self,
        attrs: &[syn::Attribute],
        fields: impl Iterator<Item = &'f syn::Field>,
    ) {
        let derives = super::derived(&super::flatten(attrs));
        if derives.is_empty() {
            return;
        }
        for field in fields {
            let Some((name, missing)) = self.without_impl(&field.ty) else {
                continue;
            };
            let asked: Vec<&str> = missing
                .iter()
                .copied()
                .filter(|of| derives.iter().any(|derive| derive == of))
                .collect();
            if !asked.is_empty() && !crate::cfg::gate(&field.attrs).erased {
                let message = format!("`derive({})` over a `{name}`", asked.join(", "));
                self.report("R210", message, field.ty.span());
            }
        }
    }

    /// The first of [`MISSING_IMPLS`] that a field's own traits depend on.
    fn without_impl(&self, ty: &syn::Type) -> Option<(String, &'static [&'static str])> {
        match ty {
            syn::Type::Paren(inner) => self.without_impl(&inner.elem),
            syn::Type::Array(array) => self.without_impl(&array.elem),
            syn::Type::Reference(reference) => self.without_impl(&reference.elem),
            syn::Type::Tuple(tuple) => tuple.elems.iter().find_map(|ty| self.without_impl(ty)),
            syn::Type::Path(path) if path.qself.is_none() => {
                let last = path.path.segments.last()?;
                if let Some(below) = self.library_type(&path.path)
                    && let Some((_, traits)) = MISSING_IMPLS.iter().find(|(of, _)| *of == below)
                {
                    return Some((last.ident.to_string(), traits));
                }
                // These have a trait if what they hold does.
                let through = matches!(
                    last.ident.to_string().as_str(),
                    "Arc" | "Box" | "Option" | "Rc" | "Vec"
                );
                let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
                    return None;
                };
                arguments.args.iter().find_map(|argument| match argument {
                    syn::GenericArgument::Type(ty) if through => self.without_impl(ty),
                    _ => None,
                })
            }
            _ => None,
        }
    }

    /// Checks `T::try_from(value)`, which Rattle has only for a `T` with a `TryFrom`.
    pub(super) fn try_from_call(&mut self, node: &syn::ExprCall) {
        let Expr::Path(callee) = peeled(&node.func) else {
            return;
        };
        if callee.qself.is_some() || node.args.len() != 1 {
            return;
        }
        let segments: Vec<String> = callee
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        let [before @ .., last] = segments.as_slice() else {
            return;
        };
        let Some(of) = before.last().filter(|_| last == "try_from") else {
            return;
        };
        let text = format!("`{}(..)`", segments.join("::"));
        let span = callee.path.span();
        let of = match of.as_str() {
            "Self" => match self.own_type() {
                Some(own) => own,
                None => return,
            },
            _ => of.clone(),
        };
        if self.declared.types.contains(&of) {
            // Another crate's type by the same name isn't meant.
            if self.facts.only_from(&of) && !self.imported.outside.contains(&of) {
                let message = format!("{text}, which only an `impl From` gives `{of}`");
                self.report("R211", message, span);
            }
            return;
        }
        if NO_TRY_FROM.contains(&of.as_str()) {
            if self.is_library_type(before) {
                self.report("R211", text, span);
            }
            return;
        }
        let from = self.said_type(&node.args[0]);
        let has = |taken: &[&str]| from.as_deref().map(|from| taken.contains(&from));
        let fits = match of.as_str() {
            "char" => has(&["u32", "char"]),
            "f64" => has(&["f32", "f64"]),
            "f32" => has(&["f32"]),
            // The one from a `Vec<u8>` is there, and `from` takes neither of these two only
            // to fail: an argument that the text doesn't show is likely the `Vec`.
            "String" => {
                let refused = from.as_deref().is_some_and(|from| {
                    from == "char" || (from.starts_with('&') && from.ends_with("str"))
                });
                Some(!refused)
            }
            // The integers have it for every other. Only a `bool` comes by a `From`.
            _ if super::is_primitive(&of) && of != "str" => Some(from.as_deref() != Some("bool")),
            _ => return,
        };
        match fits {
            Some(true) => {}
            Some(false) => {
                let from = from.unwrap_or_default();
                self.report("R211", format!("{text} of a `{from}`"), span);
            }
            None => self.report("R611", format!("`{of}::try_from(..)`"), span),
        }
    }

    /// The crate's type that the impl around the code is for.
    fn own_type(&self) -> Option<String> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.self_name.clone())
    }

    /// Checks the types of a `thread_local!` inside a function: Rattle looks their names up
    /// in the module, and not in the function's own block.
    pub(super) fn local_keys(&mut self, tokens: &TokenStream) {
        let Some(body) = self.body() else {
            return;
        };
        let module = self.modules.last();
        let known = |name: &String| {
            PRELUDE.contains(&name.as_str())
                || module.is_none_or(|module| module.glob || module.names.contains(name))
        };
        let own: HashSet<&String> = body.declares.iter().filter(|it| !known(it)).collect();
        let found: Vec<(Ident, String, proc_macro2::Span)> = keys(tokens)
            .into_iter()
            .filter_map(|(key, ty)| {
                let name = first_names(&ty).into_iter().find(|it| own.contains(it))?;
                let span = ty.span();
                Some((key, name, span))
            })
            .collect();
        for (key, name, span) in found {
            let message = format!("`{key}`, whose type names the function's own `{name}`");
            self.report("R134", message, span);
        }
    }

    /// Whether a path starts at an associated type of `str` or a slice: `Self::Owned` in an
    /// impl for one, or `<str as ToOwned>::Owned`. `beyond` is how many names follow it.
    pub(super) fn through_text(
        &self,
        qself: Option<&syn::QSelf>,
        path: &syn::Path,
        beyond: usize,
    ) -> bool {
        let is_self = |ty: &Ident| ty == "Self" && self.self_is_text();
        match qself {
            Some(qself) => {
                let text = match &*qself.ty {
                    syn::Type::Path(of) if of.path.get_ident().is_some_and(is_self) => true,
                    ty => matches!(self.sizeless(ty), Some(Sizeless::Str | Sizeless::Slice)),
                };
                text && path.segments.len() > qself.position + beyond
            }
            None => path.segments.len() > 1 + beyond && is_self(&path.segments[0].ident),
        }
    }

    /// Whether `Self` is `str` or a slice here, in an impl that Rattle takes.
    fn self_is_text(&self) -> bool {
        self.frames
            .iter()
            .rev()
            .find(|frame| frame.owner.is_some())
            .is_some_and(|frame| frame.for_text)
    }
}
