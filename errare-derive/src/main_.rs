use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ItemFn;

pub(crate) fn expand(input: TokenStream2) -> syn::Result<TokenStream2> {
    let mut func: ItemFn = syn::parse2(input)?;

    if cfg!(feature = "tokio") && func.sig.asyncness.is_some() {
        let body = func.block.clone();
        let new_block: syn::Block = syn::parse_quote! {
            {
                ::errare::Errare::run(::errare::Config::default(), |_e| async move #body).await.unwrap()
            }
        };
        *func.block = new_block;
        func.attrs.insert(0, syn::parse_quote!(#[tokio::main]));
    } else {
        let init: syn::Stmt = syn::parse_quote! {
            let _ = ::errare::Errare::init(::errare::Config::default());
        };
        func.block.stmts.insert(0, init);
    }

    Ok(quote! { #func })
}
