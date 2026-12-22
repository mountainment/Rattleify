//! The rule catalog.
//!
//! Every rule states one documented fact about Rattle and cites the file in
//! anthropics/rattle that it was read from. Rules are checked from syntax
//! alone, so they can't see types: see the README for what that leaves out.

use serde::Serialize;

/// The commit of anthropics/rattle whose docs these rules were read from.
pub const RATTLE_COMMIT: &str = "3237c1496bb7566637d2bacf51c67d8c984d4e56";
pub const RATTLE_COMMIT_DATE: &str = "2026-12-17";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Rattle refuses this, or its library has no such item.
    Blocker,
    /// It builds, but runs differently than under rustc.
    Behavior,
    /// It builds unproved; a verdict needs extra proof work or isn't available.
    Proof,
    /// It needs a setting in the Bazel rule, or a change of layout.
    Setup,
    /// Syntax alone can't decide it.
    Review,
    Info,
}

impl Severity {
    pub const ALL: [Severity; 6] = [
        Severity::Blocker,
        Severity::Behavior,
        Severity::Proof,
        Severity::Setup,
        Severity::Review,
        Severity::Info,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Severity::Blocker => "blocker",
            Severity::Behavior => "behavior",
            Severity::Proof => "proof",
            Severity::Setup => "setup",
            Severity::Review => "review",
            Severity::Info => "info",
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Severity::Blocker => "Blockers (Rattle refuses these)",
            Severity::Behavior => "Behavior changes (builds, but runs differently)",
            Severity::Proof => "Proof work (builds, but a verdict needs more)",
            Severity::Setup => "Setup (settings for the Bazel rule)",
            Severity::Review => "Review by hand",
            Severity::Info => "Notes",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Rule {
    pub id: &'static str,
    pub severity: Severity,
    pub title: &'static str,
    pub why: &'static str,
    pub fix: &'static str,
    /// Path below the root of anthropics/rattle, with an anchor.
    pub doc: &'static str,
}

impl Rule {
    pub fn doc_url(&self) -> String {
        format!(
            "https://github.com/anthropics/rattle/blob/{RATTLE_COMMIT}/{}",
            self.doc
        )
    }
}

const MISSING: &str = "rattle/docs/REFERENCE.md#what-is-missing";
const A_CRATE: &str = "rattle/docs/REFERENCE.md#a-crate";
const DIALECT: &str = "rattle/tests/dialect/README.md";
const FFI: &str = "rattle/compiler/backend/abi/ffi/README.md";
const STD: &str = "rattle/library/std/README.md";

pub const RULES: &[Rule] = &[
    // ---- The package -------------------------------------------------
    Rule {
        id: "R001",
        severity: Severity::Blocker,
        title: "The crate is a procedural macro",
        why: "Rattle has no procedural macros, so a `proc-macro = true` crate can't be built.",
        fix: "Rewrite the macro with `macro_rules!`, or write out by hand what it generates.",
        doc: MISSING,
    },
    Rule {
        id: "R002",
        severity: Severity::Blocker,
        title: "Build script that the crate needs",
        why: "Rattle has no build scripts, so `build.rs` never runs. This one builds or links foreign code, writes code for the crate, or does something that rattleify can't read, so the crate is incomplete without it.",
        fix: "Do the script's work ahead of time and check the result in, or move it to a Bazel rule.",
        doc: MISSING,
    },
    Rule {
        id: "R003",
        severity: Severity::Blocker,
        title: "Dependency needs a procedural macro",
        why: "Rattle has no procedural macros, and this dependency is one or pulls one in.",
        fix: "Drop the dependency, turn off the feature that brings the macro, or write out the generated code by hand.",
        doc: MISSING,
    },
    Rule {
        id: "R004",
        severity: Severity::Setup,
        title: "Dependency that Cargo would download",
        why: "Rattle has no package manager and builds with Bazel, so nothing fetches a dependency for you.",
        fix: "Either copy its source into your repository as a Rattle crate and scan it too, or keep it in Rust and import what you call with an `extern \"Rust\"` block and `rust_deps`. The second way takes its contracts as axioms.",
        doc: MISSING,
    },
    Rule {
        id: "R005",
        severity: Severity::Proof,
        title: "Dependency wraps foreign code",
        why: "Rattle takes a foreign function's contract as an axiom, and no theorem covers an executable that calls one.",
        fix: "Use Rattle's `std` or `os::linux` where they cover the need, or accept a program whose verdict lists axioms.",
        doc: FFI,
    },
    Rule {
        id: "R007",
        severity: Severity::Setup,
        title: "Crate name is taken by Rattle's library",
        why: "A program that uses `std` can't have its own crates named `alloc`, `os`, `access`, `heap` or `global`.",
        fix: "Rename the crate.",
        doc: STD,
    },
    Rule {
        id: "R008",
        severity: Severity::Setup,
        title: "Edition is older than 2024",
        why: "A `.rs` file gets the rules of 2024 unless the Bazel rule names its edition. Without it some temporaries are dropped at another time, so a lock can be released earlier.",
        fix: "Set `crate_edition` in the crate's rule. Even then, paths and closure captures follow 2024.",
        doc: "rattle/tests/dialect/README.md#older-editions",
    },
    Rule {
        id: "R009",
        severity: Severity::Setup,
        title: "Cargo features",
        why: "`cfg(feature = ..)` reads the Bazel rule's `crate_features`, not Cargo's feature table.",
        fix: "List the features you want in `crate_features`. A verdict covers only that choice.",
        doc: "rattle/tests/dialect/README.md#conditions",
    },
    Rule {
        id: "R010",
        severity: Severity::Proof,
        title: "Library is built for foreign callers",
        why: "A program that foreign code calls into needs `proved = False`, so it gets no verdict.",
        fix: "Keep the exported functions thin and put the logic in a crate of its own, which can still be proved by itself.",
        doc: MISSING,
    },
    Rule {
        id: "R011",
        severity: Severity::Setup,
        title: "Crate root isn't `src/lib.rs` or `src/main.rs`",
        why: "A Rattle rule looks for `src/lib` or `src/main`. Any other root has to be named.",
        fix: "Give this target a rule of its own with `root = \"<file>\"`.",
        doc: A_CRATE,
    },
    Rule {
        id: "R012",
        severity: Severity::Info,
        title: "Tests, benches and examples outside `src/`",
        why: "rattleify scans only the library and binaries. In Rattle a separate test crate needs a rule of its own, and nothing runs benches or doc tests.",
        fix: "Move the tests you want kept into `#[test]` functions in the crate, or give each file a rule.",
        doc: "rattle/tests/runner/README.md",
    },
    Rule {
        id: "R013",
        severity: Severity::Review,
        title: "Build script that only sets `cfg` flags",
        why: "Rattle has no build scripts, so `build.rs` never runs and none of its flags is set. Code under `cfg(flag)` is left out and code under `cfg(not(flag))` is kept. This scan read the crate that way.",
        fix: "For each flag, see whether the script would set it for a current compiler on x86-64 Linux. If it would, the crate is missing that code, so make it unconditional by hand. Nothing else of the script is needed.",
        doc: MISSING,
    },
    Rule {
        id: "R014",
        severity: Severity::Setup,
        title: "Build script that sets variables for `env!`",
        why: "Rattle has no build scripts, so `build.rs` never runs and `env!` finds none of the variables that it sets. `env!` reads only the Bazel rule's `crate_env`.",
        fix: "Give each variable a value in `crate_env`.",
        doc: "rattle/tests/dialect/README.md#conditions",
    },
    // ---- The language ------------------------------------------------
    Rule {
        id: "R101",
        severity: Severity::Blocker,
        title: "`static mut`",
        why: "Rattle has no `static mut`.",
        fix: "Use an atomic, a `Mutex`, or a `thread_local!` with a `Cell`.",
        doc: MISSING,
    },
    Rule {
        id: "R102",
        severity: Severity::Blocker,
        title: "`union`",
        why: "Rattle has no `union`.",
        fix: "Use an enum, or convert between the types explicitly (`to_le_bytes`, `from_bits`).",
        doc: MISSING,
    },
    Rule {
        id: "R103",
        severity: Severity::Blocker,
        title: "`#[repr(packed)]`",
        why: "Rattle has no `repr(packed)`.",
        fix: "Drop `packed`, and read or write the bytes explicitly where the layout matters.",
        doc: MISSING,
    },
    Rule {
        id: "R104",
        severity: Severity::Blocker,
        title: "`repr(C)` or a 128-bit `repr` on an enum",
        why: "Rattle has no `repr(C)`, `repr(u128)` or `repr(i128)` on an enum.",
        fix: "Use a fixed integer `repr` such as `u8` or `u32`, or drop it.",
        doc: MISSING,
    },
    Rule {
        id: "R105",
        severity: Severity::Blocker,
        title: "Inline assembly",
        why: "Rattle has no `asm!`. Its own form is an `asm fn`, whose machine code is proved against a contract.",
        fix: "Rewrite it as plain code or with `Simd`, or port it to an `asm fn` in plain Rattle.",
        doc: MISSING,
    },
    Rule {
        id: "R106",
        severity: Severity::Blocker,
        title: "`core::arch` intrinsics, or a test for a CPU feature",
        why: "Rattle has no `core::arch` (`std::arch`) and no `is_x86_feature_detected!`, and no `target_feature` ever holds.",
        fix: "Use the library's `Simd<T, N>`, or keep only the portable path.",
        doc: MISSING,
    },
    Rule {
        id: "R107",
        severity: Severity::Blocker,
        title: "`include!` or `include_bytes!`",
        why: "Rattle has neither. It does have `include_str!`.",
        fix: "Make an included file of code a module, or paste what it holds. For bytes, generate a `.rs` file with them as an array, or read the file at run time.",
        doc: MISSING,
    },
    Rule {
        id: "R108",
        severity: Severity::Blocker,
        title: "Derive needs a procedural macro",
        why: "This derive isn't a standard one, and Rattle has no procedural macros.",
        fix: "Write the impl by hand, or define the derive with macro rules in this crate.",
        doc: MISSING,
    },
    Rule {
        id: "R109",
        severity: Severity::Blocker,
        title: "Attribute needs a procedural macro",
        why: "This isn't one of Rust's built-in attributes, so a procedural macro has to supply it, and Rattle has none.",
        fix: "Write out what the macro generates.",
        doc: MISSING,
    },
    Rule {
        id: "R110",
        severity: Severity::Blocker,
        title: "`extern` with another ABI than `\"C\"`, or with none written",
        why: "Rattle takes `extern \"C\"` alone, on a function, a `fn` type and a block. It refuses `\"system\"`, `\"C-unwind\"` and the rest, and an `extern fn` that leaves the ABI out.",
        fix: "Write `extern \"C\"`. It is what an `extern` with no ABI means, and on x86-64 Linux, Rattle's only target, `\"system\"` and `\"sysv64\"` are the same.",
        doc: MISSING,
    },
    Rule {
        id: "R111",
        severity: Severity::Blocker,
        title: "Static in an `extern` block",
        why: "Rattle refuses statics that are declared in `extern` blocks.",
        fix: "Reach the value through a foreign function.",
        doc: MISSING,
    },
    Rule {
        id: "R112",
        severity: Severity::Blocker,
        title: "`#[link]`",
        why: "Rattle refuses `#[link]`.",
        fix: "Name the foreign library in the Bazel rule's `cc_deps` instead.",
        doc: MISSING,
    },
    Rule {
        id: "R113",
        severity: Severity::Blocker,
        title: "Custom global allocator",
        why: "Rattle refuses `GlobalAlloc`.",
        fix: "Remove the `#[global_allocator]`. `Vec` and `Box` can take an allocator of their own.",
        doc: MISSING,
    },
    Rule {
        id: "R114",
        severity: Severity::Blocker,
        title: "`read_volatile` or `write_volatile`",
        why: "Rattle's library has neither.",
        fix: "Use an atomic if another thread writes the value.",
        doc: MISSING,
    },
    Rule {
        id: "R115",
        severity: Severity::Blocker,
        title: "Override of a method that the library has as `final`",
        why: "Rattle's library has many provided methods as `final`, and an impl can't write its own: `clone_from`, `ne`, `lt`, `le`, `gt`, `ge`, `min`, `max`, `clamp`, `write_fmt`, `by_ref`, `hash_one`, a range's `contains`, and every method of an iterator but `next`, `size_hint`, `nth`, `nth_back`, `count` and `last`.",
        fix: "Delete the override. The provided body gives the same answer. If `clone` called the impl's `clone_from`, move that body into a function of its own first.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R116",
        severity: Severity::Blocker,
        title: "`expr_2021` macro fragment",
        why: "Rattle refuses `$e:expr_2021`.",
        fix: "Write `$e:expr`.",
        doc: "rattle/tests/dialect/README.md#older-editions",
    },
    Rule {
        id: "R117",
        severity: Severity::Blocker,
        title: "`r#` before a name that isn't a keyword",
        why: "Rattle takes `r#` only before a keyword, as in `r#type`. It refuses `r#name` for any other word, for `ghost`, `requires` and `ensures`, and in a lifetime or a label.",
        fix: "Write the name without `r#`.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R118",
        severity: Severity::Blocker,
        title: "Impl of a trait for `OsStr`, `Path`, `CStr` or a `dyn`",
        why: "These have no size. Rattle has the first three only as their pointers: a `&Path` is the struct `RefPath`, and a `&OsStr` is `RefOsStr`. It refuses an impl of a trait for the bare type, and for a `dyn A`.",
        fix: "Write the impl for the reference or for a `Box`, as in `impl Named for &OsStr`, with methods that take `self`.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R119",
        severity: Severity::Blocker,
        title: "Trait argument with no size",
        why: "Rattle refuses an impl of a trait whose argument is `str`, a slice, a `dyn`, `OsStr`, `Path` or `CStr`, as in `impl PartialEq<str> for Name`. It refuses a bound with one too, as in `T: PartialEq<str>` or `S: Deref<Target = str>`. The ones it takes are `AsRef` of `str`, a slice, `OsStr` or `Path`, and `Borrow` of `str` or a slice.",
        fix: "Give the trait the reference, as in `impl PartialEq<&str> for Name`, and compare with a `&str`. In place of a bound on `Deref`, take the `&str` itself.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R120",
        severity: Severity::Blocker,
        title: "Another crate's trait for `str` or `[T]`",
        why: "An impl for `str` or `[T]` has to be of a trait that this crate declares, with no associated type. Rattle refuses one of a library trait, such as `impl PartialEq<Name> for str`.",
        fix: "Write the impl for `&str` or `&[T]`.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R121",
        severity: Severity::Blocker,
        title: "`Box`, `Rc` or `Arc` of an `OsStr` or a `CStr`",
        why: "Rattle has an `OsStr` behind a reference and in a `Cow`, and a `CStr` the same. Neither can be in a `Box`, an `Rc` or an `Arc`. A `Path`, a `str` and a slice can.",
        fix: "Hold an `OsString` or a `CString`, or a `Box<Path>`.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R122",
        severity: Severity::Blocker,
        title: "`Deref` to an `OsStr`, a `Path` or a `CStr`",
        why: "The `Target` of an impl of `Deref` can be `str` or a slice, which have no size, but not `OsStr`, `Path` or `CStr`.",
        fix: "Leave the impl out and give the type a method such as `as_os_str`. Calls that went through the `Deref` then name that method.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R123",
        severity: Severity::Blocker,
        title: "`TypeId::of` or `type_name` of a type parameter that isn't `Any`",
        why: "In Rattle `T: 'static` doesn't imply `T: Any`, so `TypeId::of::<T>()` and `type_name::<T>()` are refused unless the parameter is bound by `Any`, and so is `TypeId::of::<Vec<T>>()`. Neither takes a `?Sized` parameter. A call of `.type_id()` on such a value is refused as well, which rattleify can't see.",
        fix: "Add `T: Any` to the function, and to the callers that pass their own parameter on.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R124",
        severity: Severity::Blocker,
        title: "`str` or a slice as the argument of the crate's own type",
        why: "A `?Sized` parameter is never `str` or a slice in Rattle, so a type of this crate with such a parameter can't be given one, as in `Wrap<str>`. The library's own pointers, such as `Box<str>` and `Cow<str>`, are written for it.",
        fix: "Hold a `Box<str>` or a `Box<[T]>` in the type and drop the parameter, or give it the pointer, as in `Wrap<Box<str>>`.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R125",
        severity: Severity::Blocker,
        title: "Constant that depends on a generic parameter",
        why: "An associated constant can't depend on a parameter of its impl, or on `Self` in a trait's default, unless its value only forwards one: `const N: usize = T::N` and `const LEN: usize = N` are taken, `const ZERO: Self = Wrap(T::ZERO)`, `const MASK: usize = N - 1` and `const NONE: Option<T> = None` aren't. A `const { .. }` block that names a parameter is refused too.",
        fix: "Make it a function, as in `fn zero() -> Self { Wrap(T::zero()) }`. If the constant is a trait's, the trait and its other impls change with it.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R126",
        severity: Severity::Blocker,
        title: "`str`, a slice or a `dyn` as an associated type",
        why: "`str`, `[T]` and `dyn A` aren't types in Rattle, so an impl can't give one as an associated type, as in `type Bytes = [u8]` or `type Output = str` for `Index`. `Deref` alone may have `str` or a slice as its `Target`. A `type` item can't stand for `str` or a slice either.",
        fix: "Give a sized type, such as `Vec<u8>`, `String`, `Box<str>` or an array, and change the methods that named the old one. Where the trait is another crate's and wants a slice, leave the impl out.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R127",
        severity: Severity::Blocker,
        title: "Number with no suffix given to a generic function, where a bound could suggest its type",
        why: "In `F::from(0.5)` Rust gives the number its default type, `f64`. Rattle refuses to let the default decide where a bound in scope could have suggested another type: that is so when the bounds reach, through a supertrait or an associated type's bound, a trait that has a type parameter and an impl for every type, as num-traits' `Float` reaches `NumOps`. It reports one such call of a function at a time. The scan sees this only where the crate itself declares the traits and the function; the same error at a call with no number in it has another cause, which rattleify doesn't know.",
        fix: "Write the suffix that the default gives, as in `F::from(0.5f64)` or `F::from(2i32)`. Nothing else changes.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R128",
        severity: Severity::Blocker,
        title: "`str`, a slice or a `dyn` where Rattle needs a type with a size",
        why: "`str`, `[T]`, `dyn A`, `Path`, `OsStr` and `CStr` have no size. Rattle takes them behind a reference and in the library's pointers that are written for them, but not behind a raw pointer or in a `NonNull`, a `PhantomData`, a `Cell`, an `UnsafeCell` or a `ManuallyDrop`. A `RefCell`, a `Mutex`, an `RwLock` and their guards take a `dyn` alone, and not directly in a `Box` or behind a `&mut`. A `&mut str` is refused too, as is a `Pin<Box<[T]>>`.",
        fix: "For a raw pointer, keep a pointer to the first element and a length. In a cell or a lock, hold the owned type, as in `Mutex<Vec<u8>>` or `Box<RefCell<Box<dyn A>>>`, or put the `dyn` one behind an `Rc` or an `Arc`. Write `PhantomData<&'a [T]>` or `PhantomData<Box<dyn A>>`. Take a `&mut String` or a `&mut [u8]` in place of a `&mut str`.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R129",
        severity: Severity::Blocker,
        title: "`include_str!` of a file above the crate root's folder, or with a path from a macro",
        why: "Rattle's `include_str!` reads a file inside the folder of the crate's root, which is `src` for most crates, and its path has to be a plain string. A `../README.md` from `src/lib.rs` is outside, and `concat!(..)` or a macro's `$path` isn't a plain string. In a `#[doc = ..]` both are fine.",
        fix: "Move or copy the file next to the root and write its path out. A macro can take the text instead, so that each caller writes its own `include_str!(\"name.txt\")`.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R130",
        severity: Severity::Blocker,
        title: "Cast of a function to a number or a raw pointer",
        why: "In Rattle a function has no address that code can read, so `handler as usize` and `handler as *const ()` are refused, also by way of `handler as fn()` and for a variable that holds a function. A cast to a `fn` type works.",
        fix: "Compare functions with `std::ptr::fn_addr_eq`, and pass one on as its `fn` type.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R131",
        severity: Severity::Blocker,
        title: "Cast of `null()` or `null_mut()` that doesn't say what it points to",
        why: "In `ptr::null_mut() as *mut u8` nothing but the cast says which type the pointer has, and Rattle doesn't look there.",
        fix: "Drop the cast: `ptr::null_mut()` takes its type from where it goes. Or write it in, as in `ptr::null_mut::<u8>()`.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R132",
        severity: Severity::Blocker,
        title: "Impl for every `Rc<T>` or `Arc<T>` beside one for every closure",
        why: "With `impl<F: Fn()> Handler for F`, Rattle takes an `impl<T: Handler> Handler for Arc<T>` for one of the same types, since it doesn't know that an `Rc` or an `Arc` is never a closure. An impl for a `Box<dyn Handler>` or for the `Arc` of one named type is fine.",
        fix: "Write the impl for the `Rc`s and `Arc`s that the crate uses, as in `impl Handler for Arc<Router>` or `impl Handler for Arc<dyn Handler>`, or put the closure in a struct of its own.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R133",
        severity: Severity::Blocker,
        title: "Part of `Pin` that Rattle lacks",
        why: "Rattle's `Pin` has the safe methods `get_mut`, `set`, `as_mut` and `into_ref`, called with a dot, and `Pin::new`. It has none of the unchecked functions, such as `new_unchecked`, `get_unchecked_mut` and `map_unchecked_mut`, none of the others as a path, as in `Pin::set(..)`, and no `as_pin_mut` or `as_pin_ref` on an `Option`. A `Pin` can't hold an `Rc` or an `Arc`, so there is no `Rc::pin` or `Arc::pin`.",
        fix: "Make the type `Unpin`, reach the fields through `get_mut()` and pin one with `Pin::new(&mut this.inner)`. Hold a future that isn't `Unpin` as a `Pin<Box<..>>`, or write an `async fn` in place of the `poll`. Call the safe methods with a dot.",
        doc: "rattle/tests/dialect/README.md#limits",
    },
    Rule {
        id: "R134",
        severity: Severity::Blocker,
        title: "`thread_local!` whose type is named only inside the function",
        why: "Rattle looks up the names in a `thread_local!`'s type in the module, even if the macro is called inside a function. So a type that the function's own block imports or declares isn't in scope there. The first value may use such a name.",
        fix: "Write the type's whole path, as in `static DEPTH: std::cell::Cell<u32>`, or move the `use` to the module.",
        doc: DIALECT,
    },
    Rule {
        id: "R135",
        severity: Severity::Blocker,
        title: "Associated type reached through `str` or a slice",
        why: "`str` and `[T]` aren't types in Rattle, so nothing can be asked of them: not `<str as ToOwned>::Owned`, and not `Self::Owned` in an impl of the crate's trait for `str`.",
        fix: "Write the type that it stands for: `String` for `<str as ToOwned>::Owned`, `Vec<T>` for a slice's.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R136",
        severity: Severity::Blocker,
        title: "Const parameter of 128 bits",
        why: "A const parameter can be a `bool`, a `char` or an integer of up to 64 bits.",
        fix: "Use a `u64` or an `i64`, or two of them.",
        doc: DIALECT,
    },
    // ---- The standard library ----------------------------------------
    Rule {
        id: "R201",
        severity: Severity::Blocker,
        title: "`std::process::Command` and what goes with it",
        why: "Rattle's library can't start a process, so it has no `Command`, `Child`, `Stdio`, `Output` or `ExitStatus`, and no `std::os::unix::process`. `exit`, `abort`, `id` and `ExitCode` are there.",
        fix: "Keep the launching in a program outside Rattle.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R202",
        severity: Severity::Blocker,
        title: "Setting an environment variable",
        why: "Nothing in Rattle's library sets an environment variable.",
        fix: "Pass the value as an argument, or keep it in your own state.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R203",
        severity: Severity::Behavior,
        title: "Timed wait on a `Condvar` can miss its timeout",
        why: "The `Condvar` that a `.rs` file gets has timed waits. One that runs out may say that it didn't, if it ends or another wait starts before a notified thread has woken.",
        fix: "Don't rely on `timed_out()` alone. Test the condition after the wait, and the clock if the deadline matters.",
        doc: "rattle/library/std/README.md#threads-and-locks",
    },
    Rule {
        id: "R204",
        severity: Severity::Blocker,
        title: "`new_cyclic`, or a strong count changed by hand",
        why: "Rattle's `Rc` and `Arc` have no `new_cyclic`, `increment_strong_count` or `decrement_strong_count`.",
        fix: "Build the value first, then store the `Weak` back-reference in a cell.",
        doc: "rattle/library/std/README.md#allocation-and-pointers",
    },
    Rule {
        id: "R205",
        severity: Severity::Review,
        title: "`Ref::map`, if the cell holds a `dyn`",
        why: "A `RefCell` of a `dyn` has no `Ref::map`. Any other cell has it, and rattleify can't see the cell's type.",
        fix: "If the cell holds a `dyn`, borrow it and take what you need in the same scope. Otherwise there is nothing to do.",
        doc: "rattle/library/std/README.md#allocation-and-pointers",
    },
    Rule {
        id: "R206",
        severity: Severity::Blocker,
        title: "`Flatten` with one argument",
        why: "Rattle's `Flatten` has a second parameter, the iterator that each item turns into. A written type with one, such as `Flatten<Iter<'a, Vec<u8>>>`, doesn't fit it.",
        fix: "Add the inner iterator, as in `Flatten<Iter<'a, Vec<u8>>, Iter<'a, u8>>`, or return `impl Iterator`. rustc takes only the form with one, so this file is then Rattle's alone.",
        doc: "rattle/library/third_party/rust/core/src/iter/joining.rt",
    },
    Rule {
        id: "R207",
        severity: Severity::Blocker,
        title: "`from_encoded_bytes_unchecked` or `into_boxed_os_str`",
        why: "Rattle's `OsStr` and `OsString` have neither. On Linux, which is the only target, any bytes are a valid `OsStr`.",
        fix: "Use `OsStr::from_bytes` and `OsString::from_vec` of `std::os::unix::ffi`, which need no `unsafe`. Keep an `OsString` in place of a `Box<OsStr>`.",
        doc: "rattle/library/third_party/rust/std/src/ffi/os_string.rt",
    },
    Rule {
        id: "R208",
        severity: Severity::Blocker,
        title: "Name that Rattle's library lacks",
        why: "Rattle's library has nearly all of the stable names of `std`, but not this one. Most of the missing ones are deprecated in Rust too.",
        fix: "Write `AsyncFn(A) -> B` as `F: Fn(A) -> G` with `G: Future<Output = B>`, `slice_from_raw_parts` as `slice::from_raw_parts` once the memory is valid, `PanicInfo` as `PanicHookInfo`, `sleep_ms` as `sleep`, `spin_loop_hint` as `hint::spin_loop`, `ONCE_INIT` as `Once::new()`, `ATOMIC_USIZE_INIT` as `AtomicUsize::new(0)`, `ParseError` as `Infallible`, `soft_link` as `os::unix::fs::symlink`, `uninitialized` as `MaybeUninit`, `assert_matches!(a, b)` as `assert!(matches!(a, b))`, and `std::primitive::str` as `str`.",
        doc: STD,
    },
    Rule {
        id: "R209",
        severity: Severity::Blocker,
        title: "Method or function that Rattle's library lacks",
        why: "Rattle's library has the type, but not this function of it. The scan knows only those whose name says which type is meant. It can't see that a method with a common name is missing on one type alone, such as `leak` on a `Box<str>` or `get_ref` on an `io::Error`.",
        fix: "Write `trim_start` and `trim_end` for `trim_left` and `trim_right`, `compare_exchange` for `compare_and_swap`, `Vec::leak(list)` or `text.leak()` for a `Box::leak` of a boxed slice or `str`, `list.as_ptr()` for `Vec::as_ptr(&list)`, `rem_euclid` for `wrapping_rem_euclid` where the divisor isn't -1, `ptr.addr()` for `expose_provenance`, and `Arc::new` for `Arc::new_uninit`.",
        doc: STD,
    },
    Rule {
        id: "R210",
        severity: Severity::Blocker,
        title: "Derive that a field's library type doesn't support",
        why: "A few of the library's types lack a trait that Rust's have, so a derive over one is refused: `PartialEq` and `Eq` of a `OnceLock`, a `BuildHasherDefault`, a `path::Components` or a `panic::Location`, `Hash` and the orders of a `Poll`, `Debug` of a `MaybeUninit`, a `LazyCell` or a `thread::Builder`, `Default` of a `LazyLock`, a `LazyCell` or a `Once`, and `Hash` of an `IntErrorKind`.",
        fix: "Write the impl by hand, as in `self.0.get() == other.0.get()` for a `OnceLock`, or leave the derive out.",
        doc: "rattle/library/std/README.md",
    },
    Rule {
        id: "R211",
        severity: Severity::Blocker,
        title: "`try_from` of a type that only has a `From`",
        why: "In Rust each `From` also gives a `TryFrom` that can't fail. In Rattle it doesn't: `char::try_from(byte)`, `f64::try_from(3u8)` and `Id::try_from(7)` for the crate's own `impl From<u32> for Id` are refused. Each integer has it for every other integer.",
        fix: "Call `from`, which can't fail. If generic code needs the `TryFrom`, write that impl in place of the `From`.",
        doc: "rattle/library/core/README.md#traits-and-types",
    },
    // ---- Behavior ------------------------------------------------------
    Rule {
        id: "R301",
        severity: Severity::Behavior,
        title: "`catch_unwind` never catches",
        why: "A panic kills the process without unwinding, so `catch_unwind` never gives an `Err`.",
        fix: "Return a `Result` for anything you need to recover from.",
        doc: "rattle/library/std/README.md#formatting-and-text",
    },
    Rule {
        id: "R302",
        severity: Severity::Behavior,
        title: "`HashMap::new()` has a fixed seed",
        why: "`HashMap::new()` and `HashSet::new()` have a fixed seed, so keys that an attacker picks can make them quadratic.",
        fix: "A program that takes untrusted keys, like a server, has to ask for `RandomState`.",
        doc: "rattle/tests/dialect/README.md#comparisons",
    },
    Rule {
        id: "R303",
        severity: Severity::Behavior,
        title: "`Backtrace` is empty",
        why: "A `Backtrace` has no frames: `capture` gives a disabled one and `force_capture` an unsupported one.",
        fix: "Don't rely on backtraces to diagnose a failure.",
        doc: "rattle/library/std/README.md#formatting-and-text",
    },
    Rule {
        id: "R304",
        severity: Severity::Behavior,
        title: "Panic hook misses some panics",
        why: "A hook runs for the panic macros, `expect`, a `Result`'s `unwrap` and `panic_any`. It doesn't run for a bad index, an `Option`'s `unwrap` or an overflow.",
        fix: "Don't rely on the hook for cleanup or reporting.",
        doc: "rattle/library/std/README.md#formatting-and-text",
    },
    // ---- Proof work ------------------------------------------------------
    Rule {
        id: "R401",
        severity: Severity::Proof,
        title: "Unsafe code",
        why: "Rattle verifies `unsafe` code like the rest. Raw pointers usually need a proof written by hand, which is much more work.",
        fix: "Where you can, use indices, `split_at_mut`, `Simd` or the library's collections. Otherwise see `rattle/docs/BY_HAND.md`.",
        doc: "rattle/docs/BY_HAND.md",
    },
    Rule {
        id: "R402",
        severity: Severity::Proof,
        title: "Foreign functions",
        why: "A foreign function's contract is taken as an axiom, and no theorem covers the resulting executable.",
        fix: "Replace the calls with Rattle code, or accept a verdict that lists them as axioms. Name the libraries in the rule's `cc_deps`.",
        doc: FFI,
    },
    Rule {
        id: "R403",
        severity: Severity::Proof,
        title: "Function exported to foreign code",
        why: "An `extern \"C\" fn` is proved like any function, so the crate's own proofs still check. But a program that foreign code calls into needs `proved = False`, so no verdict covers the program around it.",
        fix: "Keep the exported function thin and put the logic in a crate of its own.",
        doc: "rattle/compiler/backend/abi/ffi/README.md#callbacks-and-exports",
    },
    Rule {
        id: "R404",
        severity: Severity::Proof,
        title: "Iterator override that owes a proof",
        why: "An override of an iterator's `count`, `last`, `nth` or `nth_back` owes its trait's `ensures`.",
        fix: "Leave the override out, or answer the goal with `counts_anyhow`, `lasts_anyhow` or `skips_anyhow` from `core`.",
        doc: "rattle/tests/dialect/README.md#what-still-needs-a-proof",
    },
    Rule {
        id: "R405",
        severity: Severity::Proof,
        title: "Library function that has no proof",
        why: "A few functions of Rattle's library are in modules that its theorem leaves out: `downcast` on a `Box`, an `Rc`, an `Arc` or a `dyn Error`, `Box::new_uninit`, `Box::new_zeroed`, `Box::write`, `spare_capacity_mut` and `MaybeUninit::zeroed`. A library that calls one is still proved. A program that can reach one gets no verdict, and that includes the crate's tests. A `dyn Error`'s `is`, `downcast_ref` and `downcast_mut` are the same, but rattleify can't tell them from a `dyn Any`'s, which are proved.",
        fix: "Take another way where there is one: `downcast_ref` and a clone in place of `downcast` on an `Any`, `Box::new` in place of `new_uninit`. Otherwise the program needs `proved = False`.",
        doc: "rattle/library/std/README.md#what-isnt-proved",
    },
    Rule {
        id: "R406",
        severity: Severity::Proof,
        title: "Impl of `AsRef<Path>`",
        why: "In Rattle `AsRef<Path>` is the trait `AsPath`, which has a member for proofs, `text`. An impl in a `.rs` file doesn't give it, so a proved build of the crate stops at the impl. A build without proofs works.",
        fix: "Leave the impl out and pass `Path::new(name.as_str())` where a path is wanted, or write the member in the crate's `specs/`.",
        doc: "rattle/library/std/README.md#io-files-and-the-process",
    },
    Rule {
        id: "R407",
        severity: Severity::Proof,
        title: "`for<'a>` bound on a trait that has a `for<'r>` supertrait",
        why: "A proved build stops at an item with a bound such as `for<'a> &'a T: RefNum<T>` if the trait itself has a supertrait under a `for<..>`: the compiler can't yet check the item's statement against its source. The item needn't use the bound. A build without proofs works.",
        fix: "Write the bound with the traits that the item uses, as in `for<'a> &'a T: Mul<T, Output = T>`, which is proved. Or leave the item out of a proved build.",
        doc: "rattle/docs/THREAT_MODEL_DETAILS.md",
    },
    Rule {
        id: "R408",
        severity: Severity::Proof,
        title: "Two traits whose generic methods need each other",
        why: "`trait Value { fn write<S: Sink>(&self, sink: &mut S); }` and `trait Sink { fn value<V: Value>(&mut self, value: &V); }` need each other's bounds, and no proof can be generated for a method in such a circle that passes its parameter on. Serializers are often written so. A build without proofs works.",
        fix: "Break the circle: move `value` to a trait of its own, as in `trait SinkExt: Sink` with an `impl<S: Sink> SinkExt for S`, or make it a free function.",
        doc: "rattle/compiler/proving/proof-terms/README.md#bounds-and-closures",
    },
    Rule {
        id: "R409",
        severity: Severity::Proof,
        title: "Static of the crate's own type with a cell in it",
        why: "No proof can be generated for the first value of a static whose type is the crate's own and holds an `UnsafeCell`, a `Cell`, a `RefCell` or a `OnceCell`. An atomic in it is fine. A build without proofs works.",
        fix: "Use a type of the library that is made for a static: `Mutex`, `RwLock`, `OnceLock`, `LazyLock` or an atomic.",
        doc: "rattle/compiler/proving/proof-terms/README.md#constants-and-statics",
    },
    Rule {
        id: "R410",
        severity: Severity::Proof,
        title: "Constant that holds a raw pointer or a `MaybeUninit`",
        why: "No proof can be generated for a constant whose type is a raw pointer or a `MaybeUninit`, an array of those, or a struct with one in it. A build without proofs works.",
        fix: "Write the value where it is used, or make the constant a `const fn`.",
        doc: "rattle/compiler/proving/proof-terms/README.md#types",
    },
    Rule {
        id: "R411",
        severity: Severity::Proof,
        title: "Raw pointer made in safe code",
        why: "`addr_of!(x)`, `&raw const x`, `&mut x as *mut T` and a cast of a number to a pointer have no rule that proves them, even where the pointer is never followed. `&x as *const T`, `ptr::from_ref`, `ptr::from_mut` and `as_ptr` are proved.",
        fix: "Use one of those that are proved, `ptr::null` for `0 as *const T`, and `ptr::eq` to compare two addresses.",
        doc: "rattle/compiler/proving/proof-terms/README.md#types",
    },
    Rule {
        id: "R412",
        severity: Severity::Proof,
        title: "Thread local that holds a file, a socket, a boxed `dyn` or a function pointer",
        why: "No proof can be generated for a `thread_local!` whose type names a `File`, a socket, a `Box<dyn Trait>` or an `Rc<dyn Trait>`, also inside a struct of the crate's own, or a function pointer that isn't in such a struct. A `&'static dyn Trait` is fine. A build without proofs works.",
        fix: "Put a function pointer in a struct's field. Pass the others along as arguments.",
        doc: "rattle/compiler/proving/proof-terms/README.md#thread-locals",
    },
    Rule {
        id: "R413",
        severity: Severity::Proof,
        title: "Repeat of a constant that owns something",
        why: "No proof can be generated for `[const { Vec::new() }; 4]`, or for `[EMPTY; 4]` with a constant of such a type: a `Vec`, a `String`, a `BTreeMap`, a `Cell`, a `RefCell` or a `Mutex`. An atomic, `None` and a repeat that is a static's first value are fine.",
        fix: "Write `std::array::from_fn(|_| Vec::new())`.",
        doc: "rattle/compiler/proving/proof-terms/README.md#constants-and-statics",
    },
    Rule {
        id: "R414",
        severity: Severity::Proof,
        title: "Const argument of more than 32 bits in a field or a closure",
        why: "No proof can be generated for a type such as `Mask<0x1_0000_0000>` as a field's type or in a closure's parameter. A negative `i64` counts too. The same type is fine as a function's parameter or behind a reference in a field.",
        fix: "Make the struct generic in the number.",
        doc: "rattle/compiler/proving/proof-terms/README.md#types",
    },
    // ---- Setup -----------------------------------------------------------
    Rule {
        id: "R501",
        severity: Severity::Setup,
        title: "`env!` or `option_env!`",
        why: "These read only the Bazel rule's `crate_env`, never the compiler's environment. Cargo isn't there to set `CARGO_PKG_VERSION` and the like.",
        fix: "Add each variable to `crate_env`.",
        doc: "rattle/tests/dialect/README.md#conditions",
    },
    Rule {
        id: "R502",
        severity: Severity::Setup,
        title: "`thread_local!`",
        why: "A crate that uses `thread_local!` needs `const_eval = True` in its rule to be proved. A build without proofs works without it.",
        fix: "Add `const_eval = True`.",
        doc: A_CRATE,
    },
    Rule {
        id: "R503",
        severity: Severity::Setup,
        title: "Constant or static that the compiler has to compute",
        why: "A constant or a static that calls the library, such as `AtomicUsize::new(0)` or `size_of`, needs `const_eval = True` to be proved. So does a table that names other constants which are a `&str` or a slice, as in `&[(\"a\", A)]`. A build without proofs works without it.",
        fix: "Add `const_eval = True`. It isn't needed if the call is to a `const fn` of this crate.",
        doc: A_CRATE,
    },
    // ---- Review and notes --------------------------------------------------
    Rule {
        id: "R601",
        severity: Severity::Blocker,
        title: "`#![feature(..)]`",
        why: "Rattle refuses `#![feature(..)]` as an unknown attribute. Its docs describe stable Rust as of the 2024 edition and don't name the attribute: this is what its compiler does.",
        fix: "Remove the attribute, and rewrite what needs it in stable Rust.",
        doc: DIALECT,
    },
    Rule {
        id: "R602",
        severity: Severity::Review,
        title: "Impl for `str` or `[T]`",
        why: "`str` and `[T]` aren't types in Rattle. An impl of the crate's own trait for one builds, but it meets no bound: only a method call or a path can use it.",
        fix: "If generic code needs the impl, write it for `&str` or `&[T]`.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R603",
        severity: Severity::Info,
        title: "`#![no_std]`",
        why: "`#![no_std]` hides nothing in Rattle: `core` and `alloc` both name `std` if the crate depends on it.",
        fix: "Nothing to do, but a method of your own trait can become ambiguous with one of `std`'s.",
        doc: "rattle/tests/dialect/README.md#gotchas-in-lookup",
    },
    Rule {
        id: "R604",
        severity: Severity::Info,
        title: "Code for other targets is erased",
        why: "Rattle builds only for x86-64 Linux, and no `target_feature` holds. What a false `cfg` marks is erased before any other pass.",
        fix: "Nothing to do. These items weren't scanned.",
        doc: "rattle/tests/dialect/README.md#conditions",
    },
    Rule {
        id: "R605",
        severity: Severity::Review,
        title: "File could not be parsed",
        why: "rattleify couldn't parse this file, so nothing in it was checked.",
        fix: "Check that it compiles with rustc. If it does, it may use syntax newer than rattleify's parser.",
        doc: DIALECT,
    },
    Rule {
        id: "R606",
        severity: Severity::Review,
        title: "Module file not found",
        why: "rattleify couldn't find the file of a `mod` declaration, so that module wasn't checked.",
        fix: "Check the module's path. Rattle wants a `#[path]` to stay inside the folder of the crate's root.",
        doc: "rattle/tests/dialect/README.md#rs-files",
    },
    Rule {
        id: "R607",
        severity: Severity::Review,
        title: "`as_deref` on an `Option` of the crate's own type",
        why: "An impl of `Deref` to `str` or a slice gives a type of this crate its methods, but not `Option::as_deref`: Rattle refuses that call for it. rattleify can't see which `Option` a call is on, so it lists every `as_deref` in a crate that has such a type.",
        fix: "Where the `Option` holds the crate's type, write `.as_ref().map(|name| name.as_str())`. Elsewhere there is nothing to do.",
        doc: "rattle/tests/dialect/README.md#gotchas-in-lookup",
    },
    Rule {
        id: "R608",
        severity: Severity::Review,
        title: "`?Sized` parameter that a `&str` can't stand in for",
        why: "A `?Sized` parameter is never `str`, a slice or a `dyn` in Rattle. A `&str` can still be passed as a `&Q`, but only if the function just borrows its `Q` and bounds it by library traits alone. If another bound names `Q`, as in `K: Borrow<Q>`, if `Q` is in an `Option<&Q>`, a `Box<Q>` or the result, or if a bound of `Q` is a trait of this crate, a call that passes a `&str` or a slice is refused. The function itself builds.",
        fix: "If callers pass text or a slice, take a sized parameter and pass the reference, as in `K: PartialEq<Q>` with `&\"name\"`, or write the type itself in place of the parameter. If they never do, there is nothing to do.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R609",
        severity: Severity::Review,
        title: "Path to a method of a trait that the crate implements for `&str` or `&[T]`",
        why: "A call such as `PartialEq::eq(a, b)` takes a `&str` or a slice only if no crate but the library has an impl of that trait for such a reference. This crate has one, so the call is refused if its arguments are `&str`s or slices. rattleify can't see their types.",
        fix: "Write the operator or a method call, as in `a == b`. Where the arguments are sized, there is nothing to do.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R610",
        severity: Severity::Review,
        title: "Method of a trait given as a function, where a `&str` or a slice may go through it",
        why: "`.map(ToOwned::to_owned)` works in Rattle for a sized type, such as a `&String`, but not if it gets a `&str`, a `&Path` or a slice. `AsRef::as_ref`, `Deref::deref`, `Borrow::borrow` and the `mut` ones are refused in the same way if they give one. rattleify can't see the types.",
        fix: "Write the type's own function, as in `.map(str::to_owned)` and `.map(String::as_str)`, or a closure, as in `.map(|s| s.to_owned())`. Where every type has a size, there is nothing to do.",
        doc: "rattle/tests/dialect/README.md#what-has-no-size",
    },
    Rule {
        id: "R611",
        severity: Severity::Review,
        title: "`char::try_from`, `f32::try_from` or `f64::try_from`",
        why: "Rattle has `char::try_from` for a `u32` and not for a `u8`, and a float's only for a float. Rust has the rest because a `From` gives them. rattleify can't see the argument's type.",
        fix: "If the argument is one that `from` takes, call `from`. It can't fail.",
        doc: "rattle/library/core/README.md#traits-and-types",
    },
    Rule {
        id: "R701",
        severity: Severity::Blocker,
        title: "Port logic uses something from its bindings",
        why: "Rattle builds a port's logic as a crate of its own, from `src/port.rs` and the crate's own modules that it names. This name is at the crate's root and is neither one of those modules nor re-exported from one, so it belongs to the bindings in `src/lib.rs`, which Rattle doesn't build. Only a plain type comes along: a struct, an enum, a type alias or a constant with built-in derives and nothing implemented for it in `src/lib.rs`, which `rattleify init` repeats in the logic's root.",
        fix: "Move what the logic needs into `src/port.rs` or into a module of its own, and have the bindings call it there. `rattleify scan --whole` judges the crate as one instead.",
        doc: "rattle/tests/dialect/README.md#rs-files",
    },
    Rule {
        id: "R702",
        severity: Severity::Setup,
        title: "Port logic names an outside crate",
        why: "Rattle has no package manager, so a crate that the logic names has to be built by Rattle too, from source, by a rule that you write. Logic that names none is built as it is.",
        fix: "Write that part of the logic with `std` alone, or give the crate a Rattle rule and add its label to `deps`. `rattleify scan --deps` on the port reads that crate and the ones below it, and says which of them Rattle couldn't build.",
        doc: A_CRATE,
    },
    Rule {
        id: "R703",
        severity: Severity::Review,
        title: "Port logic names a crate that rattleify stands in for",
        why: "Rattle has no package manager, and can't build this crate as it is. `rattleify init` writes a small crate of the same name into the module, in safe Rust on `std` alone, with the part of the real crate that the logic of ports uses. It isn't the real crate: what it lacks doesn't compile, and it can differ where rattleify's tests don't look.",
        fix: "Build and run the replay: only that shows whether the stand-in is enough here. Its `README.md` lists what it has and how it differs. `rattleify init --no-stand-ins` leaves it out, and the crate is then yours to bring in.",
        doc: A_CRATE,
    },
];

pub fn rule(id: &str) -> &'static Rule {
    RULES
        .iter()
        .find(|rule| rule.id == id)
        .unwrap_or_else(|| panic!("no rule {id}"))
}

/// What holds for every crate in Rattle's Rust dialect, whatever its code.
pub const ALWAYS: &[&str] = &[
    "Integer overflow, division by zero and a bad index always panic. rustc's release builds wrap on overflow instead.",
    "A panic kills the process at once. Nothing unwinds and no destructor runs.",
    "A method call can pick another method than rustc does, with no warning (\"Gotchas in lookup\" in the dialect's README).",
    "A passing build proves memory safety only. The program may still panic, run forever or give a wrong answer.",
    "The only target is x86-64 Linux, and builds run through Bazel.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_docs_point_into_rattle() {
        let mut seen = HashSet::new();
        for rule in RULES {
            assert!(seen.insert(rule.id), "duplicate id {}", rule.id);
            assert!(
                rule.doc.starts_with("rattle/"),
                "{} cites {}",
                rule.id,
                rule.doc
            );
        }
    }
}
