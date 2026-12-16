//! What the `#[navis::resource]` attribute implements besides `Resource`: queries, access, writes
//! and relations, and the types they trade in.

use super::*;
use crate::relation::{AnyRow, RowList};

/// The model's own queries, which `#[navis::resource]` writes for each resource.
#[doc(hidden)]
pub trait Queries: Resource {
    /// The model's whole table.
    fn query() -> Builder<Self::Model>;
    /// The records of `base` the user of `request` sees: those among the resource's own
    /// `fn query` of the whole table, by key, or `base` as it is. `base` may be any query of the
    /// model, such as a record's relation, which then keeps the resource's scope.
    fn scoped_from(
        request: &Request,
        base: Builder<Self::Model>,
    ) -> impl Future<Output = laravel::Result<Builder<Self::Model>>> + Send;
    /// The records the user of `request` sees: the resource's own `fn query`, or the whole table.
    fn scoped(request: &Request) -> impl Future<Output = laravel::Result<Builder<Self::Model>>> + Send {
        Self::scoped_from(request, Self::query())
    }
    /// A record's key from the text it has in an address or a form.
    fn parse_key(text: &str) -> Option<<Self::Model as Model>::Key>;
}

/// Something a user does with a resource, as its policy or its `allowed` is asked about it:
///
/// ```ignore
/// async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool {
///     match operation {
///         Operation::Update(post) | Operation::Delete(post) => post.author_id == cx.user().id,
///         Operation::ViewAny | Operation::View(_) | Operation::Create => true,
///     }
/// }
/// ```
pub enum Operation<'a, M> {
    /// Seeing the resource at all: its place in the menu and its table.
    ViewAny,
    /// Reading one record on its page.
    View(&'a M),
    /// Creating a record: the create button, the form and saving it.
    Create,
    /// Changing a record: its edit button, the form and saving it.
    Update(&'a M),
    /// Deleting a record: its delete button, alone or among the selected rows.
    Delete(&'a M),
}

/// Who may do what with a resource, which `#[navis::resource]` writes: the policy's answer when
/// the resource names one, else "yes" for everyone who may enter the panel.
#[doc(hidden)]
pub trait Access: Resource {
    const HAS_POLICY: bool;
    fn allows(
        request: &Request,
        operation: Operation<'_, Self::Model>,
    ) -> impl Future<Output = laravel::Result<Answer>> + Send;

    /// The types of user the resource's handlers and its `allowed` are written for, by the
    /// function's name, which the panel checks at start against its own.
    fn users() -> Vec<(&'static str, crate::user::UserType)> {
        Vec::new()
    }

    /// What the extractors of the resource's handlers take besides the context, such as the
    /// parent of a related list, by the function's name.
    fn needs() -> Vec<(&'static str, crate::parent::Need)> {
        Vec::new()
    }

    /// The resource's badge in the menu, its own `badge` asked with the visit's context, or
    /// none without one.
    fn menu_badge(
        _cx: &crate::page::ErasedPage,
    ) -> impl Future<Output = laravel::Result<Option<crate::block::Badge>>> + Send + 'static {
        async { Ok(None) }
    }
}

/// Whether the policy allows `operation`: its [`policy_answer`], without the reason.
pub(super) async fn policy_allows<R: Access>(
    request: &Request,
    operation: Operation<'_, R::Model>,
) -> laravel::Result<bool> {
    Ok(policy_answer::<R>(request, operation).await?.allowed())
}

/// The policy's answer about `operation`, asked once a request for each record.
pub(super) async fn policy_answer<R: Access>(
    request: &Request,
    operation: Operation<'_, R::Model>,
) -> laravel::Result<Answer> {
    let (name, key) = match &operation {
        Operation::ViewAny => ("view_any", String::new()),
        Operation::View(record) => ("view", list::key_of(*record)),
        Operation::Create => ("create", String::new()),
        Operation::Update(record) => ("update", list::key_of(*record)),
        Operation::Delete(record) => ("delete", list::key_of(*record)),
    };
    let question = format!("{}::{name}", std::any::type_name::<R>());
    crate::answers::answer(request, &question, key, R::allows(request, operation)).await
}

/// What is wrong with the request's input as `T` reads it, or `None`; nothing is saved.
///
/// # Errors
///
/// When validation itself fails, such as a rule that asks the database.
#[doc(hidden)]
pub async fn check<T>(request: &Request) -> laravel::Result<Option<InvalidInput>>
where
    T: serde::de::DeserializeOwned + laravel::validation::ValidatesRequest + Send + 'static,
{
    match request.validate::<T>().await {
        Ok(_) => Ok(None),
        Err(laravel::validation::ValidationError::Invalid(errors)) => Ok(Some(errors)),
        Err(laravel::validation::ValidationError::Failed(error)) => Err(error),
    }
}

/// The record a form saved, or what was wrong with the form's input.
#[doc(hidden)]
pub type Checked<M> = Result<M, InvalidInput>;

/// Saving a record from a form, which `#[navis::resource]` writes: through the input struct the
/// resource names or its handlers take, with that struct's validation, then through the
/// resource's own `store`, `update` and `destroy` when it has them.
#[doc(hidden)]
pub trait Writes: Resource {
    /// The fields of the form for a new record, or `None` when the resource creates none.
    fn fields() -> Option<Vec<Field>>;
    /// The fields of the form for a record, or `None` when the resource edits none.
    fn update_fields() -> Option<Vec<Field>>;
    /// The file fields the attribute names in `files(..)`.
    fn files() -> &'static [&'static str];
    /// The lists and maps the attribute names in `json(..)`.
    fn json() -> &'static [&'static str];
    /// The names of the input structs of the form for a new record and of the form for a
    /// record, such as `StorePost`, when the resource has them.
    fn inputs() -> (Option<&'static str>, Option<&'static str>);
    /// Validates the request's input and creates a record from it; `links` gets the keys the
    /// input links each relation in `sync(..)` to.
    fn create(
        request: &Request,
        uploads: &Uploads,
        links: &Links,
    ) -> impl Future<Output = laravel::Result<Checked<Self::Model>>> + Send;
    /// Validates the request's input and updates `record` from it; `links` as for `create`.
    fn update(
        request: &Request,
        record: Self::Model,
        uploads: &Uploads,
        links: &Links,
    ) -> impl Future<Output = laravel::Result<Checked<Self::Model>>> + Send;
    /// Validates the request's input as the form for a new record reads it, and nothing else:
    /// what is wrong, or `None`. A step's "Next" checks its fields with it.
    fn check(request: &Request) -> impl Future<Output = laravel::Result<Option<InvalidInput>>> + Send;
    /// Deletes `record`: through the resource's `destroy`, with `parts`, or the model's delete.
    fn destroy(parts: Option<Parts>, record: Self::Model) -> impl Future<Output = laravel::Result<()>> + Send;
    /// What the form for a new record starts with: the resource's `create`, by field name, or
    /// `None` without one.
    fn create_values(request: &Request) -> impl Future<Output = laravel::Result<Option<StartValues>>> + Send;
    /// What the form for `record` starts with: the resource's `edit`, by field name, or `None`
    /// without one, when the form shows the record.
    fn edit_values(
        request: &Request,
        record: &Self::Model,
    ) -> impl Future<Output = laravel::Result<Option<StartValues>>> + Send;
}

