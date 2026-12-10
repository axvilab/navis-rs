//! Macros of the Navis admin panel. Use them through the `navis` crate.

use proc_macro::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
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
/// The model's `query` and `delete` are generated per model and aren't on a trait, so the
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
/// - `relations(author, comments, images)` names the model's relations the panel uses, by the
///   relation's own name, so a name that isn't one doesn't compile. What each is comes from the
///   method the model has for it. Two settings, in brackets after a name, say what the model
///   can't: `comments(by = Comment::post)` names the related model's relation back when it has
///   two, and `author(owner = User::email)` the related column a belongs-to's key holds when it
///   isn't the related model's key. `products(join = Placement)` names a many-to-many's join
///   row, whose columns its related list may then show and switch. `lines(through =
///   Customer::orders)` says a has-many-through or has-one-through is one, naming the relation
///   it goes through first as the model's declaration does: the panel only reads its records.
/// - `sync(tags)` names a many-to-many relation whose links a form writes, from the input
///   struct's field of the same name, the related records' keys (`#[fill(skip)] pub tags:
///   Vec<i64>`); it needn't be in `relations(..)` too. The record and its links are saved
///   together or not at all. `sync(tags(join = PostTag))` names its join row, whose columns
///   take their defaults on a new link.
/// - `policy = ProductPolicy` asks the model's policy who may do what. Without it, everyone who
///   may enter the panel may do everything with the resource. The policy needs `view_any(user)`,
///   `view(user, record)`, `create(user)`, `update(user, record)` and `delete(user, record)`.
///
/// In the `impl`, besides the trait's own items, a resource may write which records a user sees
/// at all, from the model's whole table and the signed-in user, of the application's own type:
///
/// ```ignore
/// fn query(query: Builder<Order>, user: &User) -> Builder<Order> {
///     if user.is_admin { query } else { query.filter(Order::customer_id.eq(user.id)) }
/// }
/// ```
///
/// Every record the resource reads goes through it: the table, its search, filters, count and
/// download, the forms and saving, and every action. A record outside it is a 404, as one that
/// isn't there. The attribute takes it out of the trait's `impl`, as the trait can't name the
/// application's user type.
#[proc_macro_attribute]
pub fn resource(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let settings = match Settings::parse(arguments) {
        Ok(settings) => settings,
        Err(error) => return error.to_compile_error().into(),
    };
    let mut item = parse_macro_input!(item as ItemImpl);
    let scope = match take_scope(&mut item) {
        Ok(scope) => scope,
        Err(error) => return error.to_compile_error().into(),
    };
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
    // `fn query` always gets the model's whole table; any other query, such as a relation's,
    // keeps to what it returns by key, so a scope that starts a query of its own can't replace
    // the relation.
    let (scoped, scope_impl) = match &scope {
        Some((function, user)) => (
            quote! {
                fn scoped(
                    request: &::navis::__private::Request,
                ) -> impl ::std::future::Future<Output = ::navis::__private::Result<::navis::__private::Builder<#model>>> + Send {
                    async move {
                        let ::std::option::Option::Some(user) = request.user::<#user>().await? else {
                            return ::std::result::Result::Err(::navis::__private::forbidden());
                        };
                        ::std::result::Result::Ok(#resource::query(<#model>::query(), &user))
                    }
                }

                fn scoped_from(
                    request: &::navis::__private::Request,
                    base: ::navis::__private::Builder<#model>,
                ) -> impl ::std::future::Future<Output = ::navis::__private::Result<::navis::__private::Builder<#model>>> + Send {
                    async move {
                        let scoped = <Self as ::navis::__private::Queries>::scoped(request).await?;
                        ::std::result::Result::Ok(::navis::__private::within(base, scoped))
                    }
                }
            },
            quote! {
                impl #resource {
                    #function
                }
            },
        ),
        None => (
            quote! {
                #[allow(unused_variables)]
                fn scoped_from(
                    request: &::navis::__private::Request,
                    base: ::navis::__private::Builder<#model>,
                ) -> impl ::std::future::Future<Output = ::navis::__private::Result<::navis::__private::Builder<#model>>> + Send {
                    async move { ::std::result::Result::Ok(base) }
                }
            },
            quote! {},
        ),
    };
    let writes = match writes(resource, model, &settings) {
        Ok(writes) => writes,
        Err(error) => return error.to_compile_error().into(),
    };
    let relations = relations(resource, model, &settings.relations);

    quote! {
        #item

        #access

        #writes

        #relations

        #scope_impl

        impl ::navis::__private::Queries for #resource {
            fn query() -> ::navis::__private::Builder<#model> {
                <#model>::query()
            }

            #scoped

            fn delete(model: #model) -> impl ::std::future::Future<Output = ::navis::__private::Result<()>> + Send {
                model.delete()
            }

            fn parse_key(text: &str) -> ::std::option::Option<<#model as ::navis::__private::Model>::Key> {
                // Only a key as the panel writes it: `05` or `+5` would name record 5 here and
                // none where the key is read back from its text.
                text.parse()
                    .ok()
                    .filter(|key: &<#model as ::navis::__private::Model>::Key| ::std::string::ToString::to_string(key) == text)
            }
        }

        ::navis::__private::inventory::submit! {
            ::navis::__private::Registration::of::<#resource>()
        }
    }
    .into()
}

