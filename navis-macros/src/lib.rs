//! Macros of the Navis admin panel. Use them through the `navis` crate.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use proc_macro::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{ImplItem, ItemImpl, Path, Type};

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
/// resource to the panel's list, so there is nowhere else to name it. It checks the resource's
/// address, its `SLUG` or, without one, the one it makes from its name and writes into the
/// `impl`: lower-case letters, digits, `-` and `_`, beginning and ending with a letter or a
/// digit, and none of the panel's own pages.
///
/// The settings that go in the attribute:
///
/// - `input = StoreProduct` names the struct a form of the resource fills the model from, the
///   application's own `#[laravel::input(fills = Product)]`. The resource then has pages to
///   create and edit records, with a field for each field of the struct and the struct's
///   validation. Without it, or a `store` or `update` of its own (below), the resource only
///   shows and deletes.
/// - `files(photo, manual)` names the input struct's file fields (`UploadedFile` with
///   `#[fill(skip)]`). The panel stores each file and writes where it went into the model's
///   column of the same name, an `Option<String>`; a new file replaces the old one.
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
/// - `rows(lines)` names a has-many whose records a form writes, from the input struct's field of
///   the same name, a `Vec` of the application's own `#[laravel::input(fills = OrderLine)]`
///   (`#[fill(skip)] pub lines: Vec<StoreLine>`) with the record's key in `#[fill(skip)] pub id:
///   Option<i64>`; it needn't be in `relations(..)` too. A row with a key changes that record, one
///   without creates one, and a record the form showed that didn't come back is deleted, together
///   with the parent or not at all. `rows(lines(key = uuid, position = OrderLine::position))`
///   names another field of the key, and the column that keeps the order of the rows.
/// - `policy = ProductPolicy` asks the model's policy who may do what. Without it, everyone who
///   may enter the panel may do everything with the resource, unless the `impl` has its own
///   `allowed` (below; not both). The policy needs `view_any(user)`, `view(user, record)`,
///   `create(user)`, `update(user, record)` and `delete(user, record)`.
/// - `plugin` marks a resource that a plugin brings: it is in the panel only when the plugin adds
///   it, `.resource::<Activities<U>>()`, and may be generic over the application's type of user.
///
/// In the `impl` a resource may write its own controller, each part optional, taken out of the
/// trait's `impl` as `fn query` is. Each takes any of the framework's extractors and exactly one
/// context, then what Navis prepared:
///
/// ```ignore
/// async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize>;
/// async fn edit(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize>;
/// async fn store(cx: PageContext<User>, input: &StorePost, create: CreateBuilder<Post>) -> navis::Result<Post>;
/// async fn update(cx: RecordContext<User, Post>, input: &UpdatePost, update: UpdateBuilder<'_, Post>) -> navis::Result<()>;
/// async fn destroy(cx: RecordContext<User, Post>, post: Post) -> navis::Result<()>;
/// async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool;
/// async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>>;
/// ```
///
/// `create` and `edit` say what the form for a new record and the form for a record start with:
/// what they answer, a struct or a map, fills the fields of the same names; without `edit` the
/// form shows the record. What the user typed into a form sent back still wins over them.
/// `store` and `update` name their input struct, in place of `input = ..` for their form; the
/// input is checked, its files stored and the builder filled before the handler runs, and the
/// whole save, the links of `sync(..)` with it, is one transaction. `destroy` deletes for the
/// delete button and bulk delete. `allowed` answers for every operation in place of a policy.
/// `badge` puts a badge beside the resource in the menu, as a page's `badge = ..` does.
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
    expand_resource(arguments, item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The resource as it is written and what the panel needs beside it.
fn expand_resource(arguments: TokenStream, item: TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let settings = Settings::parse(arguments)?;
    let mut item: ItemImpl = syn::parse(item)?;
    let scope = take_scope(&mut item)?;
    let handlers = Handlers::take(&mut item)?;
    with_cursor(&mut item);
    resource_slug(&mut item)?;
    let target = Target::of(&item);
    let (generics, resource, bounds) = target.split();
    let model = item.items.iter().find_map(|item| match item {
        ImplItem::Type(alias) if alias.ident == "Model" => Some(&alias.ty),
        _ => None,
    });
    let Some(model) = model else {
        return Err(syn::Error::new_spanned(
            &item,
            "a resource names its model: `type Model = Product;`",
        ));
    };
    if let (Some(_), Some(allowed)) = (&settings.policy, &handlers.allowed) {
        return Err(syn::Error::new(
            allowed.function.sig.ident.span(),
            "a resource says who may in one place: `policy = ..` in the attribute or `fn allowed` here, not both; `allowed` may still ask the policy",
        ));
    }

    let users = handlers.users(scope.as_ref().map(|(_, user)| user));
    let needs = handlers.needs(model);
    let access = access(
        &target,
        model,
        (
            settings.policy.as_ref(),
            handlers.allowed.as_ref(),
            handlers.badge.as_ref(),
        ),
        (&users, &needs),
    );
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
                        ::std::result::Result::Ok(<#resource>::query(<#model>::query(), &user))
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
                impl #generics #resource #bounds {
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
    let writes = writes(&target, model, &settings, &handlers)?;
    let relations = relations(&target, model, &settings, &handlers);
    let handler_impl = handlers.functions(&target);
    let user = handlers.user().or(scope.as_ref().map(|(_, user)| user));
    let for_panels = for_panels(&target, user);
    // A generic resource has no one type to register: only a plugin, which knows its user, adds it.
    let registered = (!settings.plugin && item.generics.params.is_empty()).then(|| {
        quote! {
            ::navis::__private::inventory::submit! {
                ::navis::__private::Registration::of::<#resource>()
            }
        }
    });

    Ok(quote! {
        #item

        #access

        #writes

        #relations

        #scope_impl

        #handler_impl

        impl #generics ::navis::__private::Queries for #resource #bounds {
            fn query() -> ::navis::__private::Builder<#model> {
                <#model>::query()
            }

            #scoped

            fn parse_key(text: &str) -> ::std::option::Option<<#model as ::navis::__private::Model>::Key> {
                // Only a key as the panel writes it: `05` or `+5` would name record 5 here and
                // none where the key is read back from its text.
                text.parse()
                    .ok()
                    .filter(|key: &<#model as ::navis::__private::Model>::Key| ::std::string::ToString::to_string(key) == text)
            }
        }

        #for_panels

        #registered
    })
}

/// The type an `impl Resource` is for, and the generics each `impl` written beside it repeats.
struct Target<'a> {
    resource: &'a Type,
    generics: &'a syn::Generics,
}

impl<'a> Target<'a> {
    fn of(item: &'a ItemImpl) -> Self {
        Self {
            resource: &item.self_ty,
            generics: &item.generics,
        }
    }

    /// `impl <1> Trait for <2> <3>`.
    fn split(&self) -> (syn::ImplGenerics<'a>, &'a Type, Option<&'a syn::WhereClause>) {
        let (generics, _, bounds) = self.generics.split_for_impl();
        (generics, self.resource, bounds)
    }
}

/// The panels that can have the resource: those of the user its functions name, or any panel when
/// they name none.
fn for_panels(target: &Target<'_>, user: Option<&Type>) -> proc_macro2::TokenStream {
    let (generics, resource, bounds) = target.split();
    match user {
        Some(user) => quote! {
            impl #generics ::navis::PanelResource<#user> for #resource #bounds {}
        },
        None => {
            let mut any = target.generics.clone();
            any.params.push(syn::parse_quote!(__NavisUser: ::navis::PanelUser));
            let (any, _, _) = any.split_for_impl();
            quote! {
                impl #any ::navis::PanelResource<__NavisUser> for #resource #bounds {}
            }
        }
    }
}

/// The resource's functions that return a container with a cursor, and the container's type:
/// a container whose chain gets a cursor is one more entry here.
const WITH_CURSOR: &[(&str, &str)] = &[
    ("table", "Table"),
    ("form", "Form"),
    ("view", "RecordView"),
    ("relations", "Relations"),
];

/// Writes the return type `Table<Product>` of the resource's `fn table`, and of each function
/// [`WITH_CURSOR`] names, as the trait declares it, `Table<Product, impl Complete>`, so the chain
/// may end on any finished item. A return type that names the state already is left as written.
/// The added bound keeps the span of the written type, so an error about it points there.
fn with_cursor(item: &mut ItemImpl) {
    for entry in &mut item.items {
        let ImplItem::Fn(function) = entry else {
            continue;
        };
        let Some((_, container)) = WITH_CURSOR.iter().find(|(name, _)| function.sig.ident == *name) else {
            continue;
        };
        let syn::ReturnType::Type(_, returned) = &mut function.sig.output else {
            continue;
        };
        let span = returned.span();
        let Type::Path(path) = returned.as_mut() else {
            continue;
        };
        let Some(last) = path.path.segments.last_mut() else {
            continue;
        };
        if last.ident != container {
            continue;
        }
        let syn::PathArguments::AngleBracketed(arguments) = &mut last.arguments else {
            continue;
        };
        if arguments.args.len() == 1 {
            arguments
                .args
                .push(syn::parse_quote_spanned!(span=> impl ::navis::Complete));
        }
    }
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

/// The resource's own controller: the handlers written in its `impl`, each optional, which the
/// attribute takes out of the trait's `impl` as it does `fn query`.
#[derive(Default)]
struct Handlers {
    create: Option<Handler>,
    edit: Option<Handler>,
    store: Option<Handler>,
    update: Option<Handler>,
    destroy: Option<Handler>,
    allowed: Option<Allowed>,
    badge: Option<Badge>,
}

/// A resource's `create`, `edit`, `store`, `update` or `destroy`.
struct Handler {
    function: syn::ImplItemFn,
    action: Action,
    /// The panel's user type, from the handler's context.
    user: Type,
    /// The types of the arguments extracted from the request, in order, the context among them.
    extracted: Vec<Type>,
    /// The input struct `store` and `update` take by reference: `input: &StorePost`.
    input: Option<Type>,
    /// Where its last argument's type is written: the builder, or the record.
    last: proc_macro2::Span,
}

/// A resource's `allowed`, with the panel's user type from its `&PageContext<User>`.
struct Allowed {
    function: syn::ImplItemFn,
    user: Type,
}

/// A resource's `badge` in the menu, with the panel's user type from its `PageContext<User>`.
struct Badge {
    function: syn::ImplItemFn,
    user: Type,
}

/// Which handler, and what its shape is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Create,
    Edit,
    Store,
    Update,
    Destroy,
}

