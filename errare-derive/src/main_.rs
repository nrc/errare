use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ItemFn;

/// `#[errare::main]`, or `#[errare::test]` if `test`.
pub(crate) fn expand(input: TokenStream2, test: bool) -> syn::Result<TokenStream2> {
    let mut func: ItemFn = syn::parse2(input)?;

    let init: syn::Stmt = syn::parse_quote! {
        let _ = ::errare::Errare::init(::errare::Config::default());
    };
    func.block.stmts.insert(0, init);
    if test {
        func.attrs.insert(0, syn::parse_quote!(#[test]));
    }

    Ok(quote! { #func })
}