/// Takes the resource's `fn query(query, user: &User)` out of the trait's `impl`, with the
/// user's type, when it has one.
fn take_scope(item: &mut ItemImpl) -> syn::Result<Option<(syn::ImplItemFn, Type)>> {
    let Some(at) = item
        .items
        .iter()
        .position(|item| matches!(item, ImplItem::Fn(function) if function.sig.ident == "query"))
    else {
        return Ok(None);
    };
    let ImplItem::Fn(function) = item.items.remove(at) else {
        return Ok(None);
    };
    let shape = "a resource's query is `fn query(query: Builder<Order>, user: &User) -> Builder<Order>`";
    if function.sig.asyncness.is_some() || function.sig.inputs.len() != 2 {
        return Err(syn::Error::new_spanned(&function.sig, shape));
    }
    let user = match function.sig.inputs.iter().nth(1) {
        Some(syn::FnArg::Typed(argument)) => match &*argument.ty {
            Type::Reference(reference) if reference.mutability.is_none() => (*reference.elem).clone(),
            other => return Err(syn::Error::new_spanned(other, shape)),
        },
        _ => return Err(syn::Error::new_spanned(&function.sig, shape)),
    };
    Ok(Some((function, user)))
}

/// What `#[navis::resource(..)]` was given.
#[derive(Default)]
struct Settings {
    input: Option<Type>,
    policy: Option<Path>,
    files: Vec<syn::Ident>,
    json: Vec<syn::Ident>,
    relations: Vec<Relation>,
}

/// A relation named in `relations(..)` or `sync(..)`, with its settings.
struct Relation {
    name: syn::Ident,
    by: Option<Path>,
    owner: Option<Path>,
    through: Option<Path>,
    join: Option<Type>,
    sync: bool,
}