impl Action {
    const fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Edit => "edit",
            Self::Store => "store",
            Self::Update => "update",
            Self::Destroy => "destroy",
        }
    }

    /// The state its arguments are extracted in, a type of `navis::state`.
    const fn state(self) -> &'static str {
        match self {
            Self::Create => "InCreate",
            Self::Edit => "InEdit",
            Self::Store => "InStore",
            Self::Update => "InUpdate",
            Self::Destroy => "InDestroy",
        }
    }

    /// The handler's shape, as its errors say it.
    const fn shape(self) -> &'static str {
        match self {
            Self::Create => {
                "a resource's `create` is `async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize>`, any other extractor beside the context"
            }
            Self::Edit => {
                "a resource's `edit` is `async fn edit(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize>`, any other extractor beside the context"
            }
            Self::Store => {
                "a resource's `store` is `async fn store(cx: PageContext<User>, input: &StorePost, create: CreateBuilder<Post>) -> navis::Result<Post>`, any other extractor before the input"
            }
            Self::Update => {
                "a resource's `update` is `async fn update(cx: RecordContext<User, Post>, input: &UpdatePost, update: UpdateBuilder<'_, Post>) -> navis::Result<()>`, any other extractor before the input"
            }
            Self::Destroy => {
                "a resource's `destroy` is `async fn destroy(cx: RecordContext<User, Post>, post: Post) -> navis::Result<()>`, any other extractor before the record"
            }
        }
    }

    /// How many of its last arguments Navis prepares itself: the input and the builder, the
    /// record, or none.
    const fn prepared(self) -> usize {
        match self {
            Self::Create | Self::Edit => 0,
            Self::Store | Self::Update => 2,
            Self::Destroy => 1,
        }
    }

    /// Whether it is about a record that is there already, and takes a `RecordContext`.
    const fn has_record(self) -> bool {
        matches!(self, Self::Edit | Self::Update | Self::Destroy)
    }
}

impl Handlers {
    /// The type of user the handlers name; the panel checks at start that they all name one.
    fn user(&self) -> Option<&Type> {
        self.written().next().map(|(_, user)| user)
    }

    /// The handlers of forms and of deleting, those the resource has.
    fn handlers(&self) -> impl Iterator<Item = &Handler> {
        [&self.create, &self.edit, &self.store, &self.update, &self.destroy]
            .into_iter()
            .flatten()
    }

    /// Every function taken out of the `impl`, with the type of user it names.
    fn written(&self) -> impl Iterator<Item = (&syn::ImplItemFn, &Type)> {
        self.handlers()
            .map(|handler| (&handler.function, &handler.user))
            .chain(self.allowed.as_ref().map(|allowed| (&allowed.function, &allowed.user)))
            .chain(self.badge.as_ref().map(|badge| (&badge.function, &badge.user)))
    }

    /// Takes the resource's handlers out of the trait's `impl`.
    fn take(item: &mut ItemImpl) -> syn::Result<Self> {
        let mut handlers = Self::default();
        let mut kept = Vec::with_capacity(item.items.len());
        for entry in std::mem::take(&mut item.items) {
            let ImplItem::Fn(function) = entry else {
                kept.push(entry);
                continue;
            };
            let name = function.sig.ident.to_string();
            match name.as_str() {
                "create" => handlers.create = Some(Handler::parse(function, Action::Create)?),
                "edit" => handlers.edit = Some(Handler::parse(function, Action::Edit)?),
                "store" => handlers.store = Some(Handler::parse(function, Action::Store)?),
                "update" => handlers.update = Some(Handler::parse(function, Action::Update)?),
                "destroy" => handlers.destroy = Some(Handler::parse(function, Action::Destroy)?),
                "allowed" => handlers.allowed = Some(Allowed::parse(function)?),
                "badge" => handlers.badge = Some(Badge::parse(function)?),
                _ => kept.push(ImplItem::Fn(function)),
            }
        }
        item.items = kept;
        Ok(handlers)
    }

    /// The handlers as the resource's own functions.
    fn functions(&self, target: &Target<'_>) -> proc_macro2::TokenStream {
        let functions: Vec<_> = self.written().map(|(function, _)| function).collect();
        if functions.is_empty() {
            return quote! {};
        }
        let (generics, resource, bounds) = target.split();
        quote! {
            impl #generics #resource #bounds {
                #(#functions)*
            }
        }
    }

    /// The types of user the handlers, `allowed` and `fn query`'s `user` are written for, by
    /// the function's name, for the panel to check at start against its own.
    fn users(&self, scope: Option<&Type>) -> proc_macro2::TokenStream {
        let users = self
            .written()
            .map(|(function, user)| (function.sig.ident.to_string(), user))
            .chain(scope.map(|user| ("query".to_owned(), user)))
            .map(|(name, user)| quote!((#name, ::navis::__private::UserType::of::<#user>())));
        quote! {
            fn users() -> ::std::vec::Vec<(&'static str, ::navis::__private::UserType)> {
                ::std::vec![#(#users),*]
            }
        }
    }

    /// What the handlers' extractors take besides the context, such as the parent of a related
    /// list, by the function's name: the panel reads it only for a handler that asks, and checks
    /// at start that it can be there.
    fn needs(&self, model: &Type) -> proc_macro2::TokenStream {
        let needs = self.handlers().flat_map(|handler| {
            let name = handler.action.name();
            let state = quote::format_ident!("{}", handler.action.state());
            // Through the probe: a type that isn't an extractor there is reported once, by its
            // extraction.
            handler.extracted.iter().map(move |kind| {
                quote! {
                    if let ::std::option::Option::Some(need) =
                        (&::navis::__private::NeedProbe::<#kind, ::navis::state::#state<#model>>::new()).need()
                    {
                        needs.push((#name, need));
                    }
                }
            })
        });
        quote! {
            fn needs() -> ::std::vec::Vec<(&'static str, ::navis::__private::Need)> {
                #[allow(unused_imports)]
                use ::navis::__private::{NeedOfAnything as _, NeedOfExtractor as _};
                #[allow(unused_mut)]
                let mut needs = ::std::vec::Vec::new();
                #(#needs)*
                needs
            }
        }
    }
}

impl Handler {
    fn parse(function: syn::ImplItemFn, action: Action) -> syn::Result<Self> {
        let shape = action.shape();
        if function.sig.asyncness.is_none() {
            return Err(syn::Error::new(function.sig.fn_token.span, shape));
        }
        let mut arguments = Vec::with_capacity(function.sig.inputs.len());
        for input in &function.sig.inputs {
            match input {
                syn::FnArg::Typed(argument) => arguments.push(argument),
                syn::FnArg::Receiver(receiver) => return Err(syn::Error::new(receiver.span(), shape)),
            }
        }
        let prepared = action.prepared();
        if arguments.len() <= prepared {
            return Err(syn::Error::new(function.sig.paren_token.span.join(), shape));
        }
        let (extracted, last) = arguments.split_at(arguments.len() - prepared);
        let input = match action {
            Action::Create | Action::Edit | Action::Destroy => None,
            Action::Store | Action::Update => match last.first().map(|argument| argument.ty.as_ref()) {
                Some(Type::Reference(reference)) if reference.mutability.is_none() => Some((*reference.elem).clone()),
                _ => {
                    return Err(syn::Error::new(
                        last.first()
                            .map_or_else(|| function.sig.span(), |argument| argument.span()),
                        format!("the input struct comes second to last, by reference: `input: &YourInput`; {shape}"),
                    ));
                }
            },
        };
        let mut context = None;
        for argument in extracted {
            let Some(found) = context_of(&argument.ty) else {
                continue;
            };
            if context.is_some() {
                return Err(syn::Error::new(
                    argument.span(),
                    format!("a resource's `{}` takes one context, not two", action.name()),
                ));
            }
            context = Some((found, argument.span()));
        }
        let Some(((user, record), span)) = context else {
            let wanted = if action.has_record() {
                "`cx: RecordContext<YourUser, YourModel>`"
            } else {
                "`cx: PageContext<YourUser>`"
            };
            return Err(syn::Error::new(
                function.sig.paren_token.span.join(),
                format!(
                    "a resource's `{}` takes a context, {wanted}, beside any other extractor",
                    action.name()
                ),
            ));
        };
        match (action.has_record(), &record) {
            (false, Some(_)) => {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "a new record has no record yet: `{}` takes `cx: PageContext<YourUser>`",
                        action.name()
                    ),
                ));
            }
            (true, None) => {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "`{}` is about one record: it takes `cx: RecordContext<YourUser, YourModel>`",
                        action.name()
                    ),
                ));
            }
            _ => {}
        }
        let extracted = extracted.iter().map(|argument| (*argument.ty).clone()).collect();
        let last = last
            .last()
            .map_or_else(|| function.sig.span(), |argument| argument.ty.span());
        Ok(Self {
            function,
            action,
            user,
            extracted,
            input,
            last,
        })
    }

    /// Names for the extracted arguments, and the code that extracts them from `parts`, in the
    /// handler's state for a record of `model`.
    fn extracts(&self, model: &Type) -> (Vec<syn::Ident>, Vec<proc_macro2::TokenStream>) {
        let state = quote::format_ident!("{}", self.action.state());
        let names: Vec<syn::Ident> = (0..self.extracted.len())
            .map(|index| quote::format_ident!("__navis_argument_{index}"))
            .collect();
        let extracts = self
            .extracted
            .iter()
            .zip(&names)
            .map(|(kind, name)| {
                quote_spanned! {kind.span()=>
                    let #name = ::navis::__private::extract::<#kind, ::navis::state::#state<#model>>(&mut parts).await?;
                }
            })
            .collect();
        (names, extracts)
    }

    /// Where its answer's type is written, for a wrong one to be reported there.
    fn output_span(&self) -> proc_macro2::Span {
        match &self.function.sig.output {
            syn::ReturnType::Type(_, kind) => kind.span(),
            syn::ReturnType::Default => self.function.sig.paren_token.span.join(),
        }
    }
}

