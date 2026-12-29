use proc_macro::TokenStream;

#[proc_macro]
pub fn suite_magic(_input: TokenStream) -> TokenStream {
    "0x5359_4c58u32".parse().unwrap()
}

#[proc_macro_derive(SuiteMarker)]
pub fn derive_suite_marker(input: TokenStream) -> TokenStream {
    let src = input.to_string();
    let name = src
        .split_whitespace()
        .skip_while(|t| *t != "struct" && *t != "enum")
        .nth(1)
        .unwrap_or("Unknown")
        .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
    format!(
        "impl {name} {{ pub fn suite_marker(&self) -> &'static str {{ \"{name}:ok\" }} }}"
    )
    .parse()
    .unwrap()
}
