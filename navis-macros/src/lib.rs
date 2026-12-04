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
/// The settings that go in the attribute:
///
/// - `input = StoreProduct` names the struct a form of the resource fills the model from, the
///   application's own `#[laravel::input(fills = Product)]`. The resource then has pages to
///   create and edit records, with a field for each field of the struct and the struct's
///   validation. Without it the resource only shows and deletes.
/// - `files(photo, manual)` names the input struct's file fields (`UploadedFile` with
///   `#[fill(skip)]`). The panel stores each file and writes where it went into the model's
///   column of the same name, an `Option<String>`; a new file replaces the old one.
/// - `json(tags, parts)` names the input struct's lists and maps (`Vec<String>`, `Vec<Part>`,
///   `BTreeMap<String, String>`, with `#[fill(skip)]`) that fill a JSON column of the same name,
///   such as `Json<Vec<String>>`: the panel writes them there.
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
    let writes = match writes(resource, model, &settings) {
        Ok(writes) => writes,
        Err(error) => return error.to_compile_error().into(),
    };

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
    files: Vec<syn::Ident>,
    json: Vec<syn::Ident>,
}

impl Settings {
    fn parse(arguments: TokenStream) -> syn::Result<Self> {
        let mut settings = Self::default();
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("input") {
                settings.input = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("policy") {
                settings.policy = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("files") {
                meta.parse_nested_meta(|file| {
                    let name = file
                        .path
                        .get_ident()
                        .ok_or_else(|| file.error("a file field is named by its field name"))?;
                    settings.files.push(name.clone());
                    Ok(())
                })?;
            } else if meta.path.is_ident("json") {
                meta.parse_nested_meta(|field| {
                    let name = field
                        .path
                        .get_ident()
                        .ok_or_else(|| field.error("a field is named by its field name"))?;
                    settings.json.push(name.clone());
                    Ok(())
                })?;
            } else {
                return Err(meta.error(
                    "the settings here are `input = YourInput`, `files(field, ..)`, `json(field, ..)` and `policy = YourPolicy`",
                ));
            }
            Ok(())
        });
        syn::parse::Parser::parse(parser, arguments)?;
        Ok(settings)
    }
}

/// Saving a record from a form: through the input struct, or not at all without one. Each file
/// field is taken out of the struct before it fills the model, stored, and its path written into
/// the column of the same name.
fn writes(resource: &Type, model: &Type, settings: &Settings) -> syn::Result<proc_macro2::TokenStream> {
    let files = &settings.files;
    let json = &settings.json;
    let Some(input) = settings.input.as_ref() else {
        if let Some(field) = files.first().or(json.first()) {
            return Err(syn::Error::new_spanned(
                field,
                "these fields belong to a form: name its `input = ..` too",
            ));
        }
        return Ok(quote! {
            impl ::navis::__private::Writes for #resource {
                fn fields() -> ::std::option::Option<::std::vec::Vec<::navis::__private::Field>> {
                    ::std::option::Option::None
                }

                fn files() -> &'static [&'static str] {
                    &[]
                }

                fn json() -> &'static [&'static str] {
                    &[]
                }

                async fn create(
                    _request: &::navis::__private::Request,
                    _uploads: &::navis::__private::Uploads,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    ::std::result::Result::Err(::navis::__private::not_found())
                }

                async fn update(
                    _request: &::navis::__private::Request,
                    _record: #model,
                    _uploads: &::navis::__private::Uploads,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    ::std::result::Result::Err(::navis::__private::not_found())
                }
            }
        });
    };

    let validate = quote! {
        let mut input: #input = match request.validate().await {
            ::std::result::Result::Ok(input) => input,
            ::std::result::Result::Err(::navis::__private::ValidationError::Invalid(errors)) => {
                return ::std::result::Result::Ok(::std::result::Result::Err(errors));
            }
            ::std::result::Result::Err(::navis::__private::ValidationError::Failed(error)) => {
                return ::std::result::Result::Err(error);
            }
        };
    };
    let names: Vec<String> = files.iter().map(ToString::to_string).collect();
    let taken: Vec<syn::Ident> = files
        .iter()
        .map(|file| quote::format_ident!("__navis_{}", file))
        .collect();
    let json_names: Vec<String> = json.iter().map(ToString::to_string).collect();
    let json_taken: Vec<syn::Ident> = json
        .iter()
        .map(|field| quote::format_ident!("__navis_{}", field))
        .collect();
    let take = quote! {
        #( let #taken = ::navis::__private::UploadField::take_upload(&mut input.#files); )*
        #( let #json_taken = ::std::mem::take(&mut input.#json); )*
    };
    let write_json = quote! {
        #( write = write.#json(::navis::__private::AsJson::into_json(#json_taken)); )*
    };
    let store_new = quote! {
        #(
            if let ::std::option::Option::Some(file) = &#taken {
                write = write.#files(uploads.store(#names, file).await?);
            }
        )*
    };
    Ok(quote! {
        impl ::navis::__private::Writes for #resource {
            fn fields() -> ::std::option::Option<::std::vec::Vec<::navis::__private::Field>> {
                ::std::option::Option::Some(::navis::__private::fields::<#input>())
            }

            fn files() -> &'static [&'static str] {
                &[#(#names),*]
            }

            fn json() -> &'static [&'static str] {
                &[#(#json_names),*]
            }

            #[allow(unused_mut)]
            async fn create(
                request: &::navis::__private::Request,
                uploads: &::navis::__private::Uploads,
            ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                #validate
                #take
                // Files stored for a record that then isn't saved are deleted again.
                let saved = async {
                    let mut write = <#model>::create().fill(input);
                    #write_json
                    #store_new
                    write.await
                }
                .await;
                match saved {
                    ::std::result::Result::Ok(record) => ::std::result::Result::Ok(::std::result::Result::Ok(record)),
                    ::std::result::Result::Err(error) => {
                        uploads.undo().await;
                        ::std::result::Result::Err(error)
                    }
                }
            }

            #[allow(unused_mut)]
            async fn update(
                request: &::navis::__private::Request,
                mut record: #model,
                uploads: &::navis::__private::Uploads,
            ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                #validate
                #take
                // The files the record points at now, to delete once it points elsewhere.
                let mut replaced: ::std::vec::Vec<(&'static str, ::std::string::String)> = ::std::vec::Vec::new();
                #(
                    let old = ::navis::__private::StoredPath::stored_path(&record.#files);
                    let changed = #taken.is_some() || uploads.removed(#names);
                    if let (true, ::std::option::Option::Some(old)) = (changed, old) {
                        replaced.push((#names, old));
                    }
                )*
                let saved = async {
                    let mut write = record.update().fill(input);
                    #write_json
                    #(
                        if let ::std::option::Option::Some(file) = &#taken {
                            write = write.#files(uploads.store(#names, file).await?);
                        } else if uploads.removed(#names) {
                            write = write.#files(::std::option::Option::None::<::std::string::String>);
                        }
                    )*
                    write.await
                }
                .await;
                if let ::std::result::Result::Err(error) = saved {
                    // The record still points at its old files; the new ones go.
                    uploads.undo().await;
                    return ::std::result::Result::Err(error);
                }
                for (field, path) in replaced {
                    uploads.forget(field, &path).await;
                }
                ::std::result::Result::Ok(::std::result::Result::Ok(record))
            }
        }
    })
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