impl Allowed {
    fn parse(function: syn::ImplItemFn) -> syn::Result<Self> {
        let shape = "a resource's `allowed` is `async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool`";
        if function.sig.asyncness.is_none() || function.sig.inputs.len() != 2 {
            return Err(syn::Error::new(function.sig.ident.span(), shape));
        }
        let user = match function.sig.inputs.first() {
            Some(syn::FnArg::Typed(argument)) => match argument.ty.as_ref() {
                Type::Reference(reference) => match context_of(&reference.elem) {
                    Some((user, None)) => user,
                    _ => return Err(syn::Error::new(argument.span(), shape)),
                },
                _ => return Err(syn::Error::new(argument.span(), shape)),
            },
            _ => return Err(syn::Error::new(function.sig.ident.span(), shape)),
        };
        Ok(Self { function, user })
    }
}

impl Badge {
    fn parse(function: syn::ImplItemFn) -> syn::Result<Self> {
        let shape = "a resource's badge is `async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>>`, as a page's";
        if function.sig.asyncness.is_none() || function.sig.inputs.len() != 1 {
            return Err(syn::Error::new(function.sig.ident.span(), shape));
        }
        let user = match function.sig.inputs.first() {
            Some(syn::FnArg::Typed(argument)) => match context_of(&argument.ty) {
                Some((user, None)) => user,
                _ => return Err(syn::Error::new(argument.ty.span(), shape)),
            },
            _ => return Err(syn::Error::new(function.sig.ident.span(), shape)),
        };
        Ok(Self { function, user })
    }

    /// The `Access` function that asks it with the visit's context.
    fn menu_badge(&self, resource: &Type) -> proc_macro2::TokenStream {
        let user = &self.user;
        quote! {
            fn menu_badge(
                cx: &::navis::__private::ErasedPage,
            ) -> impl ::std::future::Future<
                Output = ::navis::__private::Result<::std::option::Option<::navis::block::Badge>>,
            > + Send + 'static {
                let cx = cx.clone().typed::<#user>();
                async move { <#resource>::badge(cx?).await }
            }
        }
    }
}

/// What `#[navis::resource(..)]` was given.
#[derive(Default)]
struct Settings {
    /// Not registered by itself: a plugin adds it.
    plugin: bool,
    input: Option<Type>,
    policy: Option<Path>,
    files: Vec<syn::Ident>,
    relations: Vec<Relation>,
}

/// The list of the attribute a relation is named in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NamedIn {
    Relations,
    Sync,
    Rows,
}

/// A relation named in `relations(..)`, `sync(..)` or `rows(..)`, with its settings.
struct Relation {
    name: syn::Ident,
    by: Option<Path>,
    owner: Option<Path>,
    through: Option<Path>,
    join: Option<Type>,
    /// For rows: the row's field of its record's key, and the column of their order.
    key: Option<syn::Ident>,
    position: Option<Path>,
    list: NamedIn,
}

impl NamedIn {
    /// The list `path` names, when it names one.
    fn of(path: &Path) -> Option<Self> {
        let lists = [
            ("relations", Self::Relations),
            ("sync", Self::Sync),
            ("rows", Self::Rows),
        ];
        lists
            .into_iter()
            .find_map(|(name, list)| path.is_ident(name).then_some(list))
    }
}

impl Relation {
    /// The relation `meta` names in `list`, with what its brackets say.
    fn parse(meta: &syn::meta::ParseNestedMeta<'_>, list: NamedIn) -> syn::Result<Self> {
        let (sync, rows) = (list == NamedIn::Sync, list == NamedIn::Rows);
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
            key: None,
            position: None,
            list,
        };
        if meta.input.peek(syn::token::Paren) {
            meta.parse_nested_meta(|setting| {
                if rows {
                    if setting.path.is_ident("key") {
                        relation.key = Some(setting.value()?.parse()?);
                    } else if setting.path.is_ident("position") {
                        relation.position = Some(setting.value()?.parse()?);
                    } else if setting.path.is_ident("by") {
                        relation.by = Some(setting.value()?.parse()?);
                    } else {
                        return Err(setting.error(
                            "a relation in `rows(..)` takes `key = field`, the row's field of its record's key, `position = Child::column`, the column of the rows' order, and `by = Child::relation`",
                        ));
                    }
                } else if setting.path.is_ident("by") && !sync {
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
            if meta.path.is_ident("plugin") {
                settings.plugin = true;
            } else if meta.path.is_ident("input") {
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
            } else if let Some(list) = NamedIn::of(&meta.path) {
                meta.parse_nested_meta(|named| {
                    let relation = Relation::parse(&named, list)?;
                    if settings.relations.iter().any(|kept| kept.name == relation.name) {
                        return Err(named.error("this relation is named already; name it once"));
                    }
                    settings.relations.push(relation);
                    Ok(())
                })?;
            } else if meta.path.is_ident("json") {
                return Err(meta.error(
                    "a list or map fills its JSON column like any other field: leave out `json(..)`, and the `#[fill(skip)]` of the fields it names",
                ));
            } else {
                return Err(meta.error(
                    "the settings here are `input = YourInput`, `files(field, ..)`, `relations(name, ..)`, `sync(name, ..)`, `rows(name, ..)`, `policy = YourPolicy` and, for a plugin's resource, `plugin`",
                ));
            }
            Ok(())
        });
        syn::parse::Parser::parse(parser, arguments)?;
        Ok(settings)
    }

    /// The relations named in `list`.
    fn named_in(&self, list: NamedIn) -> Vec<&syn::Ident> {
        self.relations
            .iter()
            .filter(|relation| relation.list == list)
            .map(|relation| &relation.name)
            .collect()
    }
}

/// The input structs of the form for a new record and of the form for a record: those the
/// resource's `store` and `update` take, or the one `input = ..` names.
fn inputs<'a>(settings: &'a Settings, handlers: &'a Handlers) -> (Option<&'a Type>, Option<&'a Type>) {
    let of = |handler: &'a Option<Handler>| {
        handler
            .as_ref()
            .and_then(|handler| handler.input.as_ref())
            .or(settings.input.as_ref())
    };
    (of(&handlers.store), of(&handlers.update))
}