/// What a form starts with, by field name.
#[doc(hidden)]
pub type StartValues = serde_json::Map<String, serde_json::Value>;

/// What a resource's `create` or `edit` answered, by field name.
///
/// # Errors
///
/// When the handler failed, or its value isn't one of fields, such as a struct or a map.
#[doc(hidden)]
pub fn start_values<T: Serialize>(answer: laravel::Result<T>, handler: &str) -> laravel::Result<Option<StartValues>> {
    match serde_json::to_value(answer?)? {
        serde_json::Value::Object(values) => Ok(Some(values)),
        _ => Err(laravel::Error::msg(format!(
            "Navis: a resource's `{handler}` answers with something of fields, such as a struct or `json!({{ .. }})`"
        ))),
    }
}

/// What a resource's `store` takes last: the model's create builder, filled from the input,
/// as the framework's `CreateBuilder<Post>` or the model's own `PostCreate`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a resource's `store` takes the model's create builder last, not `{Self}`",
    label = "not a create builder of the resource's model",
    note = "write `create: CreateBuilder<Post>` (`laravel::model::CreateBuilder`) or the model's own `PostCreate`"
)]
pub trait CreateArgument<M: Model>: Sized {
    fn from_create(create: laravel::model::CreateBuilder<M>) -> Self;
}

