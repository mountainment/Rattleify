use proc_macro::TokenStream;

#[proc_macro_derive(Nothing)]
pub fn nothing(_input: TokenStream) -> TokenStream {
    under::empty().parse().unwrap()
}