/// Tells the compiler which forms the resource has and which input struct each is sent as, so a
/// test fills in only a form there is, by its own fields.
fn forms(target: &Target<'_>, store: Option<&Type>, update: Option<&Type>) -> proc_macro2::TokenStream {
    let (generics, resource, bounds) = target.split();
    let form = |of: proc_macro2::TokenStream, input: &Type| {
        quote! {
            impl #generics ::navis::__private::HasForm<::navis::__private::#of> for #resource #bounds {}
            impl #generics ::navis::__private::SentAs<::navis::__private::#of, #input> for #resource #bounds {}
        }
    };
    let store = store.map(|input| form(quote!(NewRecord), input));
    let update = update.map(|input| form(quote!(StoredRecord), input));
    quote! { #store #update }
}

/// Saving a record from a form: through the input structs, those the resource's `store` and
/// `update` take or the one `input = ..` names, or not at all without one. Each file field is
/// taken out of the struct before it fills the model, stored, and its path written into the
/// column of the same name. A resource's own `store` and `update` get the builder filled so,
/// and its `destroy` deletes.
fn writes(
    target: &Target<'_>,
    model: &Type,
    settings: &Settings,
    handlers: &Handlers,
) -> syn::Result<proc_macro2::TokenStream> {
    let (generics, resource, bounds) = target.split();
    let files = &settings.files;
    let synced = settings.named_in(NamedIn::Sync);
    let rows = settings.named_in(NamedIn::Rows);
    let (store_input, update_input) = inputs(settings, handlers);
    let destroy = destroys(resource, model, handlers.destroy.as_ref());
    // `create` and `edit` start a form, so the resource has that form.
    for (handler, input, form) in [
        (&handlers.create, store_input, "a new record"),
        (&handlers.edit, update_input, "a record"),
    ] {
        if let (Some(handler), None) = (handler, input) {
            return Err(syn::Error::new(
                handler.function.sig.ident.span(),
                format!(
                    "`{}` starts the form for {form}, and the resource has no such form: name its `input = ..` or write its `{}`",
                    handler.function.sig.ident,
                    if form == "a record" { "update" } else { "store" },
                ),
            ));
        }
    }
    let starts = starts(resource, model, handlers);
    let not_found_create = quote! {
        async fn create(
            _request: &::navis::__private::Request,
            _uploads: &::navis::__private::Uploads,
            _links: &::navis::__private::Links,
        ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
            ::std::result::Result::Err(::navis::__private::not_found())
        }
    };
    let not_found_update = quote! {
        async fn update(
            _request: &::navis::__private::Request,
            _record: #model,
            _uploads: &::navis::__private::Uploads,
            _links: &::navis::__private::Links,
        ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
            ::std::result::Result::Err(::navis::__private::not_found())
        }
    };
    if store_input.is_none() && update_input.is_none() {
        if let Some(field) = files.first() {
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
        if let Some(relation) = rows.first() {
            return Err(syn::Error::new_spanned(
                relation,
                "a form writes the records of a relation in `rows(..)`: name its `input = ..` too",
            ));
        }
    }

    let validate = |input: &Type| {
        quote! {
            let mut input: #input = match ::navis::__private::validated::<#input>(request).await {
                ::std::result::Result::Ok(input) => input,
                ::std::result::Result::Err(::navis::__private::ValidationError::Invalid(errors)) => {
                    return ::std::result::Result::Ok(::std::result::Result::Err(errors));
                }
                ::std::result::Result::Err(::navis::__private::ValidationError::Failed(error)) => {
                    return ::std::result::Result::Err(error);
                }
            };
        }
    };
    let names: Vec<String> = files.iter().map(ToString::to_string).collect();
    let locals = |prefix: &str, fields: &[syn::Ident]| -> Vec<syn::Ident> {
        fields
            .iter()
            .map(|field| quote::format_ident!("__navis_{}{}", prefix, field))
            .collect()
    };
    let taken = locals("", files);
    // The keys a relation in `sync(..)` links to, from the input's field of the relation's name;
    // a missing field is reported at the relation.
    let put_links = synced.iter().map(|relation| {
        let name = relation.to_string();
        quote_spanned! {relation.span()=>
            links.put(#name, ::navis::__private::SyncKeys::keys(&input.#relation));
        }
    });
    // The rows of a has-many in `rows(..)`, taken out of the input only once a `store` or an
    // `update` of the resource's own has seen it whole.
    let put_rows = rows.iter().map(|relation| {
        let name = relation.to_string();
        quote_spanned! {relation.span()=>
            links.put_rows(#name, &mut input.#relation);
        }
    });
    let put_rows = quote! { #( #put_rows )* };
    let take = quote! {
        #( let #taken = ::navis::__private::Taken::of(&mut input.#files); )*
        #( #put_links )*
    };
    let olds = locals("old_", files);
    let gones = locals("gone_", files);
    let store_new = quote! {
        #(
            if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &[]).await? {
                write = write.#files(value);
            }
        )*
    };
    let set_new = quote! {
        #(
            if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &[]).await? {
                write = write.set(<#model>::#files, value);
            }
        )*
    };
    let create = match (store_input, &handlers.store) {
        (None, _) => not_found_create,
        (Some(input), None) => {
            let validate = validate(input);
            quote! {
                #[allow(unused_mut, unused_variables)]
                async fn create(
                    request: &::navis::__private::Request,
                    uploads: &::navis::__private::Uploads,
                    links: &::navis::__private::Links,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    #validate
                    #take
                    #put_rows
                    // Files stored for a record that then isn't saved are deleted again.
                    let saved = async {
                        let mut write = <#model>::create().fill(input);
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
            }
        }
        (Some(input), Some(handler)) => {
            let validate = validate(input);
            let user = &handler.user;
            let (arguments, extracts) = handler.extracts(model);
            let fill = quote_spanned! {input.span()=> .fill(&input) };
            let answer = quote_spanned! {handler.output_span()=> ::navis::__private::Result<#model> };
            let builder = quote_spanned! {handler.last=> ::navis::__private::CreateArgument::from_create(write) };
            quote! {
                #[allow(unused_mut, unused_variables)]
                async fn create(
                    request: &::navis::__private::Request,
                    uploads: &::navis::__private::Uploads,
                    links: &::navis::__private::Links,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    #validate
                    #take
                    let mut parts = ::navis::__private::handler_parts::<#user>(request).await?;
                    #(#extracts)*
                    // Files stored for a record that then isn't saved are deleted again.
                    let saved = async {
                        let mut write = ::navis::__private::CreateBuilder::<#model>::new() #fill;
                        #set_new
                        ::std::convert::identity::<#answer>(<#resource>::store(#(#arguments,)* &input, #builder).await)
                    }
                    .await;
                    #put_rows
                    match saved {
                        ::std::result::Result::Ok(record) => ::std::result::Result::Ok(::std::result::Result::Ok(record)),
                        ::std::result::Result::Err(error) => {
                            uploads.undo().await;
                            ::std::result::Result::Err(error)
                        }
                    }
                }
            }
        }
    };
    // The files the record points at now, and those it stops pointing at, deleted once the
    // whole save is done.
    let old_files = quote! {
        #(
            let #olds = ::navis::__private::StoredPaths::stored_paths(&record.#files);
            let #gones = #taken.gone(uploads, #names, &#olds);
        )*
    };
    let after_update = quote! {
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
    };
    // The columns of the fields the user isn't allowed keep the record's values, whatever the input
    // struct made of them; in a save of a table's cell, all but the cell's do.
    let own = quote! {
        let own = uploads.written::<#model>().map(|written| (::std::clone::Clone::clone(&record), written));
    };
    let keep_own = quote! {
        if let ::std::option::Option::Some((own, written)) = &own {
            write = write.fill(own.replicate().except(::std::clone::Clone::clone(written)));
        }
    };
    let update = match (update_input, &handlers.update) {
        (None, _) => not_found_update,
        (Some(input), None) => {
            let validate = validate(input);
            quote! {
                #[allow(unused_mut, unused_variables)]
                async fn update(
                    request: &::navis::__private::Request,
                    mut record: #model,
                    uploads: &::navis::__private::Uploads,
                    links: &::navis::__private::Links,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    #validate
                    #take
                    #put_rows
                    #old_files
                    #own
                    let saved = async {
                        let mut write = record.update().fill(input);
                        #(
                            if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &#olds).await? {
                                write = write.#files(value);
                            }
                        )*
                        #keep_own
                        write.await
                    }
                    .await;
                    #after_update
                }
            }
        }
        (Some(input), Some(handler)) => {
            let validate = validate(input);
            let user = &handler.user;
            let (arguments, extracts) = handler.extracts(model);
            let fill = quote_spanned! {input.span()=> .fill(&input) };
            let answer = quote_spanned! {handler.output_span()=> ::navis::__private::Result<()> };
            let builder = quote_spanned! {handler.last=> ::navis::__private::UpdateArgument::from_update(write) };
            quote! {
                #[allow(unused_mut, unused_variables)]
                async fn update(
                    request: &::navis::__private::Request,
                    mut record: #model,
                    uploads: &::navis::__private::Uploads,
                    links: &::navis::__private::Links,
                ) -> ::navis::__private::Result<::navis::__private::Checked<#model>> {
                    #validate
                    #take
                    #old_files
                    #own
                    let mut parts = ::navis::__private::handler_parts::<#user>(request).await?;
                    ::navis::__private::with_record(
                        &mut parts,
                        ::std::boxed::Box::new(::std::clone::Clone::clone(&record)),
                    );
                    #(#extracts)*
                    let saved = async {
                        let mut write = ::navis::__private::UpdateBuilder::<#model>::new(&mut record) #fill;
                        #(
                            if let ::std::option::Option::Some(value) = #taken.write(uploads, #names, &#olds).await? {
                                write = write.set(<#model>::#files, value);
                            }
                        )*
                        #keep_own
                        ::std::convert::identity::<#answer>(<#resource>::update(#(#arguments,)* &input, #builder).await)
                    }
                    .await;
                    #put_rows
                    #after_update
                }
            }
        }
    };
    let fields_of = |input: Option<&Type>| match input {
        Some(input) => quote!(::std::option::Option::Some(::navis::__private::fields::<#input>())),
        None => quote!(::std::option::Option::None),
    };
    let store_fields = fields_of(store_input);
    let update_fields = fields_of(update_input);
    let name_of = |input: Option<&Type>| match input {
        Some(input) => quote!(::std::option::Option::Some(::std::any::type_name::<#input>())),
        None => quote!(::std::option::Option::None),
    };
    let store_name = name_of(store_input);
    let update_name = name_of(update_input);
    let check_of = |input: Option<&Type>| match input {
        Some(input) => quote!(::std::option::Option::Some(::navis::__private::FieldsCheck::of::<#input>())),
        None => quote!(::std::option::Option::None),
    };
    let store_check = check_of(store_input);
    let update_check = check_of(update_input);
    let forms = forms(target, store_input, update_input);
    Ok(quote! {
        #forms

        impl #generics ::navis::__private::Writes for #resource #bounds {
            fn fields() -> ::std::option::Option<::std::vec::Vec<::navis::__private::Field>> {
                #store_fields
            }

            fn update_fields() -> ::std::option::Option<::std::vec::Vec<::navis::__private::Field>> {
                #update_fields
            }

            fn files() -> &'static [&'static str] {
                &[#(#names),*]
            }

            fn inputs() -> (::std::option::Option<&'static str>, ::std::option::Option<&'static str>) {
                (#store_name, #update_name)
            }

            fn check() -> ::std::option::Option<::navis::__private::FieldsCheck> {
                #store_check
            }

            fn update_check() -> ::std::option::Option<::navis::__private::FieldsCheck> {
                #update_check
            }

            #create

            #update

            #destroy

            #starts
        }
    })
}

/// What a form starts with: what the resource's `create` and `edit` answer, with their
/// arguments extracted from the form's request, or nothing of their own without them.
fn starts(resource: &Type, model: &Type, handlers: &Handlers) -> proc_macro2::TokenStream {
    let create = match &handlers.create {
        None => quote! {
            async fn create_values(
                _request: &::navis::__private::Request,
            ) -> ::navis::__private::Result<::std::option::Option<::navis::__private::StartValues>> {
                ::std::result::Result::Ok(::std::option::Option::None)
            }
        },
        Some(handler) => {
            let user = &handler.user;
            let (arguments, extracts) = handler.extracts(model);
            let answer = quote_spanned! {handler.output_span()=>
                ::navis::__private::start_values(<#resource>::create(#(#arguments,)*).await, "create")
            };
            quote! {
                #[allow(unused_mut)]
                async fn create_values(
                    request: &::navis::__private::Request,
                ) -> ::navis::__private::Result<::std::option::Option<::navis::__private::StartValues>> {
                    let mut parts = ::navis::__private::handler_parts::<#user>(request).await?;
                    #(#extracts)*
                    #answer
                }
            }
        }
    };
    let edit = match &handlers.edit {
        None => quote! {
            async fn edit_values(
                _request: &::navis::__private::Request,
                _record: &#model,
            ) -> ::navis::__private::Result<::std::option::Option<::navis::__private::StartValues>> {
                ::std::result::Result::Ok(::std::option::Option::None)
            }
        },
        Some(handler) => {
            let user = &handler.user;
            let (arguments, extracts) = handler.extracts(model);
            let answer = quote_spanned! {handler.output_span()=>
                ::navis::__private::start_values(<#resource>::edit(#(#arguments,)*).await, "edit")
            };
            quote! {
                async fn edit_values(
                    request: &::navis::__private::Request,
                    record: &#model,
                ) -> ::navis::__private::Result<::std::option::Option<::navis::__private::StartValues>> {
                    let mut parts = ::navis::__private::handler_parts::<#user>(request).await?;
                    ::navis::__private::with_record(
                        &mut parts,
                        ::std::boxed::Box::new(::std::clone::Clone::clone(record)),
                    );
                    #(#extracts)*
                    #answer
                }
            }
        }
    };
    quote! {
        #create

        #edit
    }
}

/// Deleting a record: through the resource's `destroy`, with its arguments extracted from the
/// delete action's request, or the model's own delete.
fn destroys(resource: &Type, model: &Type, handler: Option<&Handler>) -> proc_macro2::TokenStream {
    let Some(handler) = handler else {
        return quote! {
            #[allow(unused_variables)]
            async fn destroy(
                parts: ::std::option::Option<::navis::__private::Parts>,
                record: #model,
            ) -> ::navis::__private::Result<()> {
                record.delete().await
            }
        };
    };
    let (arguments, extracts) = handler.extracts(model);
    let answer = quote_spanned! {handler.output_span()=> ::navis::__private::Result<()> };
    let record = quote_spanned! {handler.last=> record };
    quote! {
        async fn destroy(
            parts: ::std::option::Option<::navis::__private::Parts>,
            record: #model,
        ) -> ::navis::__private::Result<()> {
            let ::std::option::Option::Some(mut parts) = parts else {
                return ::std::result::Result::Err(::navis::__private::destroy_outside_the_panel());
            };
            ::navis::__private::with_record(&mut parts, ::std::boxed::Box::new(::std::clone::Clone::clone(&record)));
            #(#extracts)*
            ::std::convert::identity::<#answer>(<#resource>::destroy(#(#arguments,)* #record).await)
        }
    }
}

/// What `rows(..)` says of `relation`, as calls on its declaration. Each closure stands where the
/// name it is about does, so a relation that isn't a has-many, an input struct without its rows,
/// or a row without its key is reported there. `inputs` are `store`'s and `update`'s.
fn rows_of(model: &Type, relation: &Relation, inputs: (Option<&Type>, Option<&Type>)) -> proc_macro2::TokenStream {
    let name = &relation.name;
    let span = name.span();
    let (first, second) = match inputs {
        (Some(store), Some(update)) => (store, Some(update)),
        (store, update) => match store.or(update) {
            Some(input) => (input, None),
            // `writes` says that a form's input is missing.
            None => return quote!(),
        },
    };
    let key = relation.key.clone().unwrap_or_else(|| syn::Ident::new("id", span));
    let key_name = key.to_string();
    let key = quote_spanned! {key.span()=> |row| &row.#key };
    let updated = second.map(|input| quote_spanned! {span=> .updated(|input: &mut #input| &mut input.#name) });
    let position = relation
        .position
        .as_ref()
        .map(|position| quote_spanned! {position.span()=> .position(#position) });
    quote_spanned! {span=>
        .rows(
            <#model>::#name,
            |record: &#model| &record.#name,
            |input: &mut #first| &mut input.#name,
            #key_name,
            #key,
            |record| record.replicate(),
        )
        #updated
        #position
    }
}

/// The relations the attribute names, each through the model's own method, so a name that isn't
/// one of its relations doesn't compile. Which kind each is, the probe's traits find from what
/// the method returns, the first of them that fits.
fn relations(target: &Target<'_>, model: &Type, settings: &Settings, handlers: &Handlers) -> proc_macro2::TokenStream {
    let (generics, resource, bounds) = target.split();
    let inputs = inputs(settings, handlers);
    let specs = settings.relations.iter().map(|relation| {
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
        let sync = (relation.list == NamedIn::Sync).then(|| quote_spanned! {name.span()=> .sync() });
        let rows = (relation.list == NamedIn::Rows).then(|| rows_of(model, relation, inputs));
        quote! {
            (&&&::navis::__private::Probe::<#model, _>::new(<#model>::#name))
                .declare(#text) #by #owner #through #join #sync #rows .spec()
        }
    });
    quote! {
        impl #generics ::navis::__private::Relating for #resource #bounds {
            fn declared() -> ::std::vec::Vec<::navis::__private::RelationSpec> {
                #[allow(unused_imports)]
                use ::navis::__private::{ToMany as _, ToModel as _, ToMorph as _};
                ::std::vec![#(#specs),*]
            }
        }
    }
}

/// Who may do what: the policy's answer, the resource's `allowed`, or "yes" when the resource
/// has neither.
fn access(
    target: &Target<'_>,
    model: &Type,
    (policy, allowed, badge): (Option<&Path>, Option<&Allowed>, Option<&Badge>),
    (users, needs): (&proc_macro2::TokenStream, &proc_macro2::TokenStream),
) -> proc_macro2::TokenStream {
    let (generics, resource, bounds) = target.split();
    let badge = badge.map(|badge| badge.menu_badge(resource));
    let (has_policy, answer) = match (policy, allowed) {
        (_, Some(allowed)) => {
            let user = &allowed.user;
            (
                true,
                quote! {
                    let ::std::option::Option::Some(cx) = ::navis::__private::page_context::<#user>(request).await? else {
                        return ::navis::__private::Allowance::answer(false);
                    };
                    ::navis::__private::Allowance::answer(<#resource>::allowed(&cx, operation).await)
                },
            )
        }
        (Some(policy), None) => (
            true,
            quote! {
                match operation {
                    ::navis::__private::Operation::ViewAny => ::navis::__private::decided(request, #policy::view_any, ()).await,
                    ::navis::__private::Operation::View(record) => ::navis::__private::decided(request, #policy::view, record).await,
                    ::navis::__private::Operation::Create => ::navis::__private::decided(request, #policy::create, ()).await,
                    ::navis::__private::Operation::Update(record) => ::navis::__private::decided(request, #policy::update, record).await,
                    ::navis::__private::Operation::Delete(record) => ::navis::__private::decided(request, #policy::delete, record).await,
                }
            },
        ),
        (None, None) => (false, quote! { ::navis::__private::Allowance::answer(true) }),
    };
    quote! {
        impl #generics ::navis::__private::Access for #resource #bounds {
            const HAS_POLICY: bool = #has_policy;

            #[allow(unused_variables)]
            async fn allows(
                request: &::navis::__private::Request,
                operation: ::navis::__private::Operation<'_, #model>,
            ) -> ::navis::__private::Result<::navis::__private::Answer> {
                #answer
            }

            #users

            #needs

            #badge
        }
    }
}

/// The addresses right under the panel's path that are its own pages, which no resource and no
/// page of the panel may have. A test in `navis` holds them to the panel's routes.
const RESERVED: [&str; 15] = [
    "login",
    "logout",
    "forgot-password",
    "reset-password",
    "two-factor-challenge",
    "verify-email",
    "profile",
    "language",
    "theme",
    "density",
    "markdown",
    "components",
    "columns",
    "pick",
    "related",
];

/// The addresses under a resource, and under one of its records, that the panel takes itself,
/// which no page of the resource may have.
const TAKEN: [&str; 6] = ["create", "export", "edit", "actions", "bulk", "fields"];

/// Checks an address as it compiles, against its format and the panel's own addresses `own`;
/// the error, at `span`, ends with `fix`. Two resources or pages with one address stay a check
/// at start: the attribute sees one item at a time.
fn check_slug(slug: &str, own: &[&str], span: proc_macro2::Span, fix: &str) -> syn::Result<()> {
    let letter_or_digit = |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit();
    let problem = if slug.is_empty() {
        "an address isn't empty".to_owned()
    } else if !slug.chars().all(|ch| letter_or_digit(ch) || ch == '-' || ch == '_')
        || !slug.starts_with(letter_or_digit)
        || !slug.ends_with(letter_or_digit)
    {
        format!(
            "`{slug}` can't be an address: lower-case letters, digits, `-` and `_` only, beginning and ending with a letter or a digit"
        )
    } else if own.contains(&slug) {
        format!("`{slug}` is the panel's own address")
    } else {
        return Ok(());
    };
    Err(syn::Error::new(span, format!("{problem}; {fix}")))
}

/// Checks the resource's `SLUG`, or, without one, makes it from the resource's name, checks it
/// and writes it into the `impl`: `OrderItems` is `order-items`.
fn resource_slug(item: &mut ItemImpl) -> syn::Result<()> {
    let given = item.items.iter_mut().find_map(|item| match item {
        ImplItem::Const(constant) if constant.ident == "SLUG" => Some(constant),
        _ => None,
    });
    if let Some(constant) = &given
        && let Some(slug) = written_slug(&constant.expr)?
    {
        return check_slug(
            &slug.value(),
            &RESERVED,
            slug.span(),
            "give the resource another `SLUG`",
        );
    }
    let name = match &*item.self_ty {
        Type::Path(path) => path.path.segments.last().map(|segment| &segment.ident),
        _ => None,
    };
    let Some(name) = name else {
        return Err(syn::Error::new_spanned(
            &item.self_ty,
            "a resource's address is made from its name: give this one a `const SLUG`",
        ));
    };
    let mut slug = String::new();
    for ch in name.to_string().chars() {
        if ch == '_' || (ch.is_uppercase() && !slug.is_empty()) {
            slug.push('-');
        }
        if ch != '_' {
            slug.extend(ch.to_lowercase());
        }
    }
    check_slug(
        &slug,
        &RESERVED,
        name.span(),
        "it is made from the resource's name, so give the resource a `const SLUG`",
    )?;
    let value: syn::Expr = syn::parse_quote!(::std::option::Option::Some(#slug));
    match given {
        Some(constant) => constant.expr = value,
        None => item
            .items
            .push(syn::parse_quote!(const SLUG: ::std::option::Option<&'static str> = #value;)),
    }
    Ok(())
}

/// The text of a `SLUG` written `Some("orders")`, or none for `None`.
fn written_slug(expr: &syn::Expr) -> syn::Result<Option<syn::LitStr>> {
    let last = |path: &syn::ExprPath| path.path.segments.last().map(|segment| segment.ident.to_string());
    match expr {
        syn::Expr::Path(path) if last(path).as_deref() == Some("None") => return Ok(None),
        syn::Expr::Call(call) if call.args.len() == 1 => {
            if let (syn::Expr::Path(path), Some(syn::Expr::Lit(literal))) = (&*call.func, call.args.first())
                && last(path).as_deref() == Some("Some")
                && let syn::Lit::Str(slug) = &literal.lit
            {
                return Ok(Some(slug.clone()));
            }
        }
        _ => {}
    }
    Err(syn::Error::new_spanned(
        expr,
        "write the `SLUG` out, `Some(\"orders\")`, so the address is checked as the code compiles",
    ))
}

/// An application's own page of the panel: `#[navis::page(icon = Icon::ChartBar, group =
/// SALES, allowed = can_see_reports)]` on `async fn reports(cx: PageContext<User>) ->
/// navis::Result<Page>`, `SALES` a `navis::MenuGroup` constant. `slug` and `label` default to the
/// function's name; `sort` is the page's place in its group, and `under = Orders` puts it under a
/// resource's entry of the menu, or another page's, by its name. The address is checked as it compiles:
/// lower-case letters, digits, `-` and `_`, beginning and ending with a letter or a digit, and none
/// of the panel's own pages, or under a resource none of its own addresses (`create`, `edit` and
/// the like).
///
/// `#[navis::page(dashboard)]` is the page at the panel's own address, in place of the greeting and
/// the shortcuts the panel shows there. It takes a `label` and an `icon` for its entry in the menu,
/// and nothing else: it is the first entry, and everyone who enters the panel lands on it.
///
/// `#[navis::page(plugin)]` marks a page that a plugin brings: it is in the panel only when the
/// plugin adds it, `.page::<overview>()`, and may be generic over the application's type of user.
///
/// A page that takes an `AnyRecord` beside its `PageContext` is a tab for records of any resource:
/// a plugin adds it, `.record_page::<history>(Records::every())`. It takes a `slug`, a `label` and
/// an `allowed`, `fn(cx: &PageContext<User>, record: &AnyRecord) -> bool`.
#[proc_macro_attribute]
pub fn page(arguments: TokenStream, item: TokenStream) -> TokenStream {
    expand_page(arguments, item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The page's function and what the panel needs beside it.
fn expand_page(arguments: TokenStream, item: TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let function: syn::ItemFn = syn::parse(item)?;
    let mut slug: Option<syn::LitStr> = None;
    let mut label: Option<syn::LitStr> = None;
    let mut icon: Option<syn::Expr> = None;
    let mut group: Option<syn::Expr> = None;
    let mut sort: Option<syn::LitInt> = None;
    let mut under: Option<Path> = None;
    let mut allowed: Option<Path> = None;
    let mut badge: Option<Path> = None;
    let mut resource: Option<Path> = None;
    let mut dashboard = false;
    let mut plugin = false;
    // The settings the dashboard doesn't take, where they are written.
    let mut not_for_dashboard: Vec<(String, proc_macro2::Span)> = Vec::new();
    let parser = syn::meta::parser(|meta| {
        if let Some(name) = meta.path.get_ident()
            && !["dashboard", "label", "icon", "plugin"].contains(&name.to_string().as_str())
        {
            not_for_dashboard.push((name.to_string(), name.span()));
        }
        if meta.path.is_ident("dashboard") {
            dashboard = true;
        } else if meta.path.is_ident("plugin") {
            plugin = true;
        } else if meta.path.is_ident("slug") {
            slug = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("label") {
            label = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("icon") {
            icon = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("group") {
            group = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("sort") {
            sort = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("under") {
            under = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("allowed") {
            allowed = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("badge") {
            badge = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("resource") {
            resource = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(
                "a page takes slug, label, icon, group, sort, under, allowed, badge, resource and plugin, or dashboard",
            ));
        }
        Ok(())
    });
    syn::parse::Parser::parse(parser, arguments)?;

    let name = &function.sig.ident;
    if function.sig.asyncness.is_none() {
        return Err(syn::Error::new(function.sig.span(), "a page is an `async fn`"));
    }
    let (user, record, context) = page_user(&function)?;
    if dashboard {
        check_dashboard(&not_for_dashboard, record.is_some().then_some(context))?;
    }
    if record.is_some() && resource.is_none() {
        return Err(syn::Error::new(
            context,
            "a page of one record belongs to a resource: add `resource = YourResource`",
        ));
    }
    // A page for records of any resource, which a plugin adds to those it names.
    let tab = any_record(&function);
    if let Some(kind) = &tab {
        let why = if dashboard {
            Some("the dashboard is about no record, so it takes no `AnyRecord`")
        } else if record.is_some() {
            Some(
                "the record is in the `RecordContext` already: take one of the two, `AnyRecord` beside a `PageContext`",
            )
        } else if resource.is_some() {
            Some(
                "`AnyRecord` is for records of any resource, so the page names none: leave out `resource`, or take `cx: RecordContext<YourUser, YourModel>`",
            )
        } else {
            None
        };
        if let Some(why) = why {
            return Err(syn::Error::new(kind.span(), why));
        }
    }
    // A page whose address ends in a key, `/traces/{key}`, which it takes as the framework's
    // `Params`: a page of one row of the application's own, reached by links, not by the menu.
    let key = page_key(&function);
    if let Some((_, span)) = &key {
        let why = if dashboard {
            Some("the dashboard is at the panel's own address, so it takes no `Params`")
        } else if resource.is_some() || tab.is_some() {
            Some(
                "a page with a key in its address is the panel's, not a resource's: leave out `resource`, or take `cx: RecordContext<YourUser, YourModel>` for a record",
            )
        } else if badge.is_some() || group.is_some() || sort.is_some() || under.is_some() {
            Some(
                "a page with a key in its address isn't in the menu, so it takes no `badge`, `group`, `sort` or `under`; link to it with `navis::url::page_for`",
            )
        } else {
            None
        };
        if let Some(why) = why {
            return Err(syn::Error::new(*span, why));
        }
    }
    let in_resource = resource.is_some() || tab.is_some();
    if in_resource && (badge.is_some() || group.is_some() || sort.is_some() || under.is_some()) {
        return Err(syn::Error::new(
            function.sig.ident.span(),
            "a resource's page isn't in the menu, so it takes no `badge`, `group`, `sort` or `under`",
        ));
    }
    let words = name.to_string();
    let (slug, span, fix) = match slug {
        Some(slug) => (slug.value(), slug.span(), "give the page another `slug`"),
        None => (
            words.replace('_', "-"),
            name.span(),
            "it is made from the page's name, so give the page a `slug`",
        ),
    };
    let own: &[&str] = if in_resource { &TAKEN } else { &RESERVED };
    // The dashboard has no address of its own below the panel's.
    let slug = if dashboard {
        String::new()
    } else {
        check_slug(&slug, own, span, fix)?;
        slug
    };
    let label = label.map_or_else(
        || {
            if dashboard {
                return "Dashboard".to_owned();
            }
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
    // A group is a `MenuGroup` constant, so a misspelt one doesn't compile. Through a typed
    // constant, so a value of another type says only what it expected.
    let group = group.map_or_else(
        || quote!(None),
        |group| {
            quote_spanned!(group.span()=> Some({
                const GROUP: ::navis::MenuGroup = #group;
                GROUP
            }))
        },
    );
    let sort = sort.map_or_else(|| quote!(0), |sort| quote!(#sort));
    let nested = under.is_some();
    // Through a constant, so a parent that can't hold an entry is an error of the compiler.
    let under = under.map_or_else(
        || quote!(None),
        |under| quote_spanned!(under.span()=> Some(::navis::MenuParent::of::<#under>())),
    );
    let allowed = allowed.map_or_else(
        || quote!(None),
        |allowed| {
            let check = match &record {
                Some(record) => quote! {
                    record.is_some_and(|record| {
                        ::navis::__private::record_allowed::<#user, #record>(#allowed, cx, record)
                    })
                },
                None if tab.is_some() => quote! {
                    record.is_some_and(|record| {
                        ::navis::__private::any_record_allowed::<#user>(#allowed, cx, record)
                    })
                },
                None => quote!(::navis::__private::page_allowed::<#user>(#allowed, cx)),
            };
            quote!(Some(|cx, record| {
                let _ = &record;
                #check
            }))
        },
    );
    let badge = badge.map_or_else(
        || quote!(None),
        |badge| quote!(Some(|cx| ::std::boxed::Box::pin(async move { #badge(cx.typed::<#user>()?).await }))),
    );
    // Each argument extracted as the framework extracts a route handler's, in the order written,
    // in the state of a page or of a record's page of its resource's model, so a context of
    // another model doesn't compile.
    let state = match (&record, &resource) {
        (Some(_), Some(resource)) => {
            quote!(::navis::state::InRecordPage<<#resource as ::navis::Resource>::Model>)
        }
        _ if tab.is_some() => quote!(::navis::state::InRecordPage<::navis::AnyRecord>),
        _ => quote!(::navis::state::InPage),
    };
    let arguments: Vec<_> = (0..function.sig.inputs.len())
        .map(|index| quote::format_ident!("__navis_argument_{index}"))
        .collect();
    let extracts = function.sig.inputs.iter().zip(&arguments).map(|(input, argument)| {
        let kind = match input {
            syn::FnArg::Typed(typed) => &typed.ty,
            syn::FnArg::Receiver(receiver) => &receiver.ty,
        };
        quote_spanned! {kind.span()=>
            let #argument = ::navis::__private::extract::<#kind, #state>(&mut parts).await?;
        }
    });
    let resource_id = resource.as_ref().map_or_else(
        || quote!(None),
        |resource| quote!(Some(::std::any::TypeId::of::<#resource>)),
    );
    let any: Type = syn::parse_quote!(::navis::AnyRecord);
    let record_id = record.as_ref().or(tab.as_ref().map(|_| &any)).map_or_else(
        || quote!(None),
        |record| quote!(Some(::std::any::TypeId::of::<#record>)),
    );
    let page_name = name.to_string();
    let keyed = key.is_some();
    // The function's `allow`s reach the code written for it: `#[allow(deprecated)]` quiets
    // a deprecated item of the application's own that the attribute or an argument names.
    let allows = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("allow"));
    // A type of the page's name, beside the function, for `navis::url`: a struct with braces
    // lives among the types, the function among the values, so the two don't clash.
    let vis = &function.vis;
    // A page of the panel is `settings` whatever its user's type is; one of a resource is
    // `detail<U>`, as its address names the resource, which names the user.
    let (route_generics, type_generics, route_bounds) = function.sig.generics.split_for_impl();
    let generic_type = resource.is_some() && !function.sig.generics.params.is_empty();
    let (page_type, named) = if generic_type {
        let all = &function.sig.generics;
        let types = all.type_params().map(|kind| &kind.ident);
        (
            quote!(#name #type_generics),
            quote!(#vis struct #name #all #route_bounds { _of: ::std::marker::PhantomData<fn() -> (#(#types,)*)> }),
        )
    } else {
        (quote!(#name), quote!(#vis struct #name {}))
    };
    let (route_generics, route_bounds) = if generic_type {
        (Some(route_generics), route_bounds)
    } else {
        (None, None)
    };
    let route = match (&record, &resource) {
        (Some(_), Some(resource)) => quote! {
            impl #route_generics ::navis::url::RecordPageRoute for #page_type #route_bounds {
                const SLUG: &'static str = #slug;
                type Resource = #resource;
            }
        },
        (None, Some(resource)) => quote! {
            impl #route_generics ::navis::url::PageRoute for #page_type #route_bounds {
                const SLUG: &'static str = #slug;
                const RESOURCE: ::std::option::Option<&'static str> = <#resource as ::navis::Resource>::SLUG;
            }
        },
        // Its address names the resource of the record, which its type doesn't know.
        _ if tab.is_some() => quote!(),
        _ if dashboard => quote! {
            impl #route_generics ::navis::url::PageRoute for #page_type #route_bounds {
                const SLUG: &'static str = #slug;
                const RESOURCE: ::std::option::Option<&'static str> = ::std::option::Option::None;
            }
        },
        _ if key.is_some() => {
            let kind = key.as_ref().map(|(kind, _)| kind);
            quote! {
                impl #route_generics ::navis::url::KeyPageRoute for #page_type #route_bounds {
                    const SLUG: &'static str = #slug;
                    type Key = #kind;
                }
            }
        }
        _ => quote! {
            impl #route_generics ::navis::url::PageRoute for #page_type #route_bounds {
                const SLUG: &'static str = #slug;
                const RESOURCE: ::std::option::Option<&'static str> = ::std::option::Option::None;
            }

            impl ::navis::__private::MenuEntry for #name {
                const IN_MENU: bool = true;
                const NESTED: bool = #nested;
                const SELF: ::navis::MenuParent = ::navis::__private::page_entry(#slug);
            }
        },
    };
    let (generics, _, bounds) = function.sig.generics.split_for_impl();
    // A generic page has no one type of user to register for, and one for records of any resource
    // names no resources: only a plugin adds them.
    let registered = (!plugin && tab.is_none() && function.sig.generics.params.is_empty()).then(|| {
        quote! {
            ::navis::__private::inventory::submit! {
                ::navis::__private::OwnPage(<#name as ::navis::PanelPage<#user>>::REGISTRATION)
            }
        }
    });
    let added = if tab.is_some() {
        quote!(RecordPage)
    } else {
        quote!(PanelPage)
    };
    Ok(quote! {
        #function

        #[doc(hidden)]
        #[allow(non_camel_case_types, dead_code)]
        #named

        #route

        #(#allows)*
        const _: () = {
            impl #generics ::navis::#added<#user> for #page_type #bounds {
                const REGISTRATION: &'static ::navis::__private::PageRegistration =
                    &::navis::__private::PageRegistration {
                        name: #page_name,
                        slug: #slug,
                        dashboard: #dashboard,
                        label: #label,
                        icon: #icon,
                        group: #group,
                        sort: #sort,
                        under: #under,
                        user: ::std::any::TypeId::of::<#user>,
                        allowed: #allowed,
                        render: |mut parts| {
                            ::std::boxed::Box::pin(async move {
                                #(#extracts)*
                                #name(#(#arguments),*).await
                            })
                        },
                        badge: #badge,
                        resource: #resource_id,
                        record: #record_id,
                        keyed: #keyed,
                    };
            }
            #registered
        };
    })
}

/// Checks what `#[navis::page(dashboard)]` is written with: `others` are the settings besides its
/// `label` and `icon`, and `record` is where it takes a `RecordContext`.
fn check_dashboard(others: &[(String, proc_macro2::Span)], record: Option<proc_macro2::Span>) -> syn::Result<()> {
    if let Some((name, span)) = others.first() {
        let why = match name.as_str() {
            "allowed" => {
                "everyone who signs in lands on the dashboard, so an `allowed` would lock them out; leave out what a user may not see in the page itself, `.when(cx.user().is_admin, ..)`"
            }
            "slug" => "the dashboard is at the panel's own address, so it takes no `slug`",
            "resource" => "the dashboard belongs to no resource, so it takes no `resource`",
            _ => {
                return Err(syn::Error::new(
                    *span,
                    format!(
                        "the dashboard is the menu's first entry, so it takes no `{name}`, only a `label` and an `icon`"
                    ),
                ));
            }
        };
        return Err(syn::Error::new(*span, why));
    }
    match record {
        Some(span) => Err(syn::Error::new(
            span,
            "the dashboard is about no record: take a context, `cx: PageContext<YourUser>`",
        )),
        None => Ok(()),
    }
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

/// What the page's `Params<T>` argument holds, `T`, and where it is written.
fn page_key(function: &syn::ItemFn) -> Option<(Type, proc_macro2::Span)> {
    function.sig.inputs.iter().find_map(|input| {
        let syn::FnArg::Typed(argument) = input else {
            return None;
        };
        let Type::Path(path) = &*argument.ty else {
            return None;
        };
        let last = path.path.segments.last()?;
        if last.ident != "Params" {
            return None;
        }
        let syn::PathArguments::AngleBracketed(generics) = &last.arguments else {
            return None;
        };
        match generics.args.first()? {
            syn::GenericArgument::Type(kind) => Some((kind.clone(), argument.span())),
            _ => None,
        }
    })
}

/// The type of the argument that is a page's `AnyRecord`.
fn any_record(function: &syn::ItemFn) -> Option<Type> {
    function.sig.inputs.iter().find_map(|input| match input {
        syn::FnArg::Typed(argument) => match &*argument.ty {
            Type::Path(path) if path.path.segments.last()?.ident == "AnyRecord" => Some((*argument.ty).clone()),
            _ => None,
        },
        syn::FnArg::Receiver(_) => None,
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

/// Gives an input struct's fields typed names for a form's `field`: `Message::body` is the
/// field `body` of `Message`, holding a `String`, so a mistyped or removed field doesn't compile,
/// and an option about a kind of value follows only a field of that kind. Each name is the one
/// serde reads the field by, after `#[serde(rename = "..")]` and the struct's
/// `#[serde(rename_all = "..")]`; a field serde skips has none.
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
    expand_fields(item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A constant for each field the struct is read by.
fn expand_fields(item: TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let input: syn::DeriveInput = syn::parse(item)?;
    let name = &input.ident;
    let syn::Data::Struct(syn::DataStruct {
        fields: syn::Fields::Named(fields),
        ..
    }) = &input.data
    else {
        return Err(syn::Error::new(
            name.span(),
            "`navis::Fields` names the fields of a struct with named fields",
        ));
    };
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let all = serde_names(&input.attrs)?.rename_all;
    let mut consts = Vec::new();
    for field in &fields.named {
        let Some(ident) = field.ident.as_ref() else { continue };
        let names = serde_names(&field.attrs)?;
        if names.skip {
            continue;
        }
        let text = ident.to_string();
        let text = text.strip_prefix("r#").unwrap_or(&text);
        let text = match (names.rename, &all) {
            (Some(renamed), _) => renamed,
            (None, Some(case)) => renamed_all(text, case)?,
            (None, None) => text.to_owned(),
        };
        let kind = &field.ty;
        consts.push(quote! {
            #[allow(non_upper_case_globals, missing_docs)]
            pub const #ident: ::navis::InputField<Self, #kind> = ::navis::InputField::new(#text);
        });
    }
    Ok(quote! {
        impl #impl_generics #name #type_generics #where_clause {
            #(#consts)*
        }
    })
}

/// What serde's attributes say of a struct's or a field's name: `rename` (or its `deserialize`
/// part), `rename_all`, and whether serde skips the field.
#[derive(Default)]
struct SerdeNames {
    rename: Option<String>,
    rename_all: Option<syn::LitStr>,
    skip: bool,
}

/// Reads serde's attributes of names among `attrs`; every other serde attribute is passed over.
fn serde_names(attrs: &[syn::Attribute]) -> syn::Result<SerdeNames> {
    let mut names = SerdeNames::default();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            let renames = meta.path.is_ident("rename") || meta.path.is_ident("rename_all");
            if renames && meta.input.peek(syn::Token![=]) {
                let value: syn::LitStr = meta.value()?.parse()?;
                if meta.path.is_ident("rename") {
                    names.rename = Some(value.value());
                } else {
                    names.rename_all = Some(value);
                }
            } else if renames {
                let rename = meta.path.is_ident("rename");
                meta.parse_nested_meta(|part| {
                    let value: syn::LitStr = part.value()?.parse()?;
                    match (part.path.is_ident("deserialize"), rename) {
                        (true, true) => names.rename = Some(value.value()),
                        (true, false) => names.rename_all = Some(value),
                        (false, _) => {}
                    }
                    Ok(())
                })?;
            } else if meta.path.is_ident("skip") || meta.path.is_ident("skip_deserializing") {
                names.skip = true;
            } else if meta.input.peek(syn::Token![=]) {
                let _: syn::Expr = meta.value()?.parse()?;
            } else if meta.input.peek(syn::token::Paren) {
                let _: proc_macro2::Group = meta.input.parse()?;
            }
            Ok(())
        })?;
    }
    Ok(names)
}

/// The field `name` as serde's `rename_all = "case"` renames it.
fn renamed_all(name: &str, case: &syn::LitStr) -> syn::Result<String> {
    let pascal: String = name
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect();
    Ok(match case.value().as_str() {
        "snake_case" | "lowercase" => name.to_owned(),
        "UPPERCASE" | "SCREAMING_SNAKE_CASE" => name.to_ascii_uppercase(),
        "PascalCase" => pascal,
        "camelCase" => {
            let mut chars = pascal.chars();
            chars
                .next()
                .map(|first| first.to_ascii_lowercase().to_string() + chars.as_str())
                .unwrap_or_default()
        }
        "kebab-case" => name.replace('_', "-"),
        "SCREAMING-KEBAB-CASE" => name.to_ascii_uppercase().replace('_', "-"),
        _ => {
            return Err(syn::Error::new(
                case.span(),
                "`navis::Fields` doesn't know this `rename_all` case",
            ));
        }
    })
}

/// Makes a struct the rows of a table of [`TableData`](../navis/trait.TableData.html): a typed
/// handle for each of its fields, as a model's are, and the names and values a table reads.
/// One field names a row, its key:
///
/// ```ignore
/// #[derive(Clone, Debug, navis::TableRow)]
/// pub struct Trace {
///     #[table_row(key)]
///     pub id: String,
///     pub status: i32,
/// }
///
/// table.column(Trace::status).badge()
/// ```
///
/// Each field's type is one a model's column may be: what the framework reads as a value.
#[proc_macro_derive(TableRow, attributes(table_row))]
pub fn table_row(item: TokenStream) -> TokenStream {
    expand_table_row(item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The handles, the names and the values of a struct's fields, for a table.
fn expand_table_row(item: TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let input: syn::DeriveInput = syn::parse(item)?;
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`navis::TableRow` is derived for a struct without generics",
        ));
    }
    let syn::Data::Struct(syn::DataStruct {
        fields: syn::Fields::Named(fields),
        ..
    }) = &input.data
    else {
        return Err(syn::Error::new(
            name.span(),
            "`navis::TableRow` is derived for a struct with named fields",
        ));
    };
    let row = name.to_string();
    let mut key = None;
    let mut handles = Vec::new();
    let mut columns = Vec::new();
    for field in &fields.named {
        let Some(ident) = field.ident.as_ref() else { continue };
        let text = ident.to_string();
        let text = text.strip_prefix("r#").unwrap_or(&text).to_owned();
        for attribute in field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("table_row"))
        {
            attribute.parse_nested_meta(|meta| {
                if !meta.path.is_ident("key") {
                    return Err(meta.error("`#[table_row(..)]` takes `key`"));
                }
                if key.is_some() {
                    return Err(meta.error("a row has one key: `#[table_row(key)]` marks one field"));
                }
                key = Some(text.clone());
                Ok(())
            })?;
        }
        let (vis, kind) = (&field.vis, &field.ty);
        let doc = format!("The `{text}` column.");
        handles.push(quote_spanned! {kind.span()=>
            #[doc = #doc]
            #[allow(non_upper_case_globals)]
            #vis const #ident: ::navis::__private::Column<Self, #kind> = ::navis::__private::Column::__new(
                #row,
                #text,
                |row| &row.#ident,
                |row| &mut row.#ident,
            );
        });
        columns.push(quote_spanned! {kind.span()=>
            ::navis::__private::RowField::<#name> {
                name: #text,
                field: #text,
                value: |row| ::navis::__private::__value::<#kind>(&row.#ident),
                required: false,
                relations: &[],
            }
        });
    }
    let Some(key) = key else {
        return Err(syn::Error::new(
            name.span(),
            "a table's row names its key: mark the field that tells rows apart with `#[table_row(key)]`",
        ));
    };
    Ok(quote! {
        impl #name {
            #(#handles)*
        }

        impl ::navis::TableRow for #name {
            const NAME: &'static str = #row;

            fn columns() -> &'static [::navis::__private::RowField<Self>] {
                const COLUMNS: &[::navis::__private::RowField<#name>] = &[#(#columns),*];
                COLUMNS
            }

            fn key_name() -> &'static str {
                #key
            }
        }
    })
}

/// Adds a table of the application's own rows, its `impl TableData`, to the panel:
///
/// ```ignore
/// pub struct Traces;
///
/// #[navis::table_data]
/// impl TableData for Traces {
///     type Row = Trace;
///     type Narrow = ();
///
///     fn table(table: Table<Traces>) -> Table<Traces> {
///         table.column(Trace::status).badge()
///     }
///
///     async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
///         Ok(Rows::more(read_traces(ask.offset(), ask.limit()).await?, false))
///     }
/// }
/// ```
///
/// The panel builds its table at start and stops there when the table asks for what can't be,
/// as it does a resource's. `fn table` may end its chain on any finished item.
#[proc_macro_attribute]
pub fn table_data(arguments: TokenStream, item: TokenStream) -> TokenStream {
    expand_table_data(arguments, item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The `impl TableData` as it is written, what a table of it needs, and its registration.
fn expand_table_data(arguments: TokenStream, item: TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    if !arguments.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "`#[navis::table_data]` takes no settings",
        ));
    }
    let mut item: ItemImpl = syn::parse(item)?;
    if !item.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.generics,
            "`#[navis::table_data]` goes on an `impl TableData` of one type, without generics",
        ));
    }
    with_cursor(&mut item);
    let data = &item.self_ty;
    Ok(quote! {
        #item

        impl ::navis::__private::TableOf for #data {
            type Row = <#data as ::navis::TableData>::Row;
            type Narrow = <#data as ::navis::TableData>::Narrow;
            type Filters = ::navis::__private::ValueFilters;
        }

        ::navis::__private::inventory::submit! {
            ::navis::__private::DataRegistration::of::<#data>()
        }
    })
}