impl<M: Model, T: From<laravel::model::CreateBuilder<M>>> CreateArgument<M> for T {
    fn from_create(create: laravel::model::CreateBuilder<M>) -> Self {
        Self::from(create)
    }
}

/// What a resource's `update` takes last: the record's update builder, filled from the input.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a resource's `update` takes the record's update builder last, not `{Self}`",
    label = "not an update builder of the resource's model",
    note = "write `update: UpdateBuilder<'_, Post>` (`laravel::model::UpdateBuilder`)"
)]
pub trait UpdateArgument<'a, M: Model>: Sized {
    fn from_update(update: laravel::model::UpdateBuilder<'a, M>) -> Self;
}

impl<'a, M: Model> UpdateArgument<'a, M> for laravel::model::UpdateBuilder<'a, M> {
    fn from_update(update: laravel::model::UpdateBuilder<'a, M>) -> Self {
        update
    }
}

/// What a resource's `allowed` answers: `bool`, `laravel::auth::Access` to say why not, or
/// `navis::Result` of either when it asks something that may fail, such as a policy.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a resource's `allowed` answers `bool`, `Access` or a `navis::Result` of either, not `{Self}`",
    label = "not an answer of `allowed`"
)]
pub trait Allowance {
    fn answer(self) -> laravel::Result<Answer>;
}

impl Allowance for bool {
    fn answer(self) -> laravel::Result<Answer> {
        Ok(self.into())
    }
}

impl Allowance for Answer {
    fn answer(self) -> laravel::Result<Answer> {
        Ok(self)
    }
}

impl<T: Allowance> Allowance for laravel::Result<T> {
    fn answer(self) -> laravel::Result<Answer> {
        self?.answer()
    }
}

/// The keys of the related records a form's input links each relation in `sync(..)` to, as
/// text, and the rows of each has-many in `rows(..)`, which the panel writes once the record is
/// saved.
#[doc(hidden)]
#[derive(Default)]
pub struct Links {
    keys: std::sync::Mutex<Vec<(&'static str, Vec<String>)>>,
    rows: std::sync::Mutex<Vec<(&'static str, Vec<AnyRow>)>>,
}

impl Links {
    /// The relation `name` links to the records of `keys`.
    pub fn put(&self, name: &'static str, keys: Vec<String>) {
        self.keys
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((name, keys));
    }

    /// The rows of the has-many `name`, as the input struct holds them, taken out of it.
    pub fn put_rows<L: RowList<Row: Send + 'static>>(&self, name: &'static str, list: &mut L) {
        let rows = list.take_rows().into_iter();
        let rows = rows.map(|row| Box::new(row) as AnyRow).collect();
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((name, rows));
    }

    pub(super) fn take_rows(&self) -> Vec<(&'static str, Vec<AnyRow>)> {
        std::mem::take(&mut *self.rows.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    pub(super) fn take(&self) -> Vec<(&'static str, Vec<String>)> {
        std::mem::take(&mut *self.keys.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

/// An input struct's field a relation in `sync(..)` takes its links from: the related records'
/// keys.
#[doc(hidden)]
pub trait SyncKeys {
    fn keys(&self) -> Vec<String>;
}

impl<K: std::fmt::Display> SyncKeys for Vec<K> {
    fn keys(&self) -> Vec<String> {
        self.iter().map(ToString::to_string).collect()
    }
}

/// The relations the attribute names in `relations(..)` and `sync(..)`, which
/// `#[navis::resource]` writes.
#[doc(hidden)]
pub trait Relating: Resource {
    fn declared() -> Vec<RelationSpec>;
}
