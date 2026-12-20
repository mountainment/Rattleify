//! Evaluates `cfg` predicates for Rattle's only target, x86-64 Linux.
//!
//! Rattle's docs say that the target fixes every condition but `test`,
//! `debug_assertions` and the features, and that no `target_feature` holds.
//! So a predicate is true, false, or unknown (`None`) when it depends on one
//! of those three or on something the docs don't pin down.

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, Lit, Meta, Token};

/// What an item's `cfg` attributes say about it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The item is erased on Rattle's target.
    pub erased: bool,
    /// The item exists only in test builds.
    pub test_only: bool,
    /// The conditions that it still depends on, as source text.
    pub when: Vec<String>,
}

/// Evaluates one predicate. `test` is what `cfg(test)` should count as.
pub fn eval(meta: &Meta, test: Option<bool>) -> Option<bool> {
    match meta {
        Meta::Path(path) => {
            let name = path.get_ident()?.to_string();
            match name.as_str() {
                "unix" => Some(true),
                "windows" => Some(false),
                "test" => test,
                "debug_assertions" | "overflow_checks" | "ub_checks" | "proc_macro" => None,
                // No custom flag can be set, so `loom`, `miri`, `docsrs` and the like are off.
                _ => Some(false),
            }
        }
        Meta::NameValue(pair) => {
            let name = pair.path.get_ident()?.to_string();
            let Expr::Lit(literal) = &pair.value else {
                return None;
            };
            let Lit::Str(text) = &literal.lit else {
                return None;
            };
            let value = text.value();
            match name.as_str() {
                "target_os" => Some(value == "linux"),
                "target_arch" => Some(value == "x86_64"),
                "target_family" => Some(value == "unix"),
                "target_pointer_width" => Some(value == "64"),
                "target_endian" => Some(value == "little"),
                "target_has_atomic" => {
                    Some(matches!(value.as_str(), "8" | "16" | "32" | "64" | "ptr"))
                }
                "target_feature" => Some(false),
                // `feature`, `target_env`, `target_vendor`, `panic` and anything else.
                _ => None,
            }
        }
        Meta::List(list) => {
            let name = list.path.get_ident()?.to_string();
            let inner = nested(&list.tokens)?;
            let mut results = inner.iter().map(|meta| eval(meta, test));
            match name.as_str() {
                "not" => {
                    let only = results.next()?;
                    only.map(|value| !value)
                }
                "all" => {
                    let results: Vec<_> = results.collect();
                    if results.contains(&Some(false)) {
                        Some(false)
                    } else if results.iter().all(|result| *result == Some(true)) {
                        Some(true)
                    } else {
                        None
                    }
                }
                "any" => {
                    let results: Vec<_> = results.collect();
                    if results.contains(&Some(true)) {
                        Some(true)
                    } else if results.iter().all(|result| *result == Some(false)) {
                        Some(false)
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
    }
}

/// The comma-separated metas inside a list such as `any(unix, windows)`.
pub fn nested(tokens: &TokenStream) -> Option<Vec<Meta>> {
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let metas = syn::parse::Parser::parse2(parser, tokens.clone()).ok()?;
    Some(metas.into_iter().collect())
}

/// Folds one more predicate into a gate.
pub fn apply(gate: &mut Gate, predicate: &Meta) {
    let without_tests = eval(predicate, Some(false));
    let with_tests = eval(predicate, Some(true));
    if without_tests == Some(false) && with_tests == Some(false) {
        gate.erased = true;
        return;
    }
    if without_tests == Some(false) {
        gate.test_only = true;
    }
    // `with_tests` is the more generous of the two, so it decides what is left open.
    if with_tests.is_none() || (without_tests.is_none() && with_tests != Some(true)) {
        gate.when.push(text(predicate));
    }
}

/// Reads every `#[cfg(..)]` among an item's attributes.
pub fn gate(attrs: &[Attribute]) -> Gate {
    let mut gate = Gate::default();
    for attr in attrs {
        if !attr.path().is_ident("cfg") {
            continue;
        }
        match attr.parse_args::<Meta>() {
            Ok(predicate) => apply(&mut gate, &predicate),
            // `cfg(true)`, `cfg(false)` or newer syntax: leave it open.
            Err(_) => {
                if let Meta::List(list) = &attr.meta {
                    match list.tokens.to_string().as_str() {
                        "false" => gate.erased = true,
                        "true" => {}
                        other => gate.when.push(other.to_string()),
                    }
                }
            }
        }
    }
    gate
}

/// A predicate as it would be written in source.
pub fn text(meta: &Meta) -> String {
    tidy(&meta.to_token_stream().to_string())
}

/// Undoes the spaces that printing a token stream adds around punctuation.
pub fn tidy(spaced: &str) -> String {
    spaced
        .replace(" (", "(")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(" ,", ",")
        .replace(" :: ", "::")
        .replace(" ! ", "!")
}

/// Evaluates the key of a `[target.'..'.dependencies]` table.
pub fn target_table(key: &str) -> Option<bool> {
    let key = key.trim();
    if key.starts_with("cfg(") {
        let Ok(Meta::List(list)) = syn::parse_str::<Meta>(key) else {
            return None;
        };
        let inner = nested(&list.tokens)?;
        return eval(inner.first()?, Some(false));
    }
    // A target triple. Rattle's own isn't documented, so any x86-64 Linux one may apply.
    Some(key.starts_with("x86_64") && key.contains("linux"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(predicate: &str) -> Option<bool> {
        eval(&syn::parse_str::<Meta>(predicate).unwrap(), Some(false))
    }

    #[test]
    fn target_conditions_are_fixed() {
        assert_eq!(check("unix"), Some(true));
        assert_eq!(check("windows"), Some(false));
        assert_eq!(check(r#"target_os = "linux""#), Some(true));
        assert_eq!(check(r#"target_os = "macos""#), Some(false));
        assert_eq!(check(r#"target_arch = "aarch64""#), Some(false));
        assert_eq!(check(r#"target_feature = "avx2""#), Some(false));
        assert_eq!(check("loom"), Some(false));
    }

    #[test]
    fn features_stay_open() {
        assert_eq!(check(r#"feature = "std""#), None);
        assert_eq!(check(r#"all(unix, feature = "std")"#), None);
        assert_eq!(check(r#"all(windows, feature = "std")"#), Some(false));
        assert_eq!(check(r#"any(unix, feature = "std")"#), Some(true));
        assert_eq!(
            check(r#"not(any(windows, target_os = "macos"))"#),
            Some(true)
        );
    }

    fn gate_of(source: &str) -> Gate {
        let item: syn::ItemFn = syn::parse_str(source).unwrap();
        gate(&item.attrs)
    }

    #[test]
    fn gates_tell_erased_from_test_only() {
        assert!(gate_of("#[cfg(windows)] fn f() {}").erased);
        let tests = gate_of("#[cfg(test)] fn f() {}");
        assert!(tests.test_only && !tests.erased && tests.when.is_empty());
        let feature = gate_of(r#"#[cfg(feature = "simd")] fn f() {}"#);
        assert_eq!(feature.when, vec![r#"feature = "simd""#.to_string()]);
        let both = gate_of(r#"#[cfg(all(test, feature = "slow"))] fn f() {}"#);
        assert!(both.test_only);
        assert_eq!(both.when.len(), 1);
        assert_eq!(gate_of("fn f() {}"), Gate::default());
    }

    #[test]
    fn target_tables() {
        assert_eq!(target_table("cfg(windows)"), Some(false));
        assert_eq!(target_table("cfg(unix)"), Some(true));
        assert_eq!(target_table("x86_64-pc-windows-msvc"), Some(false));
        assert_eq!(target_table("x86_64-unknown-linux-gnu"), Some(true));
        assert_eq!(target_table(r#"cfg(target_arch = "wasm32")"#), Some(false));
    }
}
