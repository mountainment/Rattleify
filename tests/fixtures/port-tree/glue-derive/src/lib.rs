use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn exported(_arguments: TokenStream, item: TokenStream) -> TokenStream {
    item
}
