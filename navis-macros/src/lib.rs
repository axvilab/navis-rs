//! Macros of the Navis admin panel. Use them through the `navis` crate.

use proc_macro::TokenStream;
use quote::quote;
use syn::{ImplItem, ItemImpl, parse_macro_input};

/// Adds a resource to the panel. Put it on the resource's `impl Resource`:
///
/// ```ignore
/// pub struct Products;
///
/// #[navis::resource]
/// impl Resource for Products {
///     type Model = Product;
/// }
/// ```
///
/// The model's `query`, `find` and `delete` are generated per model and aren't on a trait, so the
/// attribute, which sees the concrete model, writes the few lines that call them. It also adds the
/// resource to the panel's list, so there is nowhere else to name it.
#[proc_macro_attribute]
pub fn resource(_arguments: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as ItemImpl);
    let resource = &item.self_ty;
    let model = item.items.iter().find_map(|item| match item {
        ImplItem::Type(alias) if alias.ident == "Model" => Some(&alias.ty),
        _ => None,
    });
    let Some(model) = model else {
        return syn::Error::new_spanned(&item, "a resource names its model: `type Model = Product;`")
            .to_compile_error()
            .into();
    };

    quote! {
        #item

        impl ::navis::__private::Queries for #resource {
            fn query() -> ::navis::__private::Builder<#model> {
                <#model>::query()
            }

            fn find(
                key: <#model as ::navis::__private::Model>::Key,
            ) -> impl ::std::future::Future<Output = ::navis::__private::Result<::std::option::Option<#model>>> + Send {
                <#model>::find(key)
            }

            fn delete(model: #model) -> impl ::std::future::Future<Output = ::navis::__private::Result<()>> + Send {
                model.delete()
            }
        }

        ::navis::__private::inventory::submit! {
            ::navis::__private::Registration::of::<#resource>()
        }
    }
    .into()
}