impl Relation {
    /// The relation `meta` names, with what its brackets say; `sync` for one in `sync(..)`.
    fn parse(meta: &syn::meta::ParseNestedMeta<'_>, sync: bool) -> syn::Result<Self> {
        let name = meta
            .path
            .get_ident()
            .ok_or_else(|| meta.error("a relation is named by its field name"))?
            .clone();
        let mut relation = Self {
            name,
            by: None,
            owner: None,
            through: None,
            join: None,
            sync,
        };
        if meta.input.peek(syn::token::Paren) {
            meta.parse_nested_meta(|setting| {
                if setting.path.is_ident("by") && !sync {
                    relation.by = Some(setting.value()?.parse()?);
                } else if setting.path.is_ident("owner") && !sync {
                    relation.owner = Some(setting.value()?.parse()?);
                } else if setting.path.is_ident("through") && !sync {
                    relation.through = Some(setting.value()?.parse()?);
                } else if setting.path.is_ident("join") {
                    relation.join = Some(setting.value()?.parse()?);
                } else if sync {
                    return Err(setting.error("a relation in `sync(..)` takes `join = JoinRow`"));
                } else {
                    return Err(setting.error(
                        "a relation's settings are `by = Child::relation`, `owner = Related::column`, `through = Model::relation` and, for a many-to-many, `join = JoinRow`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(relation)
    }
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
            } else if meta.path.is_ident("relations") || meta.path.is_ident("sync") {
                let sync = meta.path.is_ident("sync");
                meta.parse_nested_meta(|named| {
                    let relation = Relation::parse(&named, sync)?;
                    if settings.relations.iter().any(|kept| kept.name == relation.name) {
                        return Err(named.error("this relation is named already; name it once"));
                    }
                    settings.relations.push(relation);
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
                    "the settings here are `input = YourInput`, `files(field, ..)`, `json(field, ..)`, `relations(name, ..)`, `sync(name, ..)` and `policy = YourPolicy`",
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
    let synced: Vec<&syn::Ident> = settings
        .relations
        .iter()
        .filter(|relation| relation.sync)
        .map(|relation| &relation.name)
        .collect();
    let Some(input) = settings.input.as_ref() else {
        if let Some(field) = files.first().or(json.first()) {
            return Err(syn::Error::new_spanned(
                field,
                "these fields belong to a form: name its `input = ..` too",
            ));
        }
        if let Some(relation) = synced.first() {
            return Err(syn::Error::new_spanned(
                relation,
                "a form writes the links of a relation in `sync(..)`: name its `input = ..` too",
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
                    _links: &::navis::__private::Links,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    ::std::result::Result::Err(::navis::__private::not_found())
                }

                async fn update(
                    _request: &::navis::__private::Request,
                    _record: #model,
                    _uploads: &::navis::__private::Uploads,
                    _links: &::navis::__private::Links,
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
    // The keys a relation in `sync(..)` links to, from the input's field of the relation's name;
    // a missing field is reported at the relation.
    let put_links = synced.iter().map(|relation| {
        let name = relation.to_string();
        quote_spanned! {relation.span()=>
            links.put(#name, ::navis::__private::SyncKeys::keys(&input.#relation));
        }
    });
    let take = quote! {
        #( let #taken = ::navis::__private::Taken::of(&mut input.#files); )*
        #( let #json_taken = ::std::mem::take(&mut input.#json); )*
        #( #put_links )*
    };
    let write_json = quote! {
        #( write = write.#json(::navis::__private::AsJson::into_json(#json_taken)); )*
    };
    let olds: Vec<syn::Ident> = files
        .iter()
        .map(|file| quote::format_ident!("__navis_old_{}", file))
        .collect();
    let gones: Vec<syn::Ident> = files
        .iter()
        .map(|file| quote::format_ident!("__navis_gone_{}", file))
        .collect();
    let store_new = quote! {
        #(
            if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &[]).await? {
                write = write.#files(value);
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

            #[allow(unused_mut, unused_variables)]
            async fn create(
                request: &::navis::__private::Request,
                uploads: &::navis::__private::Uploads,
                links: &::navis::__private::Links,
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

            #[allow(unused_mut, unused_variables)]
            async fn update(
                request: &::navis::__private::Request,
                mut record: #model,
                uploads: &::navis::__private::Uploads,
                links: &::navis::__private::Links,
            ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                #validate
                #take
                // The files the record points at now, and those it stops pointing at, deleted
                // once the whole save is done.
                #(
                    let #olds = ::navis::__private::StoredPaths::stored_paths(&record.#files);
                    let #gones = #taken.gone(uploads, #names, &#olds);
                )*
                let saved = async {
                    let mut write = record.update().fill(input);
                    #write_json
                    #(
                        if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &#olds).await? {
                            write = write.#files(value);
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
                #(
                    for path in &#gones {
                        uploads.forget_later(#names, path);
                    }
                )*
                ::std::result::Result::Ok(::std::result::Result::Ok(record))
            }
        }
    })
}

/// The relations the attribute names, each through the model's own method, so a name that isn't
/// one of its relations doesn't compile. Which kind each is, the probe's traits find from what
/// the method returns, the first of them that fits.
fn relations(resource: &Type, model: &Type, relations: &[Relation]) -> proc_macro2::TokenStream {
    let specs = relations.iter().map(|relation| {
        let name = &relation.name;
        let text = name.to_string();
        // Each setting's mistake is reported at the setting.
        let by = relation.by.as_ref().map(|by| quote_spanned! {by.span()=> .by(#by) });
        let owner = relation
            .owner
            .as_ref()
            .map(|owner| quote_spanned! {owner.span()=> .owner(#owner) });
        let through = relation
            .through
            .as_ref()
            .map(|through| quote_spanned! {through.span()=> .through(#through) });
        let join = relation
            .join
            .as_ref()
            .map(|join| quote_spanned! {join.span()=> .join(::std::marker::PhantomData::<#join>) });
        let sync = relation.sync.then(|| quote_spanned! {name.span()=> .sync() });
        quote! {
            (&&&::navis::__private::Probe::<#model, _>::new(<#model>::#name))
                .declare(#text) #by #owner #through #join #sync .spec()
        }
    });
    quote! {
        impl ::navis::__private::Relating for #resource {
            fn declared() -> ::std::vec::Vec<::navis::__private::RelationSpec> {
                #[allow(unused_imports)]
                use ::navis::__private::{ToMany as _, ToModel as _, ToMorph as _};
                ::std::vec![#(#specs),*]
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
                match operation {
                    ::navis::__private::Operation::ViewAny => request.can(#policy::view_any, ()).await,
                    ::navis::__private::Operation::View(record) => request.can(#policy::view, record).await,
                    ::navis::__private::Operation::Create => request.can(#policy::create, ()).await,
                    ::navis::__private::Operation::Update(record) => request.can(#policy::update, record).await,
                    ::navis::__private::Operation::Delete(record) => request.can(#policy::delete, record).await,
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
                operation: ::navis::__private::Operation<'_, #model>,
            ) -> ::navis::__private::Result<bool> {
                #answer
            }
        }
    }
}

/// An application's own page of the panel: `#[navis::page(icon = Icon::ChartBar, group =
/// "Sales", allowed = can_see_reports)]` on `async fn reports(cx: PageContext<User>) ->
/// navis::Result<Page>`. `slug` and `label` default to the function's name; `sort` orders the
/// pages of a group.
#[proc_macro_attribute]
pub fn page(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as syn::ItemFn);
    let mut slug: Option<syn::LitStr> = None;
    let mut label: Option<syn::LitStr> = None;
    let mut icon: Option<syn::Expr> = None;
    let mut group: Option<syn::LitStr> = None;
    let mut sort: Option<syn::LitInt> = None;
    let mut allowed: Option<Path> = None;
    let mut badge: Option<Path> = None;
    let mut resource: Option<Path> = None;
    let mut submit: Option<Path> = None;
    let mut submit_key: Option<proc_macro2::Span> = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("slug") {
            slug = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("label") {
            label = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("icon") {
            icon = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("group") {
            group = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("sort") {
            sort = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("allowed") {
            allowed = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("badge") {
            badge = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("resource") {
            resource = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("submit") {
            submit_key = Some(meta.path.span());
            submit = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error("a page takes slug, label, icon, group, sort, allowed, badge, resource and submit"));
        }
        Ok(())
    });
    parse_macro_input!(arguments with parser);

    let name = &function.sig.ident;
    if function.sig.asyncness.is_none() {
        return syn::Error::new(function.sig.span(), "a page is an `async fn`")
            .to_compile_error()
            .into();
    }
    let (user, record, context) = match page_user(&function) {
        Ok(found) => found,
        Err(error) => return error.to_compile_error().into(),
    };
    if record.is_some() && resource.is_none() {
        return syn::Error::new(
            context,
            "a page of one record belongs to a resource: add `resource = YourResource`",
        )
        .to_compile_error()
        .into();
    }
    if resource.is_some() && (badge.is_some() || group.is_some() || sort.is_some()) {
        return syn::Error::new(
            function.sig.ident.span(),
            "a resource's page isn't in the menu, so it takes no `badge`, `group` or `sort`",
        )
        .to_compile_error()
        .into();
    }
    let words = name.to_string();
    let slug = slug.map_or_else(|| words.replace('_', "-"), |slug| slug.value());
    let label = label.map_or_else(
        || {
            let spaced = words.replace('_', " ");
            let mut chars = spaced.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        },
        |label| label.value(),
    );
    let icon = icon.map_or_else(|| quote!(None), |icon| quote!(Some(#icon)));
    let group = group.map_or_else(|| quote!(None), |group| quote!(Some(#group)));
    let sort = sort.map_or_else(|| quote!(0), |sort| quote!(#sort));
    let allowed = allowed.map_or_else(
        || quote!(None),
        |allowed| {
            let check = match &record {
                Some(record) => quote! {
                    match (user.downcast_ref::<#user>(), record.and_then(|record| record.downcast_ref::<#record>())) {
                        (Some(user), Some(record)) => #allowed(user, record),
                        _ => false,
                    }
                },
                None => quote!(user.downcast_ref::<#user>().is_some_and(|user| #allowed(user))),
            };
            quote!(Some({
                fn __navis_allowed(
                    user: &dyn ::std::any::Any,
                    record: ::std::option::Option<&dyn ::std::any::Any>,
                ) -> bool {
                    let _ = &record;
                    #check
                }
                __navis_allowed
            }))
        },
    );
    let badge = badge.map_or_else(
        || quote!(None),
        |badge| {
            quote!(Some({
                fn __navis_badge(
                    cx: ::navis::__private::ErasedPage,
                ) -> ::std::pin::Pin<
                    ::std::boxed::Box<
                        dyn ::std::future::Future<
                                Output = ::navis::__private::Result<::std::option::Option<::navis::block::Badge>>,
                            > + Send,
                    >,
                > {
                    ::std::boxed::Box::pin(async move { #badge(cx.typed::<#user>()?).await })
                }
                __navis_badge
            }))
        },
    );
    // Each argument extracted as the framework extracts a route handler's, in the order written.
    let arguments: Vec<_> = (0..function.sig.inputs.len())
        .map(|index| quote::format_ident!("__navis_argument_{index}"))
        .collect();
    let extracts = function.sig.inputs.iter().zip(&arguments).map(|(input, argument)| {
        let kind = match input {
            syn::FnArg::Typed(typed) => &typed.ty,
            syn::FnArg::Receiver(receiver) => &receiver.ty,
        };
        quote_spanned! {kind.span()=>
            let #argument = ::navis::__private::extract::<#kind>(&mut parts).await?;
        }
    });
    let resource_id = resource.as_ref().map_or_else(
        || quote!(None),
        |resource| quote!(Some(::std::any::TypeId::of::<#resource>)),
    );
    let record_id = record.as_ref().map_or_else(
        || quote!(None),
        |record| quote!(Some(::std::any::TypeId::of::<#record>)),
    );
    // `submit = ..` is deprecated; an attribute's key can't say so, so a call does, at the key.
    let deprecated = submit_key.map(|key| {
        quote_spanned! {key=>
            ::navis::__private::submit_key();
        }
    });
    let submit = submit.as_ref().map_or_else(
        || quote!(None),
        |submit| {
            quote!(Some({
                fn __navis_submit<'a>(
                    parts: ::navis::__private::Parts,
                    request: &'a ::navis::__private::Request,
                ) -> ::std::pin::Pin<
                    ::std::boxed::Box<
                        dyn ::std::future::Future<Output = ::navis::__private::Result<::navis::Done>> + Send + 'a,
                    >,
                > {
                    #deprecated
                    ::navis::__private::submit(parts, request, #submit)
                }
                __navis_submit
            }))
        },
    );
    let page_name = name.to_string();
    // The function's `allow`s reach the code written for it: `#[allow(deprecated)]` quiets
    // `submit = ..`.
    let allows = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("allow"));
    quote! {
        #function

        #(#allows)*
        const _: () = {
            fn __navis_render(
                mut parts: ::navis::__private::Parts,
            ) -> ::std::pin::Pin<
                ::std::boxed::Box<
                    dyn ::std::future::Future<Output = ::navis::__private::Result<::navis::Page>> + Send,
                >,
            > {
                ::std::boxed::Box::pin(async move {
                    #(#extracts)*
                    #name(#(#arguments),*).await
                })
            }
            ::navis::__private::inventory::submit! {
                ::navis::__private::PageRegistration {
                    name: #page_name,
                    slug: #slug,
                    label: #label,
                    icon: #icon,
                    group: #group,
                    sort: #sort,
                    user: ::std::any::TypeId::of::<#user>,
                    allowed: #allowed,
                    render: __navis_render,
                    badge: #badge,
                    resource: #resource_id,
                    record: #record_id,
                    submit: #submit,
                }
            }
        };
    }
    .into()
}

/// The page's user type, its record type when it takes a `RecordContext<User, Model>`, and
/// where its context argument is: a page takes exactly one context beside any other extractor.
fn page_user(function: &syn::ItemFn) -> syn::Result<(Type, Option<Type>, proc_macro2::Span)> {
    let mut found = None;
    for input in &function.sig.inputs {
        let syn::FnArg::Typed(argument) = input else {
            return Err(syn::Error::new(
                input.span(),
                "a page is a free `async fn`, without `self`",
            ));
        };
        let Some((user, record)) = context_of(&argument.ty) else {
            continue;
        };
        if found.is_some() {
            return Err(syn::Error::new(
                argument.span(),
                "a page takes one context: a `PageContext<YourUser>` or a `RecordContext<YourUser, Model>`, not two",
            ));
        }
        found = Some((user, record, argument.span()));
    }
    found.ok_or_else(|| {
        syn::Error::new(
            function.sig.paren_token.span.join(),
            "a page takes a context, `cx: PageContext<YourUser>`, or `cx: RecordContext<YourUser, Model>` on a resource, beside any other extractor",
        )
    })
}

/// The user type of `PageContext<User>`, and the record type too of `RecordContext<User, Model>`.
fn context_of(kind: &Type) -> Option<(Type, Option<Type>)> {
    let Type::Path(path) = kind else {
        return None;
    };
    let last = path.path.segments.last()?;
    let syn::PathArguments::AngleBracketed(generics) = &last.arguments else {
        return None;
    };
    let mut types = generics.args.iter().filter_map(|argument| match argument {
        syn::GenericArgument::Type(kind) => Some(kind.clone()),
        _ => None,
    });
    match (
        last.ident.to_string().as_str(),
        types.next(),
        types.next(),
        types.next(),
    ) {
        ("PageContext", Some(user), None, None) => Some((user, None)),
        ("RecordContext", Some(user), Some(record), None) => Some((user, Some(record))),
        _ => None,
    }
}

/// Gives an input struct's fields typed names for `InputForm::field`: `Message::body` is the
/// field `body` of `Message`, so a mistyped or removed field doesn't compile.
///
/// ```ignore
/// #[laravel::input]
/// #[derive(navis::Fields)]
/// pub struct Message {
///     pub subject: String,
///     pub body: String,
/// }
///
/// InputForm::new().run(send_message).field(Message::body).textarea()
/// ```
#[proc_macro_derive(Fields)]
pub fn fields(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as syn::DeriveInput);
    let name = &input.ident;
    let syn::Data::Struct(syn::DataStruct {
        fields: syn::Fields::Named(fields),
        ..
    }) = &input.data
    else {
        return syn::Error::new(
            name.span(),
            "`navis::Fields` names the fields of a struct with named fields",
        )
        .to_compile_error()
        .into();
    };
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let consts = fields.named.iter().filter_map(|field| {
        let ident = field.ident.as_ref()?;
        let kind = &field.ty;
        let text = ident.to_string();
        let text = text.strip_prefix("r#").unwrap_or(&text).to_owned();
        Some(quote! {
            #[allow(non_upper_case_globals, missing_docs)]
            pub const #ident: ::navis::InputField<Self, #kind> = ::navis::InputField::new(#text);
        })
    });
    quote! {
        impl #impl_generics #name #type_generics #where_clause {
            #(#consts)*
        }
    }
    .into()
}
