use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ItemFn;

pub(crate) fn expand(input: TokenStream2) -> syn::Result<TokenStream2> {
    let mut func: ItemFn = syn::parse2(input)?;

    if cfg!(feature = "tokio") && func.sig.asyncness.is_some() {
        let body = func.block.clone();
        let new_block: syn::Block = syn::parse_quote! {
            {
                ::errare::Errare::run(::errare::Config::default(), |e| async move {
                    let _ = ::errare::Errare::set_global(e);
                    #body
                }).await.unwrap()
            }
        };
        *func.block = new_block;
        func.attrs.insert(0, syn::parse_quote!(#[tokio::test]));
    } else {
        let init: syn::Stmt = syn::parse_quote! {
            let e = ::errare::Errare::init(::errare::Config {
                context: ::errare::Context::ThreadLocal,
                ..::errare::Config::default()
            }).unwrap();
        };
        let set_global: syn::Stmt = syn::parse_quote! {
            let _ = ::errare::Errare::set_global(e);
        };
        func.block.stmts.insert(0, set_global);
        func.block.stmts.insert(0, init);
        func.attrs.insert(0, syn::parse_quote!(#[test]));
    }

    Ok(quote! { #func })
}
