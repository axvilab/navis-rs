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
/// Two settings go in the attribute:
///
/// - `input = StoreProduct` names the struct a form of the resource fills the model from, the
///   application's own `#[laravel::input(fills = Product)]`. The resource then has pages to
///   create and edit records, with a field for each field of the struct and the struct's
///   validation. Without it the resource only shows and deletes.
/// - `policy = ProductPolicy` asks the model's policy who may do what. Without it, everyone who
///   may enter the panel may do everything with the resource. The policy needs `view_any(user)`,
///   `create(user)`, `update(user, record)` and `delete(user, record)`.
#[proc_macro_attribute]
pub fn resource(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let settings = match Settings::parse(arguments) {
        Ok(settings) => settings,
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

    let access = access(resource, model, settings.policy.as_ref());
    let writes = writes(resource, model, settings.input.as_ref());

    quote! {
        #item

        #access

        #writes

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

/// What `#[navis::resource(..)]` was given.
#[derive(Default)]
struct Settings {
    input: Option<Type>,
    policy: Option<Path>,
}

impl Settings {
    fn parse(arguments: TokenStream) -> syn::Result<Self> {
        let mut settings = Self::default();
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("input") {
                settings.input = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("policy") {
                settings.policy = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("the settings here are `input = YourInput` and `policy = YourPolicy`"));
            }
            Ok(())
        });
        syn::parse::Parser::parse(parser, arguments)?;
        Ok(settings)
    }
}

/// Saving a record from a form: through the input struct, or not at all without one.
fn writes(resource: &Type, model: &Type, input: Option<&Type>) -> proc_macro2::TokenStream {
    let (fields, create, update) = match input {
        Some(input) => (
            quote! { ::std::option::Option::Some(::navis::__private::fields::<#input>()) },
            quote! {
                let input: #input = match request.validate().await {
                    ::std::result::Result::Ok(input) => input,
                    ::std::result::Result::Err(::navis::__private::ValidationError::Invalid(errors)) => {
                        return ::std::result::Result::Ok(::std::result::Result::Err(errors));
                    }
                    ::std::result::Result::Err(::navis::__private::ValidationError::Failed(error)) => {
                        return ::std::result::Result::Err(error);
                    }
                };
                ::std::result::Result::Ok(::std::result::Result::Ok(<#model>::create().fill(input).await?))
            },
            quote! {
                let input: #input = match request.validate().await {
                    ::std::result::Result::Ok(input) => input,
                    ::std::result::Result::Err(::navis::__private::ValidationError::Invalid(errors)) => {
                        return ::std::result::Result::Ok(::std::result::Result::Err(errors));
                    }
                    ::std::result::Result::Err(::navis::__private::ValidationError::Failed(error)) => {
                        return ::std::result::Result::Err(error);
                    }
                };
                record.update().fill(input).await?;
                ::std::result::Result::Ok(::std::result::Result::Ok(record))
            },
        ),
        None => (
            quote! { ::std::option::Option::None },
            quote! { ::std::result::Result::Err(::navis::__private::not_found()) },
            quote! { ::std::result::Result::Err(::navis::__private::not_found()) },
        ),
    };
    quote! {
        impl ::navis::__private::Writes for #resource {
            fn fields() -> ::std::option::Option<::std::vec::Vec<::navis::__private::Field>> {
                #fields
            }

            #[allow(unused_variables)]
            async fn create(
                request: &::navis::__private::Request,
            ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                #create
            }

            #[allow(unused_variables, unused_mut)]
            async fn update(
                request: &::navis::__private::Request,
                mut record: #model,
            ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                #update
            }
        }
    }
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
