use proc_macro::{Delimiter, Ident, Span, TokenStream, TokenTree};

/// Marks what the app may call. Tauri wires those to its web view; here they
/// are called directly, so all it does is make them reachable from outside.
#[proc_macro_attribute]
pub fn command(_: TokenStream, item: TokenStream) -> TokenStream {
    let mut out = Vec::new();
    let mut rest = item.into_iter().peekable();
    while let Some(TokenTree::Punct(mark)) = rest.peek() {
        if mark.as_char() != '#' {
            break;
        }
        out.extend(rest.by_ref().take(2));
    }
    if matches!(rest.peek(), Some(TokenTree::Ident(word)) if word.to_string() == "pub") {
        rest.next();
        if matches!(rest.peek(), Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis) {
            rest.next();
        }
    }
    out.push(TokenTree::Ident(Ident::new("pub", Span::call_site())));
    out.extend(rest);
    out.into_iter().collect()
}
