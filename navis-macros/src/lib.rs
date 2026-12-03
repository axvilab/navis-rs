//! Macros of the Navis admin panel. Use them through the `navis` crate.

use proc_macro::TokenStream;
use quote::quote;
use syn::{ImplItem, ItemImpl, Path, Type, parse_macro_input};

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
///
/// Without a policy, everyone who may enter the panel may do everything with the resource. Name
/// the model's policy to ask it instead: `#[navis::resource(policy = ProductPolicy)]`. The policy
/// needs `view_any(user)`, `create(user)`, `update(user, record)` and `delete(user, record)`.
#[proc_macro_attribute]
pub fn resource(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let policy = match policy_of(arguments) {
        Ok(policy) => policy,
        Err(error) => return error.to_compile_error().into(),
    };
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

    let access = access(resource, model, policy.as_ref());

    quote! {
        #item

        #access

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

            fn parse_key(text: &str) -> ::std::option::Option<<#model as ::navis::__private::Model>::Key> {
                text.parse().ok()
            }
        }

        ::navis::__private::inventory::submit! {
            ::navis::__private::Registration::of::<#resource>()
        }
    }
    .into()
}

/// The policy named in `#[navis::resource(policy = ProductPolicy)]`, if any.
fn policy_of(arguments: TokenStream) -> syn::Result<Option<Path>> {
    let mut policy = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("policy") {
            policy = Some(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error("the only setting here is `policy = YourPolicy`"))
        }
    });
    syn::parse::Parser::parse(parser, arguments)?;
    Ok(policy)
}

/// Who may do what: the policy's answer, or "yes" when the resource names no policy.
fn access(resource: &Type, model: &Type, policy: Option<&Path>) -> proc_macro2::TokenStream {
    let (has_policy, answer) = match policy {
        Some(policy) => (
            true,
            quote! {
                match action {
                    ::navis::__private::Action::ViewAny => request.can(#policy::view_any, ()).await,
                    ::navis::__private::Action::Create => request.can(#policy::create, ()).await,
                    ::navis::__private::Action::Update(record) => request.can(#policy::update, record).await,
                    ::navis::__private::Action::Delete(record) => request.can(#policy::delete, record).await,
                }
            },
        ),
        None => (false, quote! { ::std::result::Result::Ok(true) }),
    };
    quote! {
        impl ::navis::__private::Access for #resource {
            const HAS_POLICY: bool = #has_policy;

            #[allow(unused_variables)]
            async fn allows(
                request: &::navis::__private::Request,
                action: ::navis::__private::Action<'_, #model>,
            ) -> ::navis::__private::Result<bool> {
                #answer
            }
        }
    }
}
