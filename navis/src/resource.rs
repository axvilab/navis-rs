//! Resources: a model's screens in the panel.
//!
//! ```ignore
//! pub struct Products;
//!
//! #[navis::resource]
//! impl Resource for Products {
//!     type Model = Product;
//! }
//! ```
//!
//! That is a working table of products in the menu. Everything else is an override in the same
//! `impl`.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use laravel::axum::http::request::Parts;
use laravel::db::Builder;
use laravel::http::{Download, Request};
use laravel::model::Model;
use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::action::{self, Actions, Done, Gate, Permission, Run, Spec};
use crate::form::probe::Field;
use crate::form::upload::Shelf;
use crate::form::upload::{FileView, Uploads};
use crate::form::{self, Form, ListShape, Money, Place, SectionView, Shapes};
use crate::i18n::Reader;
use crate::record_view::{EntrySection, EntrySpec, RecordView};
use crate::relation::{
    Linker, Linking, ListSpec, Owner, Pending, Related, RelatedQuery, RelationKind, RelationSpec, Relations,
};
use crate::table::columns::{Arranged, Choices, Sent};
use crate::table::filter::{Chosen, FilterKind, FilterRelation};
use crate::table::list::{
    self, ActionButton, Facts, ListState, RelationQuery, RowRights, Shape, TableView, ViewContext,
};
use crate::table::{
    ColumnSpec, ColumnTitles, Function, Look, Many, ManyCell, RelationColumn, Table, TitleLookup, Titled, cell, export,
};
use crate::{Color, Icon};

/// A model's screens in the panel. Implement it on a unit struct, with `#[navis::resource]` on
/// the `impl`.
///
/// Which records a user sees at all is the resource's `fn query`, written in the same `impl`
/// with the application's own user type (the attribute takes it out of the trait's `impl`):
///
/// ```ignore
/// fn query(query: Builder<Order>, user: &User) -> Builder<Order> {
///     if user.is_admin { query } else { query.filter(Order::customer_id.eq(user.id)) }
/// }
/// ```
///
/// It always gets the model's whole table. The table, its count, search, filters and download,
/// the forms and saving, and every action read records through it; a record outside it is a
/// 404. Related lists and cards keep to the records it returns, by key, within the relation.
/// Without it a user sees every record the policy's `view_any` lets them see the table of.
pub trait Resource: Send + Sync + 'static {
    /// The model the resource shows.
    type Model: Model + Serialize + Send + Sync;

    /// The name of one record, such as "Product". The model's name in words by default.
    const LABEL: Option<&'static str> = None;

    /// The name of many records, such as "Products", shown in the menu and as the table's title.
    /// The resource's name in words by default.
    const PLURAL_LABEL: Option<&'static str> = None;

    /// The part of the address after the panel's path, such as `products`. The resource's name
    /// in lower case with dashes by default.
    const SLUG: Option<&'static str> = None;

    /// The icon in the menu.
    const ICON: Icon = Icon::Table;

    /// The heading of the menu group the resource sits in. Without one it sits at the top.
    const GROUP: Option<&'static str> = None;

    /// Whether the resource has an entry in the menu. `false` keeps out of it a resource whose
    /// records are reached through other records, such as an order's lines; its pages still
    /// open for whoever may see them.
    const IN_MENU: bool = true;

    /// What a record is called in the panel: in the question before deleting it, in its form's
    /// title. By default the first of its `name`, `title`, `label`, `subject`, `reference`, `sku`
    /// or `email` columns that has text, else the first column with a unique index of its own
    /// that has text (an order's `number`), else its key.
    fn title(record: &Self::Model) -> String {
        default_title(record)
    }

    /// The table. It arrives generated from the model; return it changed.
    fn table(table: Table<Self::Model>) -> Table<Self::Model> {
        table
    }

    /// The form, when the resource names an input struct. It arrives generated from that struct;
    /// return it changed.
    fn form(form: Form<Self::Model>) -> Form<Self::Model> {
        form
    }

    /// The actions on a record and on the selected records, besides the built-in delete. See
    /// [`crate::action`].
    fn actions(actions: Actions<Self::Model>) -> Actions<Self::Model> {
        actions
    }

    /// The related lists under a record's form. They arrive generated, one for each has-many,
    /// has-one, through or many-to-many relation the resource names in `relations(..)`, except a
    /// many-to-many in `sync(..)`, whose links the form edits; return them changed. See
    /// [`Relations`].
    fn relations(relations: Relations<Self::Model>) -> Relations<Self::Model> {
        relations
    }

    /// The record's own page, read only. It arrives laid out like the form, or like the table
    /// for a resource without a form; name its values to lay it out another way, or say where it
    /// opens. See [`RecordView`]. [`Actions::without_view`] takes the page away.
    fn view(view: RecordView<Self::Model>) -> RecordView<Self::Model> {
        view
    }

    /// Blocks of your own on the resource's screens: in the header, above, below or beside
    /// the list, the create and edit pages and a record's page. See [`Screens`](crate::Screens).
    fn screens(screens: crate::Screens<Self::Model>) -> crate::Screens<Self::Model> {
        screens
    }

    /// A badge beside the resource in the menu, such as how many records wait; `None` shows
    /// none. It is worked out for every page of the panel that shows the menu, so keep it quick.
    fn badge(
        cx: crate::ScreenContext<Self::Model>,
    ) -> impl Future<Output = laravel::Result<Option<crate::block::Badge>>> + Send {
        drop(cx);
        async { Ok(None) }
    }
}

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
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The policy's answer about `operation`, asked once a request for each record.
async fn policy_allows<R: Access>(request: &Request, operation: Operation<'_, R::Model>) -> laravel::Result<bool> {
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

/// What a resource's `allowed` answers: `bool`, or `navis::Result<bool>` when it asks
/// something that may fail, such as a policy.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a resource's `allowed` answers `bool` or `navis::Result<bool>`, not `{Self}`",
    label = "not an answer of `allowed`"
)]
pub trait Allowance {
    fn answer(self) -> laravel::Result<bool>;
}

impl Allowance for bool {
    fn answer(self) -> laravel::Result<bool> {
        Ok(self)
    }
}

impl Allowance for laravel::Result<bool> {
    fn answer(self) -> laravel::Result<bool> {
        self
    }
}

/// The keys of the related records a form's input links each relation in `sync(..)` to, as
/// text, which the panel writes once the record is saved.
#[doc(hidden)]
#[derive(Default)]
pub struct Links(std::sync::Mutex<Vec<(&'static str, Vec<String>)>>);

impl Links {
    /// The relation `name` links to the records of `keys`.
    pub fn put(&self, name: &'static str, keys: Vec<String>) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((name, keys));
    }

    fn take(&self) -> Vec<(&'static str, Vec<String>)> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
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

/// A resource added to the panel with `#[navis::resource]`.
#[doc(hidden)]
pub struct Registration {
    build: fn() -> Arc<dyn AnyResource>,
}

impl Registration {
    #[must_use]
    pub const fn of<R: Queries + Access + Writes + Relating>() -> Self {
        Self {
            build: || Arc::new(Handle::<R>::new()),
        }
    }
}

inventory::collect!(Registration);

impl Info {
    /// The name of one record in `lang`, such as "Product", translated.
    pub(crate) fn label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        i18n.get(lang, &self.label, &[])
    }

    /// What creates a record, on buttons and as the new record's form's title: the phrase the
    /// panel's texts in `lang` give for "Create " and the label in lower case, such as
    /// "Create customer": "Створити клієнта"; else the label and "new record", which reads
    /// right in every language: "Customer: new record", "Клієнт: новий запис".
    pub(crate) fn create_label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        let phrase = format!("Create {}", self.label.to_lowercase());
        i18n.own(lang, &phrase)
            .unwrap_or_else(|| i18n.get(lang, ":Label: new record", &[("label", self.label(i18n, lang))]))
    }

    /// What changes a picked record, on a picker's edit button: the phrase the panel's texts in
    /// `lang` give for "Edit " and the label in lower case, such as "Edit customer": "Kunden
    /// bearbeiten"; else the label and "edit", which reads right in every language:
    /// "Customer: edit", "Клієнт: редагування".
    pub(crate) fn edit_label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        let phrase = format!("Edit {}", self.label.to_lowercase());
        i18n.own(lang, &phrase)
            .unwrap_or_else(|| i18n.get(lang, ":Label: edit", &[("label", self.label(i18n, lang))]))
    }

    /// What a question's `:title` names in the form for a new record, which has no title yet:
    /// "the new product", translated.
    pub(crate) fn new_title(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        let label = self.label(i18n, lang).to_lowercase();
        i18n.get(lang, "the new :label", &[("label", label)])
    }

    /// The name of many records in `lang`, such as "Products", translated.
    pub(crate) fn plural(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        i18n.get(lang, &self.plural, &[])
    }
}

/// A menu group's heading in `lang`, such as "Shop", translated.
pub(crate) fn group_label(group: &str, i18n: &crate::i18n::I18n, lang: &str) -> String {
    i18n.get(lang, group, &[])
}

/// What the panel shows of a resource outside its own screens.
#[derive(Clone, Debug)]
pub(crate) struct Info {
    pub slug: String,
    pub label: String,
    pub plural: String,
    pub icon: Icon,
    pub group: Option<&'static str>,
    pub in_menu: bool,
    /// The model it shows, by its type, its name and the name a polymorphic relation's type
    /// column stores for it.
    pub model: TypeId,
    /// The resource's own type, as `#[navis::page(resource = ..)]` names it.
    pub resource: TypeId,
    pub model_name: &'static str,
    pub morph: &'static str,
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// A resource of any model, as the panel's routes use it.
pub(crate) trait AnyResource: Send + Sync {
    fn info(&self) -> &Info;

    /// The relations the resource names.
    fn relations(&self) -> &[RelationSpec];

    /// The related lists under a record's form.
    fn lists(&self) -> &[ListSpec];

    /// How the related lists show when there are several, when the resource says.
    fn related_layout(&self) -> Option<crate::relation::RelatedLayout>;

    /// How many of `base`'s records, another record's related records of this resource's model,
    /// the user sees: the count a related list's tab shows.
    fn related_count<'a>(&'a self, request: &'a Request, base: Box<dyn Any + Send>) -> Boxed<'a, u64>;

    /// Whether the resource's form has a field of this name.
    fn has_field(&self, name: &str) -> bool;

    /// The related lists of the record with this key, when the user may read it on its own
    /// page or change it, and whether they may read it there and change it: `None` when there
    /// is no such record, or neither page; a 403 when the policy refuses both.
    fn lists_of<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> Boxed<'a, Option<(Vec<ListBase>, bool, bool)>>;

    /// The table of the records of `base`, another record's related records of this resource's
    /// model, at the state the address asks for: a related list, which shows neither the column
    /// `left_out` that ties them to that record nor its filter, and whose rows do no more than
    /// `limits` allow.
    fn related_list<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        left_out: Option<&'static str>,
        limits: Limits,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView>;

    /// The to-many columns of its table sorted by a sum or another value of a column of the
    /// related records, by the relation's name: such a sort follows the relation back.
    fn sorted_aggregates(&self) -> Vec<&'static str>;

    /// Whether the resource names a policy.
    fn has_policy(&self) -> bool;

    /// Asks the database which of the model's columns is unique, for its records' default
    /// titles; once per table.
    fn learn_title(&self) -> Boxed<'_, ()>;

    /// Stops at start when a field of its form or an action's form spans more columns than
    /// its section has, `panel` being the panel's columns.
    fn check_columns(&self, panel: crate::form::Columns);

    /// Whether the user of `request` may see the resource.
    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// How many records the user of `request` sees: one count query.
    fn count<'a>(&'a self, request: &'a Request) -> Boxed<'a, u64>;

    /// The table at the state the address asks for, with what the user may do to each row.
    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView>;

    /// What the user chose in the table's column manager after it was sent as a form, from
    /// what they had chosen before.
    fn choose_columns<'a>(&'a self, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices>;

    /// The table at the state the address asks for, every page of it, as a CSV download;
    /// `None` when the table isn't offered for download.
    fn export<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>>;

    /// Whether the resource has a form to create and edit records with.
    fn has_form(&self) -> bool;

    /// What another table's columns of relations to this resource's model show, for a download:
    /// the records the user of `request` sees, by their value in `owner` (the key by default),
    /// with the resource's title and their columns `shows`.
    fn titles<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: Vec<&'static str>,
    ) -> Boxed<'a, TitleLookup>;

    /// What another table's columns of relations to this resource's model show on a page: the
    /// records the user of `request` sees whose value in `owner` (the key by default) is one of
    /// `values`, with the resource's title, their columns `shows`, and whether the user may
    /// change them.
    fn records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: &'a [&'static str],
        values: Vec<laravel::db::Value<'static>>,
    ) -> Boxed<'a, HashMap<String, Titled>>;

    /// How the resource's table shows its model's column `column`, which another table's column
    /// of a relation showing that column borrows.
    fn look(&self, column: &str) -> Option<Look<'_>>;

    /// The condition that keeps the records of this resource's model the user of `request` sees,
    /// and that a search for the term finds, when one is given, by the resource's own search:
    /// for a query that reaches them through another table's relation.
    fn keeps<'a>(
        &'a self,
        request: &'a Request,
        search: Option<(&'a str, &'a crate::i18n::Names<'a>)>,
    ) -> Boxed<'a, laravel::db::Condition>;

    /// What a related query of this model keeps of the records the user of `request` sees
    /// among those `keys` name, as an address writes them: what a to-many filter by records
    /// asks of a row's related records.
    fn keeps_picked<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, laravel::db::Condition>;

    /// The condition that keeps the records of this resource's model a picker offers the user
    /// of `request`: those they see, narrowed as the field asks. The links a field of many may
    /// change; the others stay as they are.
    fn keeps_offered<'a>(&'a self, request: &'a Request, picker: &'a form::Picker)
    -> Boxed<'a, laravel::db::Condition>;

    /// The name the model's key goes by in its JSON.
    fn key_field(&self) -> &'static str;

    /// The aggregate `function` of the column `column` over the records the user of `request`
    /// sees whose `foreign_key` holds the value in the column `outer` of another table's row,
    /// to sort its rows by.
    fn aggregate_value<'a>(
        &'a self,
        request: &'a Request,
        foreign_key: &'static str,
        function: Function,
        column: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr>;

    /// The values in `owner` (the key by default) of the records the user of `request` sees
    /// that a search for `term` finds, by their column `show` or by the resource's own search:
    /// a query another table's key column is compared with.
    fn found<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: Option<&'static str>,
        term: &'a str,
        names: &'a crate::i18n::Names<'a>,
    ) -> Boxed<'a, Builder>;

    /// The values in `owner` (the key by default) of the records the user of `request` sees
    /// among those `keys` name, as an address writes them: what a filter by records keeps.
    fn picked<'a>(&'a self, request: &'a Request, owner: Option<Owner>, keys: &'a [String]) -> Boxed<'a, Builder>;

    /// The records the user of `request` sees among those `keys` name, titled by the resource:
    /// what a filter by records says it is set to. One query.
    fn picked_records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<Owner>,
        keys: &'a [String],
    ) -> Boxed<'a, Vec<Offered>>;

    /// The column `show` of the record the user of `request` sees whose value in `owner` (the
    /// key by default) is in the column `outer` of another table's row, to sort its rows by.
    fn sort_value<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr>;

    /// Where the form opens: for an existing record when `editing`.
    fn place(&self, editing: bool) -> Place;

    /// What the resource's form says of closing on a click beside its dialog and of warning
    /// about changes not saved.
    fn form_guards(&self) -> (Option<bool>, Option<bool>);

    /// Where the resource's form goes once saved, when it says: for an existing record when
    /// `editing`.
    fn after_save(&self, editing: bool) -> Option<form::AfterSave>;

    /// Whether the resource's form for a new record offers "Create & create another".
    fn creates_another(&self) -> bool;

    /// Whether the user of `request` may create a record: the resource has a form and its policy
    /// agrees.
    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// Whether the user of `request` sees the record with this key: it exists and is in their
    /// scope. One query.
    fn sees<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// The record with this key and its title, for a page of its own the application wrote:
    /// `None` when the user doesn't see it, a 403 when the policy doesn't let them read it.
    fn record_for_page<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Option<(Record, String)>>;

    /// Whether the user of `request` may change `record`, and delete it, as its own page asks.
    fn record_rights<'a>(&'a self, request: &'a Request, record: &'a Record) -> Boxed<'a, (bool, bool)>;

    /// Whether the user of `request` may change the record with this key: it is theirs to see
    /// and the policy agrees.
    fn may_update<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// Whether the user of `request` may open the own page of the record with this key: records
    /// have one, it is theirs to see and the policy agrees.
    fn may_view_record<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// The resource's own blocks on screen `which` for one visit, `None` when it has none.
    fn screen<'a>(
        &'a self,
        which: crate::screen::Which,
        seed: ScreenSeed<'a>,
    ) -> Boxed<'a, Option<crate::screen::Placed>>;

    /// The resource's badge in the menu for one visit, `None` when it has none.
    fn badge<'a>(&'a self, seed: ScreenSeed<'a>) -> Boxed<'a, Option<crate::block::Badge>>;

    /// The row actions offered on the record's own form that the user of `request` may run on
    /// `record`, as its edit form or page read it, as buttons; Delete is the form's own. Without
    /// `deletes`, as when opened from a related list without delete, those allowed as deleting
    /// is are left out.
    fn record_actions<'a>(
        &'a self,
        request: &'a Request,
        record: &'a Record,
        deletes: bool,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<ActionButton>>;

    /// The picker of the form's field `field`, the key of a belongs-to the resource lists;
    /// `defaults` are the panel's.
    fn picker(&self, field: &str, defaults: form::PickerDefaults) -> Option<form::Picker>;

    /// The form's fields that pick a related record.
    fn picker_fields(&self) -> Vec<&'static str>;

    /// The related model and column of the table's filter `name`, when it filters by the
    /// records of a belongs-to.
    fn records_filter(&self, name: &str) -> Option<(TypeId, Option<Owner>)>;

    /// A page of the records a picker of this resource's model offers: those the user of
    /// `request` sees, narrowed as the field asks, found by the resource's search.
    fn pick<'a>(&'a self, request: &'a Request, asked: Pick<'a>) -> Boxed<'a, Picked>;

    /// What a picker of this resource's model shows in a form: every record it offers when they
    /// are few, else only the one picked now, `current`, by its value.
    fn offer<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        current: Option<&'a str>,
    ) -> Boxed<'a, Offering>;

    /// Whether a picker of this resource's model offers the record whose value is `value`.
    fn offers<'a>(&'a self, request: &'a Request, picker: &'a form::Picker, value: &'a str) -> Boxed<'a, bool>;

    /// Whether a picker of this resource's model offers every record whose key is among
    /// `values`. One query.
    fn offers_all<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, bool>;

    /// The value the record with this key holds in the column `column`, as a form sends it.
    fn stored<'a>(&'a self, request: &'a Request, key: &'a str, column: &'a str) -> Boxed<'a, Option<String>>;

    /// The form for a new record.
    fn new_form<'a>(&'a self, request: &'a Request, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>>;

    /// The form for a new record filled from the record with this key, by the resource's
    /// [`Action::replicate`](crate::Action::replicate): a 404 when the resource has no such
    /// action, creates no records or the user doesn't see the record, a 403 when they may not
    /// copy it.
    fn replica_form<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<SectionView>>;

    /// The form for the record with this key. `None` when there is no such record; a 403 when
    /// the user may not change it.
    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>>;

    /// Where the record's own page opens, when records have one.
    fn view_place(&self) -> Option<Option<Place>>;

    /// The record with this key on its own page; `None` when there is none the user sees, or
    /// no such page, a 403 when the policy doesn't let the user read it.
    fn record_page<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<RecordPage>>;

    /// The records before and after the one with `key` in the resource's table at `state`.
    fn neighbours<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, list::Neighbours>;

    /// The form's fields that hold a moment in time: the browser sends them on the panel's clock,
    /// without a zone.
    fn moment_fields(&self) -> Vec<&'static str>;
    /// The fields that hold money.
    fn money_fields(&self) -> Vec<Money>;
    /// Each field of the form and its label, as `names` words it.
    fn field_labels(&self, names: &crate::i18n::Names<'_>) -> Vec<(&'static str, String)>;
    /// The lists and maps the form edits, and how.
    fn list_shapes(&self) -> Vec<(&'static str, ListShape)>;
    /// The fields of several files.
    fn file_lists(&self) -> Vec<&'static str>;
    /// The fields a form's draft never keeps: passwords, secrets and files.
    fn unkept_fields(&self) -> Vec<&'static str>;
    /// The password fields of the form for a record, which a browser sends empty when nobody
    /// typed a new password.
    fn password_fields(&self) -> Vec<&'static str>;
    /// The fields the form for a record, when `editing`, or for a new record, doesn't send:
    /// what comes for them anyway is dropped.
    fn unsent_fields(&self, editing: bool) -> Vec<&'static str>;

    /// Creates a record from the request's input when the user may.
    ///
    /// `picking` is the picker of another form the record is created for: the record saved comes
    /// back as that picker offers it. `via` is the related list of another record it is created
    /// from: the record is kept only when that list then holds it.
    fn store<'a>(
        &'a self,
        request: &'a Request,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        via: Option<Via>,
    ) -> Boxed<'a, Saved>;

    /// Updates the record with this key from the request's input; `removed` names the file
    /// fields whose file the user asked to remove. `picking` is the picker of another form the
    /// record was changed from: the record saved comes back as that picker offers it.
    fn update<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        removed: Removed,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
    ) -> Boxed<'a, Saved>;

    /// The action of this kind at `slug`, as the routes need to know it.
    fn action(&self, kind: Kind, slug: &str) -> Option<ActionInfo>;

    /// What a field of the action's form needs before its input struct reads what was sent.
    fn action_shapes(&self, kind: Kind, slug: &str) -> Shapes;

    /// The records with these keys that the user may run the action on, with the action's form:
    /// what its page or dialog shows, and how many were refused or gone. `None` when the resource
    /// has no such action.
    fn action_page<'a>(
        &'a self,
        request: &'a Request,
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<ActionPage>>;

    /// Runs the action at `slug` of the form's field `field`, for the record with this key or
    /// for a new one, on what the form holds now; its closure's arguments are extracted from
    /// `parts`, the visit's context in their extensions.
    fn field_action<'a>(
        &'a self,
        sent: (&'a Request, Parts),
        key: Option<&'a str>,
        field: &'a str,
        slug: &'a str,
        sent: FieldSent,
    ) -> Boxed<'a, FieldRan>;

    /// The most records a bulk action runs on at once.
    fn bulk_limit(&self) -> usize;

    /// Runs the action on the records with these keys that exist and that the user may run it
    /// on, with what its form sent; its closure's arguments are extracted from `parts`, the
    /// visit's context in their extensions.
    fn run_action<'a>(
        &'a self,
        sent: (&'a Request, Parts),
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
    ) -> Boxed<'a, Ran>;
}

/// A related list under a record, ready to be read.
pub(crate) struct ListBase {
    pub list: ListSpec,
    /// What the record is called.
    pub title: String,
    /// The relation's own query of the related model, boxed: the list's records.
    pub query: Box<dyn Any + Send>,
    /// What the list leaves out as leading back to the record: the related model's column that
    /// holds the record's value (its belongs-to back), or its many-to-many back.
    pub left_out: Option<&'static str>,
    /// What ties a new record to the record, when the list creates them.
    pub fill: Option<Fill>,
    /// How a many-to-many's list links records to the record and unlinks them.
    pub links: Option<LinkOps>,
}

/// The keys of related records, as an address sends them, and the work done with them.
pub(crate) type KeysDo<T> = Arc<dyn Fn(Vec<String>) -> Pending<T> + Send + Sync>;

/// Changes the join row of one related record, by key, with a toggle's values.
pub(crate) type UpdateOne = Arc<dyn Fn(String, Box<dyn Any + Send>) -> Pending<u64> + Send + Sync>;

/// What a many-to-many's related list does with the links of one record.
#[derive(Clone)]
pub(crate) struct LinkOps {
    /// Links the records of these keys.
    pub attach: KeysDo<()>,
    /// Unlinks them.
    pub detach: KeysDo<u64>,
    /// Changes the join row of the record of this key with a toggle's values.
    pub update: UpdateOne,
    /// The join rows of these records, by key, when the list shows any of their columns.
    pub joins: Option<KeysDo<HashMap<String, serde_json::Value>>>,
    /// The related records linked to the record.
    pub linked: form::Narrowing,
    /// The related records not linked to it.
    pub unlinked: form::Narrowing,
}

/// The column of a related record that ties it to its parent, and the parent's value it holds.
#[derive(Clone, Debug)]
pub(crate) struct Fill {
    pub foreign_key: &'static str,
    pub value: String,
}

/// What a related list's rows may do, besides what the related resource's policy allows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub edit: bool,
    pub delete: bool,
    /// Only the first record, as a card shows it: no count, actions or filters.
    pub one: bool,
}

/// A record created from a related list of another record: the list's records, as the
/// relation's own query, boxed, and the column that ties the record to the other, or, for a
/// many-to-many's list, what links the new record to the other.
pub(crate) struct Via {
    pub query: Box<dyn Any + Send>,
    pub foreign_key: &'static str,
    pub attach: Option<KeysDo<()>>,
}

/// The panel's resources and those the user sees, which saving a form's links needs.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    pub resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    pub visible: &'a [String],
}

/// What a picker asks a resource for.
pub(crate) struct Pick<'a> {
    /// The related column the picked value is, the key by default.
    pub owner: Option<&'static str>,
    pub search: &'a str,
    /// Counted from 1.
    pub page: u64,
    pub narrowing: Option<&'a form::Narrowing>,
    /// What the field calls each record, when not the resource's title.
    pub title: Option<&'a form::Titling>,
    /// Whether the field changes the picked record: each record says whether the user may.
    pub editable: bool,
    pub names: crate::i18n::Names<'a>,
}

/// One record a picker offers.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Offered {
    pub key: String,
    pub title: String,
    /// The record's own key, when the picker changes records and the user may change this one.
    pub edit: Option<String>,
}

/// A page of the records a picker offers.
#[derive(Debug)]
pub(crate) struct Picked {
    pub records: Vec<Offered>,
    /// Another page follows.
    pub more: bool,
}

/// How many records a picker shows at a time.
pub(crate) const PICK_PAGE: u64 = 20;

/// A picker lists every record it offers up to this many; above, it asks for them as the user
/// types.
pub(crate) const PRELOAD: u64 = 50;

/// What a picker shows in a form.
pub(crate) struct Offering {
    /// Every record it offers, when they are few.
    pub all: Option<Vec<Offered>>,
    /// The record picked now, when it is offered.
    pub current: Option<Offered>,
}

/// Where an action runs: on one record, or on the selected ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Row,
    Bulk,
}

impl Kind {
    /// The part of the address the actions of this kind are under.
    pub(crate) const fn path(self) -> &'static str {
        match self {
            Self::Row => "actions",
            Self::Bulk => "bulk",
        }
    }
}

/// An action, as the routes need to know it.
pub(crate) struct ActionInfo {
    /// Its label, as the application wrote it.
    pub label: String,
    pub color: Color,
    pub confirm: Option<String>,
    /// What running it does, said under the question.
    pub explain: Option<String>,
    /// It asks for something in a form first.
    pub asks: bool,
    /// What its form says of closing on a click beside it and of warning about changes.
    pub guards: (Option<bool>, Option<bool>),
    /// It is [`Action::replicate`](crate::Action::replicate): it opens the form for a new
    /// record instead of running.
    pub replicate: bool,
    /// It is allowed as deleting is: the built-in delete, or `.permission(Permission::Delete)`.
    pub deletes: bool,
}

/// An action's page or dialog: its question and form, and the records it runs on.
pub(crate) struct ActionPage {
    /// What the records are called; one for a row action.
    pub titles: Vec<String>,
    /// The keys of the records the user may run it on.
    pub keys: Vec<String>,
    pub sections: Vec<SectionView>,
    /// How many of the records the user may not run it on.
    pub refused: u64,
    /// How many of the keys name no record, such as one deleted meanwhile.
    pub gone: u64,
}

/// What a form sent to one of its fields' actions.
pub(crate) struct FieldSent {
    /// Everything the form holds, as typed.
    pub values: serde_json::Map<String, serde_json::Value>,
    /// Its question was answered.
    pub confirmed: bool,
}

/// What a field's action did.
pub(crate) enum FieldRan {
    Done(Done),
    /// It asks first: its question, what running it does and its label, as the application
    /// wrote them, its colour, and what the record is called (none in the form for a new record).
    Asks {
        question: String,
        explain: Option<String>,
        label: String,
        color: &'static str,
        title: Option<String>,
    },
}

/// What running an action did.
pub(crate) enum Ran {
    /// It ran on `ran` records; `refused` were left out, as the user may not run it on them, and
    /// `gone` keys named no record.
    Done {
        done: Done,
        ran: u64,
        refused: u64,
        gone: u64,
    },
    /// What the action's form sent broke its input struct's rules; nothing ran.
    Invalid(InvalidInput),
}

/// What the user asked to remove from a record's file fields: the file of a field of one, and
/// stored files of a field of several.
#[derive(Debug, Default)]
pub(crate) struct Removed {
    pub fields: Vec<String>,
    pub files: Vec<String>,
}

/// The form for an existing record.
pub(crate) struct EditForm {
    /// What the record is called.
    pub title: String,
    pub sections: Vec<SectionView>,
    /// Whether the user may delete the record, so the form offers it.
    pub deletable: bool,
    /// Whether the record has its own page the user may open, which its breadcrumbs lead to.
    pub viewable: bool,
    /// The related lists under the form.
    pub lists: Vec<ListBase>,
    /// The record itself, for the actions offered on it.
    pub record: Record,
}

/// What a screen's blocks are worked out from: the user, the record when there is one, the
/// language and the page's address.
pub(crate) struct ScreenSeed<'a> {
    pub user: Arc<dyn Any + Send + Sync>,
    pub record: Option<&'a Record>,
    pub lang: String,
    pub query: Vec<(String, String)>,
    pub i18n: Arc<crate::i18n::I18n>,
    /// The panel's time zone, whose clock moments are shown by.
    pub zone: laravel::time::tz::TimeZone,
}

/// A record of whichever model a resource shows, kept to be asked about again in the same
/// request instead of being read once more.
pub(crate) type Record = Box<dyn Any + Send + Sync>;

/// A record's own page.
pub(crate) struct RecordPage {
    /// What the record is called.
    pub title: String,
    pub sections: Vec<EntrySection>,
    /// Whether the user may change the record, and delete it.
    pub editable: bool,
    pub deletable: bool,
    /// The cards and related lists under its values.
    pub lists: Vec<ListBase>,
    /// Its edit form, to show disabled in place of its values.
    pub form: Option<Vec<SectionView>>,
    /// The record itself, for the actions offered on it.
    pub record: Record,
}

/// What saving a form did.
pub(crate) enum Saved {
    /// Written: the record's key, as an address writes it, and a record created for a picker,
    /// as that picker offers it.
    Done(String, Option<Offered>),
    /// The input broke the input struct's rules; nothing was written.
    Invalid(InvalidInput),
    /// There is no record with that key.
    Missing,
    /// Created from a related list that then didn't hold it: nothing was written. The column
    /// that tied it to the list's record.
    Outside(&'static str),
}

/// The parts of an address right under the panel's path that are the panel's own pages, which no
/// resource's `SLUG` may take.
pub(crate) const RESERVED: [&str; 10] = [
    "login",
    "logout",
    "language",
    "theme",
    "density",
    "markdown",
    "components",
    "columns",
    "pick",
    "related",
];

/// Every resource of the application, by slug.
///
/// # Panics
///
/// When two resources have the same slug, or a slug is one of the panel's own pages or isn't
/// lower-case letters, digits, `-` and `_`.
pub(crate) fn all() -> BTreeMap<String, Arc<dyn AnyResource>> {
    let mut resources = BTreeMap::new();
    for registration in inventory::iter::<Registration> {
        let resource = (registration.build)();
        let slug = resource.info().slug.clone();
        assert!(
            !slug.is_empty()
                && slug
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_'),
            "Navis: the resource `{}` has the address `{slug}`; a `SLUG` is lower-case letters, digits, `-` and `_`",
            resource.info().plural
        );
        assert!(
            !RESERVED.contains(&slug.as_str()),
            "Navis: the resource `{}` has the address `{slug}`, which is the panel's own page; give it another `SLUG`",
            resource.info().plural
        );
        assert!(
            resources.insert(slug.clone(), resource).is_none(),
            "Navis: two resources have the address `{slug}`; give one of them another `SLUG`"
        );
    }
    resources
}

/// The resource of the model of type `model`: none when no resource shows it, an error naming
/// them when more than one does, as a relation to the model can't tell which to use.
pub(crate) fn of_model(
    resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    model: TypeId,
) -> Result<Option<&Arc<dyn AnyResource>>, String> {
    let found = only(resources.values().map(|resource| resource.info()), |info| {
        info.model == model
    })?;
    Ok(found.and_then(|info| resources.get(&info.slug)))
}

/// The resource of the model a polymorphic relation's type column names `morph`, such as
/// `post`: none when no resource shows such a model, an error when more than one does.
#[expect(dead_code, reason = "relations look resources up by morph name")]
pub(crate) fn of_morph<'a>(
    resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    morph: &str,
) -> Result<Option<&'a Arc<dyn AnyResource>>, String> {
    let found = only(resources.values().map(|resource| resource.info()), |info| {
        info.morph == morph
    })?;
    Ok(found.and_then(|info| resources.get(&info.slug)))
}

/// The one resource `wanted` picks: none, or an error naming them when it picks several.
fn only<'a>(infos: impl Iterator<Item = &'a Info>, wanted: impl Fn(&Info) -> bool) -> Result<Option<&'a Info>, String> {
    let found: Vec<&Info> = infos.filter(|info| wanted(info)).collect();
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        many => Err(format!(
            "`{}` is shown by more than one resource ({}), so a relation to it can't tell which to use",
            many[0].model_name,
            many.iter()
                .map(|info| format!("`{}`", info.plural))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// One resource with its definitions, built once.
struct Handle<R: Queries + Access + Writes + Relating> {
    info: Info,
    table: Table<R::Model>,
    /// The form, when the resource names an input struct: for a new record and for a record,
    /// each field shown in the forms of the input structs that have it.
    form: Option<Form<R::Model>>,
    /// Whether the resource creates records, and whether it edits them: whether it has an
    /// input struct for each.
    creates: bool,
    edits: bool,
    /// The actions on a record and on the selected records, with delete.
    actions: Actions<R::Model>,
    /// What the first row seen told about the columns.
    facts: OnceLock<Facts>,
    /// The relations the attribute names.
    relations: Vec<RelationSpec>,
    /// The related lists under a record's form.
    lists: Vec<ListSpec>,
    /// How the lists show when there are several, when the resource says.
    related_layout: Option<crate::relation::RelatedLayout>,
    /// Where the record's page opens, when the resource says.
    view_place: Option<Place>,
    /// Where the labels of the page's values sit, unless a value says.
    view_labels: crate::record_view::LabelPosition,
    /// How the page shows its values, when the resource says.
    view_style: Option<crate::record_view::ViewStyle>,
    /// What the page does with empty values, when the resource says.
    view_empty: Option<crate::record_view::Empty>,
    /// What the record's page shows, when the resource or its form says: the page's columns
    /// and its values, and the table that reads them. Without it the page shows the table's
    /// columns.
    view_layout: Option<ViewLayout<R::Model>>,
    /// The resource's blocks on its screens.
    screens: crate::Screens<R::Model>,
}

/// A record page's columns and values, and the table that reads them.
type ViewLayout<M> = (Option<form::Columns>, Vec<EntrySpec>, Table<M>);

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    fn new() -> Self {
        let name = short_name(std::any::type_name::<R>());
        let slug = R::SLUG.map_or_else(|| words(name).to_lowercase().replace(' ', "-"), str::to_owned);
        let relations = R::declared();
        let (created, edited) = (R::fields(), R::update_fields());
        let (creates, edits) = (created.is_some(), edited.is_some());
        let (fields, apart) = joined(created, edited);
        let choices: Vec<(&str, Vec<&'static str>)> = fields
            .iter()
            .flatten()
            .filter_map(|field| match &field.kind {
                form::probe::FieldKind::Choice(values) => Some((field.name, values.clone())),
                _ => None,
            })
            .collect();
        let table = R::table(Table::generated(relations.clone()))
            .checked()
            .mark_choices(&choices);
        let form = fields.map(|fields| checked_form::<R>(fields, apart, &relations).borrow_marks(table.columns()));
        let shelves = form.as_ref().map(|form| form.shelves(&slug)).unwrap_or_default();
        let actions = checked_actions::<R>(R::actions(Actions::new()), &shelves);
        // A resource's one input gives it both forms; it may go without either.
        let (creates, edits) = (creates && actions.create, edits && actions.edit);
        if let Some(form) = &form {
            check_unsent::<R>(form, creates, edits);
        }
        check_replicate::<R>(&actions, creates);
        let named = R::relations(Relations::generated(relations.clone()));
        let related_layout = named.layout_asked();
        let lists = named.lists();
        let view = R::view(RecordView::generated(relations.clone()));
        let view_layout = view
            .named()
            .or_else(|| form.as_ref().map(Form::entries))
            .map(|(columns, entries)| {
                let names: Vec<&'static str> = entries.iter().map(|entry| entry.name).collect();
                let table = R::table(Table::generated(relations.clone()))
                    .checked()
                    .mark_choices(&choices)
                    .for_record(&names)
                    .money_as(&form.as_ref().map(Form::money_fields).unwrap_or_default());
                (columns, entries, view.dress(table))
            });
        Self {
            info: Info {
                slug,
                label: R::LABEL.map_or_else(|| words(<R::Model as Model>::META.name), str::to_owned),
                plural: R::PLURAL_LABEL.map_or_else(|| words(name), str::to_owned),
                icon: R::ICON,
                group: R::GROUP,
                in_menu: R::IN_MENU,
                resource: TypeId::of::<R>(),
                model: TypeId::of::<R::Model>(),
                model_name: <R::Model as Model>::META.name,
                morph: <R::Model as Model>::META.morph,
            },
            table,
            form,
            creates,
            edits,
            actions,
            facts: OnceLock::new(),
            relations,
            lists,
            related_layout,
            view_place: view.place(),
            view_labels: view.label_default(),
            view_style: view.style_asked(),
            view_empty: view.empty_asked(),
            view_layout,
            screens: R::screens(crate::Screens::default()),
        }
    }

    /// The related lists under `record`: each the relation's own query, and, when the list
    /// creates records, what ties a new one to `record`.
    fn bases(&self, record: &R::Model, resources: &BTreeMap<String, Arc<dyn AnyResource>>) -> Vec<ListBase> {
        let title = R::title(record);
        self.lists
            .iter()
            .filter_map(|list| {
                let relation = self.relations.iter().find(|relation| relation.name == list.relation)?;
                let query = relation.query.as_ref()?.downcast_ref::<RelatedQuery<R::Model>>()?;
                let tie = crate::relation::tie(resources, &self.info, relation);
                let fill = tie
                    .filter(|(child, foreign_key, _)| list.create && child.has_form() && child.has_field(foreign_key))
                    .map(|(_, foreign_key, owner)| Fill {
                        foreign_key,
                        value: value_of(record, owner.map(|owner| owner.name)),
                    });
                let links = relation
                    .links
                    .as_ref()
                    .and_then(|links| links.downcast_ref::<Linking<R::Model>>())
                    .map(|links| bound_links(links, record));
                Some(ListBase {
                    list: list.clone(),
                    title: title.clone(),
                    query: query(record),
                    left_out: tie
                        .map(|(_, foreign_key, _)| foreign_key)
                        .or_else(|| crate::relation::many_back(resources, &self.info, relation)),
                    fill,
                    links,
                })
            })
            .collect()
    }

    /// The table of the records of `base`, the records the user sees among them, at `state`;
    /// see [`AnyResource::related_list`]. The resource's own table is the same with all of them
    /// and nothing left out.
    async fn table_of(
        &self,
        request: &Request,
        base: Builder<R::Model>,
        left_out: Option<&'static str>,
        limits: Limits,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<TableView> {
        let shape = Shape::new(&self.table, self.facts().await?).without(left_out);
        let state = &seen_filters(&shape, shape.clean(state), cx);
        let parent = (&self.info, self.relations.as_slice());
        let related = relation_query::<R::Model>(request, &shape, state, parent, true, cx).await?;
        let scoped = R::scoped_from(request, base).await?;
        let page = if limits.one {
            list::first(scoped, &shape, state, related).await?
        } else {
            list::load(scoped, &shape, state, related, cx).await?
        };
        // A card's record has no actions: only whether it may be changed is asked.
        let allowed = |spec: &&Spec<R::Model>| !limits.one && (limits.delete || !deletes(spec));
        let mut rights = Vec::with_capacity(page.rows.len());
        let mut bulk = vec![false; self.actions.bulk.len()];
        for row in &page.rows {
            let title = R::title(row);
            let mut actions = Vec::new();
            for spec in self.actions.row.iter().filter(allowed) {
                if self.may_run(request, spec, row).await? {
                    actions.push(self.button(Kind::Row, spec, Some(&title), cx));
                }
            }
            let mut selectable = false;
            for (at, spec) in self.actions.bulk.iter().enumerate() {
                if allowed(&spec) && self.may_run(request, spec, row).await? {
                    bulk[at] = true;
                    selectable = true;
                }
            }
            rights.push(RowRights {
                edit: limits.edit && self.edits && policy_allows::<R>(request, Operation::Update(row)).await?,
                view: self.actions.view && policy_allows::<R>(request, Operation::View(row)).await?,
                title,
                actions,
                selectable,
            });
        }
        let bulk: Vec<ActionButton> = self
            .actions
            .bulk
            .iter()
            .zip(bulk)
            .filter(|(_, offered)| *offered)
            .map(|(spec, _)| self.button(Kind::Bulk, spec, None, cx))
            .collect();
        let many = many_values(&shape, &page.rows, cx);
        let titles = page_titles(request, &shape, &page.rows, &many, cx).await?;
        let filters = if limits.one {
            HashMap::new()
        } else {
            relation_filters(request, &shape, state, &self.info.slug, cx).await?
        };
        let related = list::PageRelated { titles, many, filters };
        Ok(list::view(&shape, &page, &rights, &bulk, &related, state, cx))
    }

    /// The action of this kind at `slug`.
    fn spec(&self, kind: Kind, slug: &str) -> Option<&Spec<R::Model>> {
        let specs = match kind {
            Kind::Row => &self.actions.row,
            Kind::Bulk => &self.actions.bulk,
        };
        specs.iter().find(|spec| spec.slug() == slug)
    }

    /// Whether the user of `request` may run `spec` on `record`: its `allowed` and the policy
    /// allow it.
    async fn may_run(&self, request: &Request, spec: &Spec<R::Model>, record: &R::Model) -> laravel::Result<bool> {
        if !spec.allows(request, record)? {
            return Ok(false);
        }
        match &spec.gate {
            Gate::Permission(Permission::Update) => policy_allows::<R>(request, Operation::Update(record)).await,
            Gate::Permission(Permission::Delete) => policy_allows::<R>(request, Operation::Delete(record)).await,
            // A copy is a new record, made by someone who sees the record it copies.
            Gate::Replicate => Ok(self.creates
                && policy_allows::<R>(request, Operation::Create).await?
                && policy_allows::<R>(request, Operation::View(record)).await?),
            Gate::Policy(asks) => {
                // The action's own policy method, one per action.
                let question = format!("{:p}", Arc::as_ptr(asks).cast::<()>());
                crate::answers::answer(request, &question, list::key_of(record), asks(request, record)).await
            }
        }
    }

    /// Whether the user of `request` may run a form's field action, for `record` or, without
    /// one, in the form for a new record: where the policy's `create` allows it and, when the
    /// action names a policy, its `policy_for_new` too. An action allowed by a policy about a
    /// record, with nothing to ask without one, is not allowed there.
    async fn may_run_in_form(
        &self,
        request: &Request,
        spec: &Spec<R::Model>,
        record: Option<&R::Model>,
    ) -> laravel::Result<bool> {
        if let Some(record) = record {
            return self.may_run(request, spec, record).await;
        }
        let own = match (&spec.gate, &spec.gate_new) {
            (Gate::Permission(Permission::Delete) | Gate::Replicate, _) | (Gate::Policy(_), None) => return Ok(false),
            (_, Some(asks)) => Some(asks),
            (Gate::Permission(_), None) => None,
        };
        if !policy_allows::<R>(request, Operation::Create).await? {
            return Ok(false);
        }
        match own {
            Some(asks) => asks(request).await,
            None => Ok(true),
        }
    }

    /// The buttons of the fields' actions the user may run, put in their fields.
    async fn affix_buttons(
        &self,
        request: &Request,
        form: &Form<R::Model>,
        record: Option<&R::Model>,
        sections: &mut [SectionView],
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let title = record.map_or_else(|| self.info.new_title(reader.i18n, reader.lang), R::title);
        // The question names the record as a row's does: `:title`, `:label` and `:plural`.
        let args = [
            ("title", title),
            ("label", self.info.label(reader.i18n, reader.lang).to_lowercase()),
            ("plural", self.info.plural(reader.i18n, reader.lang).to_lowercase()),
        ];
        for affix in form.affixes() {
            let spec = &affix.spec;
            if !self.may_run_in_form(request, spec, record).await? {
                continue;
            }
            let view = form::AffixView {
                slug: spec.slug(),
                label: reader.i18n.get(reader.lang, &spec.label, &[]),
                icon: spec.icon,
                confirm: spec
                    .confirm
                    .as_deref()
                    .map(|question| reader.i18n.get(reader.lang, question, &args)),
                explain: spec
                    .explain
                    .as_deref()
                    .filter(|_| spec.confirm.is_some())
                    .map(|text| reader.i18n.get(reader.lang, text, &[])),
                color: spec.color.as_str(),
            };
            let field = sections
                .iter_mut()
                .flat_map(|section| section.fields.iter_mut())
                .find(|field| field.name == affix.field);
            if let Some(field) = field {
                if affix.prefix {
                    field.prefix_action = Some(view);
                } else {
                    field.suffix_action = Some(view);
                }
            }
        }
        Ok(())
    }

    /// The records with these keys that exist, each once, as (key, record), in the order of
    /// `keys`, read with one query, and how many of the keys name no record: one that isn't a key,
    /// or a record already gone.
    async fn records(&self, request: &Request, keys: &[String]) -> laravel::Result<(Vec<(String, R::Model)>, u64)> {
        let mut parsed: Vec<<R::Model as Model>::Key> = Vec::new();
        let mut gone = 0_u64;
        for text in keys {
            match R::parse_key(text) {
                Some(key) if !parsed.contains(&key) => parsed.push(key),
                Some(_) => {}
                None => gone += 1,
            }
        }
        if parsed.is_empty() {
            return Ok((Vec::new(), gone));
        }
        let asked = parsed.len();
        let key = <R::Model as Model>::META.key.name();
        let found = R::scoped(request)
            .await?
            .filter(laravel::db::col(key).is_in(parsed))
            .get()
            .await?;
        gone += (asked - found.len().min(asked)) as u64;
        let mut records: Vec<(String, R::Model)> = found
            .into_iter()
            .map(|record| (list::key_of(&record), record))
            .collect();
        records.sort_by_key(|(key, _)| keys.iter().position(|sent| sent == key).unwrap_or(usize::MAX));
        Ok((records, gone))
    }

    /// The button of `spec` for `record` (none for a bulk action), in `cx`'s language.
    fn button(&self, kind: Kind, spec: &Spec<R::Model>, title: Option<&str>, cx: &ViewContext<'_>) -> ActionButton {
        let mut args = vec![
            ("label", self.info.label(cx.i18n, cx.lang).to_lowercase()),
            ("plural", self.info.plural(cx.i18n, cx.lang).to_lowercase()),
        ];
        if let Some(title) = title {
            args.push(("title", title.to_owned()));
        }
        ActionButton {
            url: format!("{}/{}/{}", cx.url, kind.path(), spec.slug()),
            label: cx.i18n.get(cx.lang, &spec.label, &[]),
            icon: spec.icon,
            color: spec.color.as_str(),
            // A bulk action's `:count` is the number selected, which the script fills in.
            confirm: spec
                .confirm
                .as_deref()
                .filter(|_| spec.form.is_none())
                .map(|question| cx.i18n.get(cx.lang, question, &args)),
            explain: spec
                .explain
                .as_deref()
                .filter(|_| spec.confirm.is_some() && spec.form.is_none())
                .map(|text| cx.i18n.get(cx.lang, text, &[])),
            asks: spec.form.is_some(),
            shown: spec.shown.map(crate::action::Shown::as_str),
            delete: is_delete(spec),
        }
    }

    /// The record with this key when the user may change it: `None` when there is no such record
    /// or no form, a 403 when the policy refuses.
    async fn editable(&self, request: &Request, key: &str) -> laravel::Result<Option<R::Model>> {
        if !self.edits {
            return Ok(None);
        }
        let Some(record) = self.find(request, key).await? else {
            return Ok(None);
        };
        if !policy_allows::<R>(request, Operation::Update(&record)).await? {
            return Err(laravel::abort(403));
        }
        Ok(Some(record))
    }

    /// The record with this key among those the user of `request` sees; `None` when there is
    /// none, or it isn't theirs to see.
    async fn find(&self, request: &Request, key: &str) -> laravel::Result<Option<R::Model>> {
        let Some(key) = R::parse_key(key) else {
            return Ok(None);
        };
        let name = <R::Model as Model>::META.key.name();
        R::scoped(request)
            .await?
            .filter(laravel::db::col(name).eq(key))
            .first()
            .await
    }

    /// The records a picker offers: those the user of `request` sees, narrowed as the field
    /// asks.
    async fn offered(&self, request: &Request, picker: &form::Picker) -> laravel::Result<Builder<R::Model>> {
        let query = R::scoped(request).await?;
        Ok(
            match picker.narrowing.as_ref().and_then(form::Narrowing::of::<R::Model>) {
                Some(narrow) => narrow(query),
                None => query,
            },
        )
    }

    /// The records of `query` whose value in `owner` (the key by default) is one of `values`, as
    /// an address writes them; a value that can't be one of the column's matches none.
    fn among(&self, query: Builder<R::Model>, owner: Option<Owner>, values: &[String]) -> Builder<R::Model> {
        let conditions: Vec<laravel::db::Condition> = match owner {
            Some(owner) => {
                let typed: Vec<_> = values.iter().filter_map(|value| (owner.value)(value)).collect();
                if typed.is_empty() {
                    Vec::new()
                } else {
                    vec![laravel::db::col(owner.name).is_in(typed)]
                }
            }
            None => {
                let name = <R::Model as Model>::META.key.name();
                let keys: Vec<_> = values.iter().filter_map(|value| R::parse_key(value)).collect();
                if keys.is_empty() {
                    Vec::new()
                } else {
                    vec![laravel::db::col(name).is_in(keys)]
                }
            }
        };
        // `db::any` of nothing matches no row.
        query.filter(laravel::db::any(conditions))
    }

    /// `query` narrowed to the record whose value in `owner` (the key by default) is `value`;
    /// to none when `value` can't be one of the column's.
    fn with_value(&self, query: Builder<R::Model>, owner: Option<Owner>, value: &str) -> Builder<R::Model> {
        match owner {
            Some(owner) => match (owner.value)(value) {
                Some(typed) => query.filter(laravel::db::col(owner.name).eq(typed)),
                // `db::any` of nothing matches no row.
                None => query.filter(laravel::db::any(Vec::<laravel::db::Condition>::new())),
            },
            None => {
                let name = <R::Model as Model>::META.key.name();
                match R::parse_key(value) {
                    Some(key) => query.filter(laravel::db::col(name).eq(key)),
                    // `db::any` of nothing matches no row.
                    None => query.filter(laravel::db::any(Vec::<laravel::db::Condition>::new())),
                }
            }
        }
    }

    /// The pickers of the form's fields: every record offered when they are few, or the one
    /// picked now; the picked one's title alone when the user doesn't see the related records.
    /// `copy` is the record the form for a new record copies, with the columns it leaves out: a
    /// field of many starts with its links.
    async fn fill_pickers(
        &self,
        request: &Request,
        form: &Form<R::Model>,
        record: Option<&R::Model>,
        copy: Option<(&R::Model, &[&'static str])>,
        sections: &mut [SectionView],
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let key = record.map(list::key_of);
        let key = key.as_deref();
        for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
            let Some(picker) = form.picker(field.name, reader.panel.pickers) else {
                continue;
            };
            let Ok(Some(related)) = of_model(&reader.panel.resources, picker.related) else {
                continue;
            };
            if picker.many {
                let copied = copy
                    .filter(|(_, except)| !except.contains(&field.name))
                    .map(|(source, _)| source);
                self.fill_links(request, &picker, related.as_ref(), (record, copied), field, reader)
                    .await?;
                continue;
            }
            // What was sent: by the form drawn again with what is wrong in it, else as the
            // session keeps it, such as a pick made on the picker's own page; else the record's.
            let sent: Option<String> = match reader.sent {
                Some(sent) => sent.get(field.name).cloned(),
                None => request
                    .session()
                    .ok()
                    .and_then(|session| session.old::<serde_json::Value>(field.name)),
            }
            .and_then(|value| match value {
                serde_json::Value::String(text) => Some(text),
                serde_json::Value::Number(number) => Some(number.to_string()),
                _ => None,
            });
            let current = sent
                .as_deref()
                .or(Some(field.value.as_str()))
                .filter(|value| !value.is_empty());
            let slug = &self.info.slug;
            let pick = reader.panel.url(&format!("/pick/{slug}/{}", field.name));
            let address = match key {
                Some(key) => format!("/{slug}/{}/fields/{}/pick", list::encode_segment(key), field.name),
                None => format!("/{slug}/fields/{}/pick", field.name),
            };
            let mut view = form::PickerView {
                url: match key {
                    Some(key) => format!("{pick}?key={}", list::encode_segment(key)),
                    None => pick,
                },
                choose: reader.panel.url(&address),
                remote: false,
                read_only: None,
                create: None,
                edit: None,
            };
            let sees = reader.visible.contains(&related.info().slug);
            if sees && picker.creatable && related.has_form() && related.may_create(request).await? {
                let info = related.info();
                let form = match key {
                    Some(key) => format!("/{slug}/{}/edit", list::encode_segment(key)),
                    None => format!("/{slug}/create"),
                };
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("pick_for", &reader.panel.url(&form));
                query.append_pair("pick_field", field.name);
                view.create = Some(form::PickCreate {
                    url: reader.panel.url(&format!("/{}/create?{}", info.slug, query.finish())),
                    choose: format!("{}?new=1", view.choose),
                    label: info.create_label(reader.i18n, reader.lang),
                });
            }
            if sees && picker.editable && related.has_form() {
                let info = related.info();
                let form = match key {
                    Some(key) => format!("/{slug}/{}/edit", list::encode_segment(key)),
                    None => format!("/{slug}/create"),
                };
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("pick_for", &reader.panel.url(&form));
                query.append_pair("pick_field", field.name);
                view.edit = Some(form::PickEdit {
                    url: reader
                        .panel
                        .url(&format!("/{}/{{key}}/edit?{}", info.slug, query.finish())),
                    choose: format!("{}?edit=1", view.choose),
                    label: info.edit_label(reader.i18n, reader.lang),
                    key: None,
                });
            }
            if sees {
                let offering = related.offer(request, &picker, current).await?;
                if let Some(edit) = &mut view.edit {
                    edit.key = offering.current.as_ref().and_then(|record| record.edit.clone());
                }
                match offering.all {
                    Some(all) => field.options = all.into_iter().map(choice).collect(),
                    None => {
                        view.remote = true;
                        field.options = offering.current.into_iter().map(choice).collect();
                    }
                }
            } else {
                // Shown, not chosen: only the record's own pick, never one the request names,
                // which would tell the title of any record; what the user may not see is "Hidden".
                let stored = Some(field.value.as_str()).filter(|value| !value.is_empty());
                let title = match stored {
                    Some(value) => related
                        .offer(request, &picker, Some(value))
                        .await?
                        .current
                        .map(|record| record.title),
                    None => None,
                };
                view.read_only = Some(title.unwrap_or_else(|| {
                    if stored.is_some() {
                        reader.i18n.get(reader.lang, "Hidden", &[])
                    } else {
                        "—".to_owned()
                    }
                }));
            }
            field.control = "picker";
            field.searchable = field.searchable || view.remote || field.options.len() > form::SEARCH_ABOVE;
            field.picker = Some(view);
        }
        Ok(())
    }

    /// The field of a many-to-many in `sync(..)`: the records picked, which are those sent, else
    /// those `record` links to now, among all the records offered when they are few (a count
    /// and a query), else among those picked alone, the rest asked for as the user types. Who
    /// doesn't see the related records gets their titles as text. In the form for a new record,
    /// `copied` is the record it copies, whose links it starts with for a user who sees them.
    async fn fill_links(
        &self,
        request: &Request,
        picker: &form::Picker,
        related: &dyn AnyResource,
        (record, copied): (Option<&R::Model>, Option<&R::Model>),
        field: &mut form::FieldView,
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let linker = self
            .relations
            .iter()
            .find(|relation| relation.name == field.name)
            .and_then(|relation| relation.linker.as_ref())
            .and_then(|linker| linker.downcast_ref::<Linker<R::Model>>());
        // The links the field shows: those to the records it offers, or, to a user who doesn't
        // see the related records, every one they may know of. The others stay on save.
        let sees = reader.visible.contains(&related.info().slug);
        let linked_from = record.or(copied.filter(|_| sees));
        let linked = match (linked_from, linker) {
            (Some(record), Some(linker)) => {
                let shown = if sees {
                    related.keeps_offered(request, picker).await?
                } else {
                    related.keeps(request, None).await?
                };
                (linker.linked)(record, shown).await?
            }
            _ => Vec::new(),
        };
        let slug = &self.info.slug;
        let key = record.map(list::key_of);
        let pick = reader.panel.url(&format!("/pick/{slug}/{}", field.name));
        let address = match &key {
            Some(key) => format!("/{slug}/{}/fields/{}/pick", list::encode_segment(key), field.name),
            None => format!("/{slug}/fields/{}/pick", field.name),
        };
        let mut view = form::PickerView {
            url: match &key {
                Some(key) => format!("{pick}?key={}", list::encode_segment(key)),
                None => pick,
            },
            choose: reader.panel.url(&address),
            remote: false,
            read_only: None,
            create: None,
            edit: None,
        };
        field.control = "choices";
        if !sees {
            let titles: Vec<String> = related
                .picked_records(request, None, &linked)
                .await?
                .into_iter()
                .map(|record| record.title)
                .collect();
            view.read_only = Some(if titles.is_empty() {
                "—".to_owned()
            } else {
                titles.join(", ")
            });
            field.picker = Some(view);
            return Ok(());
        }
        // What was sent: by the form drawn again with what is wrong in it, else as the session
        // keeps it, such as a pick made on the picker's own page; else the record's links.
        let sent = match reader.sent {
            Some(sent) => sent.get(field.name).cloned(),
            None => request
                .session()
                .ok()
                .and_then(|session| session.old::<serde_json::Value>(field.name)),
        };
        let picked: Vec<String> = match sent {
            Some(serde_json::Value::Array(values)) => values.iter().filter_map(text_of).collect(),
            Some(value) => text_of(&value).into_iter().collect(),
            None => linked,
        };
        match related.offer(request, picker, None).await?.all {
            Some(all) => field.options = all.into_iter().map(choice).collect(),
            None => {
                view.remote = true;
                field.options = related
                    .picked_records(request, None, &picked)
                    .await?
                    .into_iter()
                    .map(choice)
                    .collect();
            }
        }
        field.items = serde_json::Value::from(picked);
        field.searchable = field.searchable || view.remote || field.options.len() > form::SEARCH_ABOVE;
        field.picker = Some(view);
        Ok(())
    }

    /// A record as a picker offers it: the user may change it when the picker changes records,
    /// the resource has a form, and its policy agrees.
    async fn offered_record(
        &self,
        request: &Request,
        record: &R::Model,
        owner: Option<&str>,
        title: Option<&form::Titling>,
        editable: bool,
    ) -> laravel::Result<Offered> {
        let mut offered = offered::<R>(record, owner, title);
        if editable && self.edits && policy_allows::<R>(request, Operation::Update(record)).await? {
            offered.edit = Some(list::key_of(record));
        }
        Ok(offered)
    }

    /// A record as `picker` offers it.
    async fn offered_as(
        &self,
        request: &Request,
        record: &R::Model,
        picker: &form::Picker,
    ) -> laravel::Result<Offered> {
        let owner = picker.owner.map(|owner| owner.name);
        self.offered_record(request, record, owner, picker.title.as_ref(), picker.editable)
            .await
    }

    /// Links `record` to the records the form's input picked for each relation in `sync(..)`,
    /// `sent` by the input struct. Links to records the user doesn't see stay; a `fresh` record
    /// has none. Who doesn't see the related resource changes none of its links.
    async fn write_links(
        &self,
        request: &Request,
        record: &R::Model,
        sent: Vec<(&'static str, Vec<String>)>,
        seen: Seen<'_>,
        fresh: bool,
    ) -> laravel::Result<()> {
        for (name, mut keys) in sent {
            let Some(relation) = self.relations.iter().find(|relation| relation.name == name) else {
                continue;
            };
            let Some(linker) = relation
                .linker
                .as_ref()
                .and_then(|linker| linker.downcast_ref::<Linker<R::Model>>())
            else {
                continue;
            };
            let Related::Model { model, .. } = relation.related else {
                continue;
            };
            let Ok(Some(related)) = of_model(seen.resources, model) else {
                continue;
            };
            if !seen.visible.contains(&related.info().slug) {
                continue;
            }
            if !fresh {
                // The links the field doesn't offer stay: to records outside the user's scope or
                // the field's `.options(..)`.
                let kept = match self
                    .form
                    .as_ref()
                    .and_then(|form| form.picker(name, Default::default()))
                {
                    Some(picker) => !related.keeps_offered(request, &picker).await?,
                    None => !related.keeps(request, None).await?,
                };
                keys.extend((linker.linked)(record, kept).await?);
            }
            (linker.sync)(record, keys).await?;
        }
        Ok(())
    }

    /// Whether `query`, a relation's own query of the model, holds `record`. One query.
    async fn holds(&self, query: Builder<R::Model>, record: &R::Model) -> laravel::Result<bool> {
        let meta = <R::Model as Model>::META;
        let Some(key) = R::parse_key(&list::key_of(record)) else {
            return Ok(false);
        };
        // Named with its table, as the relation's query may join another.
        let key_column = format!("{}.{}", meta.table, meta.key.name());
        query.filter(laravel::db::col(key_column).eq(key)).exists().await
    }

    /// What saving `record` did: for another form's picker, the record as it offers it.
    async fn saved_for(
        &self,
        request: &Request,
        record: &R::Model,
        picking: Option<&form::Picker>,
    ) -> laravel::Result<Saved> {
        let picked = match picking {
            Some(picker) => Some(self.offered_as(request, record, picker).await?),
            None => None,
        };
        Ok(Saved::Done(list::key_of(record), picked))
    }

    /// The file fields of the form for a record, when `editing`, or for a new record, for one
    /// request.
    fn uploads(&self, removed: Removed, editing: bool) -> Uploads {
        let Some(form) = &self.form else {
            return Uploads::new(Vec::new(), removed.fields, removed.files);
        };
        Uploads::new(form.shelves(&self.info.slug), removed.fields, removed.files).without(form.unsent(editing))
    }

    /// The files the fields hold now, with where they can be opened.
    async fn stored_files(&self, form: &Form<R::Model>, fields: impl Iterator<Item = &mut form::FieldView>) {
        let shelves = form.shelves(&self.info.slug);
        for field in fields {
            let Some(shelf) = shelves.iter().find(|shelf| shelf.field == field.name) else {
                continue;
            };
            if field.control == "files" {
                for path in stored_paths(Some(cell::Scalar::Json(field.items.clone()))) {
                    field.files.push(FileView::of(&path, &shelf.disk).await);
                }
            } else if !field.value.is_empty() {
                field.file = Some(FileView::of(&field.value, &shelf.disk).await);
            }
        }
    }

    /// The record with this key on its own page: read once, with what its columns of
    /// relations show, its values laid out as the resource, its form or its table says. `None`
    /// when there is no such record among those the user sees, or no such page; a 403 when the
    /// policy doesn't let the user read it.
    async fn record_page(
        &self,
        request: &Request,
        key: &str,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Option<RecordPage>> {
        if !self.actions.view {
            return Ok(None);
        }
        let Some(parsed) = R::parse_key(key) else {
            return Ok(None);
        };
        let table = self.view_layout.as_ref().map_or(&self.table, |(_, _, table)| table);
        let shape = Shape::new(table, self.facts().await?);
        let state = ListState::default();
        let parent = (&self.info, self.relations.as_slice());
        let related = relation_query::<R::Model>(request, &shape, &state, parent, true, cx).await?;
        let name = <R::Model as Model>::META.key.name();
        let base = R::scoped(request).await?.filter(laravel::db::col(name).eq(parsed));
        let page = list::first(base, &shape, &state, related).await?;
        let Some(record) = page.rows.first() else {
            return Ok(None);
        };
        if !policy_allows::<R>(request, Operation::View(record)).await? {
            return Err(laravel::abort(403));
        }
        let title = R::title(record);
        let editable = self.edits && policy_allows::<R>(request, Operation::Update(record)).await?;
        let deletable = self.actions.delete && policy_allows::<R>(request, Operation::Delete(record)).await?;
        let lists = self.bases(record, &cx.panel.resources);

        // The edit form, every control disabled, in place of the values, when asked for.
        let style = self.view_style.unwrap_or(cx.panel.view_style);
        if style == crate::record_view::ViewStyle::DisabledForm
            && let Some(form) = &self.form
        {
            let reader = Reader {
                i18n: cx.i18n,
                lang: cx.lang,
                zone: cx.zone,
                panel: cx.panel,
                visible: cx.visible,
                sent: None,
            };
            let mut sections = form::view(form, Some(record), &reader.names(), cx.zone);
            self.fill_pickers(request, form, Some(record), None, &mut sections, reader)
                .await?;
            self.stored_files(form, sections.iter_mut().flat_map(|section| section.fields.iter_mut()))
                .await;
            return Ok(Some(RecordPage {
                title,
                sections: Vec::new(),
                editable,
                deletable,
                lists,
                form: Some(sections),
                record: Box::new(record.clone()),
            }));
        }

        let many = many_values(&shape, &page.rows, cx);
        let titles = page_titles(request, &shape, &page.rows, &many, cx).await?;
        let rights = [RowRights {
            title: title.clone(),
            edit: false,
            view: false,
            actions: Vec::new(),
            selectable: false,
        }];
        let related = list::PageRelated {
            titles,
            many,
            filters: HashMap::new(),
        };
        let shown = list::view(&shape, &page, &rights, &[], &related, &state, cx);
        let mut cells: HashMap<String, cell::Cell> = shown
            .rows
            .into_iter()
            .next()
            .map(|row| row.cells.into_iter().map(|cell| (cell.name.clone(), cell)).collect())
            .unwrap_or_default();
        let names = cx.names();
        let hide_empty = self.view_empty.unwrap_or(cx.panel.view_empty) == crate::record_view::Empty::Hide;

        let Some((columns, entries, _)) = &self.view_layout else {
            // Without a layout: the table's columns, under their headings.
            let entries = shown
                .columns
                .iter()
                .filter_map(|header| {
                    let cell = cells.remove(&header.name)?;
                    (!(cell.empty && hide_empty))
                        .then(|| crate::record_view::cell_entry(header.label.clone(), "1", cell))
                })
                .collect();
            return Ok(Some(RecordPage {
                title,
                sections: vec![EntrySection {
                    heading: None,
                    description: None,
                    columns: None,
                    collapsible: false,
                    collapsed: false,
                    aside: false,
                    entries,
                }],
                editable,
                deletable,
                lists,
                form: None,
                record: Box::new(record.clone()),
            }));
        };

        // What the form shows of the record, for the fields drawn as their kind asks.
        let mut fields: HashMap<&'static str, form::FieldView> = HashMap::new();
        if let Some(form) = &self.form {
            let mut sections = form::view(form, Some(record), &names, cx.zone);
            self.stored_files(form, sections.iter_mut().flat_map(|section| section.fields.iter_mut()))
                .await;
            fields.extend(
                sections
                    .into_iter()
                    .flat_map(|section| section.fields)
                    .map(|field| (field.name, field)),
            );
        }
        let form_columns = columns.map(form::Columns::count);
        let mut sections = vec![EntrySection {
            heading: None,
            description: None,
            columns: form_columns,
            collapsible: false,
            collapsed: false,
            aside: false,
            entries: Vec::new(),
        }];
        for entry in entries {
            if let Some(section) = &entry.section {
                sections.push(EntrySection {
                    heading: Some(names.text(&section.heading)),
                    description: section.description.as_deref().map(|text| names.text(text)),
                    columns: section.columns.map(form::Columns::count).or(form_columns),
                    collapsible: section.collapsible,
                    collapsed: section.collapsed,
                    aside: section.aside,
                    entries: Vec::new(),
                });
            }
            let label = names.field(entry.name, entry.label.as_deref());
            let span = crate::record_view::span_of(entry.span, entry.wide);
            let field = fields.remove(entry.name);
            // A password never shows; a field the form shows only on a condition, only then.
            if let Some(field) = &field {
                let hidden = field
                    .when
                    .as_ref()
                    .is_some_and(|when| !when.values.contains(&when.current));
                if field.control == "password" || hidden {
                    continue;
                }
            }
            // A many-to-many the form links shows its records, as a table's column of them does.
            let linked = self
                .form
                .as_ref()
                .is_some_and(|form| form.link_fields().contains(&entry.name));
            let shown = match field {
                Some(field) if !linked && crate::record_view::FIELD_KINDS.contains(&field.control) => {
                    Some(crate::record_view::field_entry(entry.name, label, span, field))
                }
                _ => shape
                    .columns()
                    .into_iter()
                    .find(|column| column.shows(entry.name))
                    .and_then(|column| cells.remove(column.name.as_ref()))
                    .map(|cell| crate::record_view::cell_entry(label, span, cell)),
            };
            // A value with a placeholder of its own shows it, unless it says otherwise.
            let hide = match entry.empty {
                Some(empty) => empty == crate::record_view::Empty::Hide,
                None => hide_empty && entry.placeholder.is_none(),
            };
            if shown.as_ref().is_some_and(|shown| shown.empty && hide) {
                continue;
            }
            if let (Some(shown), Some(section)) = (shown, sections.last_mut()) {
                section.entries.push(shown.dressed(entry, self.view_labels, &names));
            }
        }
        sections.retain(|section| !section.entries.is_empty());
        Ok(Some(RecordPage {
            title,
            sections,
            editable,
            deletable,
            lists,
            form: None,
            record: Box::new(record.clone()),
        }))
    }

    /// What is known about the columns, asking the table for one row the first time.
    async fn facts(&self) -> laravel::Result<Option<&Facts>> {
        if self.facts.get().is_none()
            && let Some(row) = R::query().first().await?
        {
            // Another request may have got here first; either answer is the same.
            let _ = self.facts.set(Facts::learn(&row));
        }
        Ok(self.facts.get())
    }
}

impl<R: Queries + Access + Writes + Relating> AnyResource for Handle<R> {
    fn info(&self) -> &Info {
        &self.info
    }

    fn relations(&self) -> &[RelationSpec] {
        &self.relations
    }

    fn sorted_aggregates(&self) -> Vec<&'static str> {
        self.table.sorted_aggregates()
    }

    fn has_policy(&self) -> bool {
        R::HAS_POLICY
    }

    fn learn_title(&self) -> Boxed<'_, ()> {
        Box::pin(crate::title::learn::<R::Model>())
    }

    fn check_columns(&self, panel: crate::form::Columns) {
        let plural = &self.info.plural;
        if let Some(form) = &self.form {
            form.check_columns(panel, &format!("`{plural}`'s form"));
        }
        for spec in self.actions.row.iter().chain(&self.actions.bulk) {
            if let Some(form) = &spec.form {
                form.check_columns(panel, &format!("the form of `{plural}`'s action “{}”", spec.label));
            }
        }
    }

    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(policy_allows::<R>(request, Operation::ViewAny))
    }

    fn count<'a>(&'a self, request: &'a Request) -> Boxed<'a, u64> {
        Box::pin(async move { R::scoped(request).await?.count().await })
    }

    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let every = Limits {
                edit: true,
                delete: true,
                one: false,
            };
            self.table_of(request, R::query(), None, every, state, cx).await
        })
    }

    fn related_list<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        left_out: Option<&'static str>,
        limits: Limits,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let Ok(base) = base.downcast::<Builder<R::Model>>() else {
                return Err(laravel::Error::msg(format!(
                    "Navis: a related list of `{}` was given another model's records",
                    self.info.plural
                )));
            };
            self.table_of(request, *base, left_out, limits, state, cx).await
        })
    }

    fn lists(&self) -> &[ListSpec] {
        &self.lists
    }

    fn related_layout(&self) -> Option<crate::relation::RelatedLayout> {
        self.related_layout
    }

    fn related_count<'a>(&'a self, request: &'a Request, base: Box<dyn Any + Send>) -> Boxed<'a, u64> {
        Box::pin(async move {
            let Ok(base) = base.downcast::<Builder<R::Model>>() else {
                return Err(laravel::Error::msg(format!(
                    "Navis: a related list of `{}` was given another model's records",
                    self.info.plural
                )));
            };
            R::scoped_from(request, *base).await?.count().await
        })
    }

    fn has_field(&self, name: &str) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| form.names().any(|field| field == name))
    }

    fn lists_of<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> Boxed<'a, Option<(Vec<ListBase>, bool, bool)>> {
        Box::pin(async move {
            if !self.actions.view && self.form.is_none() {
                return Ok(None);
            }
            let Some(record) = self.find(request, key).await? else {
                return Ok(None);
            };
            let viewable = self.actions.view && policy_allows::<R>(request, Operation::View(&record)).await?;
            let editable = self.edits && policy_allows::<R>(request, Operation::Update(&record)).await?;
            if !viewable && !editable {
                return Err(laravel::abort(403));
            }
            Ok(Some((self.bases(&record, resources), viewable, editable)))
        })
    }

    fn choose_columns<'a>(&'a self, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            Ok(Arranged::new(&self.table, shape.columns(), kept).apply(sent))
        })
    }

    fn export<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>> {
        Box::pin(async move {
            if !self.table.export {
                return Ok(None);
            }
            let shape = Shape::new(&self.table, self.facts().await?);
            let state = seen_filters(&shape, shape.clean(state), cx);
            let hidden = cx.i18n.get(cx.lang, "Hidden", &[]);
            let mut related = HashMap::new();
            for column in shape.columns() {
                let (show, many) = match (&column.relation, &column.many) {
                    (Some(relation), _) => (relation.show, None),
                    (None, Some(many)) => {
                        let seen = seen_model(cx, many.related);
                        (None, Some(seen.map(|related| (many.reader(), related.key_field()))))
                    }
                    (None, None) => continue,
                };
                let (group, hidden) = (None, hidden.clone());
                related.insert(
                    column.name.to_string(),
                    export::Related {
                        group,
                        show,
                        hidden,
                        many,
                    },
                );
            }
            let mut lookups = Vec::new();
            for (at, group) in related_groups(&shape, cx).into_iter().enumerate() {
                let shows = shows_of(&group.columns);
                lookups.push(group.resource.titles(request, group.owner, shows).await?);
                for column in group.columns {
                    if let Some(found) = related.get_mut(column.name.as_ref()) {
                        found.group = Some(at);
                    }
                }
            }
            let (headings, columns) = export::columns(&shape, related, cx);
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, &state, parent, false, cx).await?;
            let query = related.loaded(list::query(R::scoped(request).await?, &shape, &state, &related, cx));
            let (name, direction) = shape.order(&state);
            let rows = list::in_chunks(query, (name.to_owned(), direction), related.sort, export::CHUNK);
            let date = cx.zone.to_datetime(cx.now).date();
            let name = format!("{}-{date}.csv", self.info.slug);
            Ok(Some(export::download(name, &headings, columns, lookups, rows)))
        })
    }

    fn has_form(&self) -> bool {
        self.form.is_some()
    }

    fn titles<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: Vec<&'static str>,
    ) -> Boxed<'a, TitleLookup> {
        Box::pin(async move {
            let query = R::scoped(request).await?;
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            let lookup: TitleLookup = Arc::new(move |values| {
                let query = query.clone();
                let shows = shows.clone();
                Box::pin(async move {
                    let rows = related_rows(query, by, values).await?;
                    Ok(rows
                        .iter()
                        .map(|row| (value_of(row, Some(by)), titled::<R>(row, &shows, false, false)))
                        .collect())
                })
            });
            Ok(lookup)
        })
    }

    fn records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: &'a [&'static str],
        values: Vec<laravel::db::Value<'static>>,
    ) -> Boxed<'a, HashMap<String, Titled>> {
        Box::pin(async move {
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            let rows = related_rows(R::scoped(request).await?, by, values).await?;
            let mut records = HashMap::with_capacity(rows.len());
            for row in &rows {
                // A policy call for each record, no query: the cell leads only where the user may go.
                let edit = self.edits && policy_allows::<R>(request, Operation::Update(row)).await?;
                let view = self.actions.view && policy_allows::<R>(request, Operation::View(row)).await?;
                records.insert(value_of(row, Some(by)), titled::<R>(row, shows, edit, view));
            }
            Ok(records)
        })
    }

    fn look(&self, column: &str) -> Option<Look<'_>> {
        self.table.spec(column).map(ColumnSpec::look)
    }

    fn keeps<'a>(
        &'a self,
        request: &'a Request,
        search: Option<(&'a str, &'a crate::i18n::Names<'a>)>,
    ) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let mut kept = R::scoped(request).await?;
            if let Some((term, names)) = search {
                let shape = Shape::new(&self.table, self.facts().await?);
                // `db::any` of nothing matches no row: nothing is found.
                kept = kept.filter(laravel::db::any(shape.search(term, names)));
            }
            // Named with its table: a many-to-many's query joins another that may have the column.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(kept.select_column(key)))
        })
    }

    fn keeps_picked<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let kept = self.among(R::scoped(request).await?, None, keys).select_column(key);
            // Named with its table, as `keeps` is.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(kept))
        })
    }

    fn keeps_offered<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
    ) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let offered = self.offered(request, picker).await?.select_column(key);
            // Named with its table, as `keeps` is.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(offered))
        })
    }

    fn key_field(&self) -> &'static str {
        let meta = <R::Model as Model>::META;
        meta.columns
            .iter()
            .find(|field| field.name == meta.key.name())
            .map_or(meta.key.name(), |field| field.field)
    }

    fn aggregate_value<'a>(
        &'a self,
        request: &'a Request,
        foreign_key: &'static str,
        function: Function,
        column: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr> {
        Box::pin(async move {
            use laravel::db::{self, col};
            let scoped = R::scoped(request).await?;
            let rows = db::table(db::sub(scoped.clone(), RELATED))
                .filter(col(format!("{RELATED}.{foreign_key}")).eq(col(outer)));
            let value = col(format!("{RELATED}.{column}"));
            let value = match function {
                // A row without related records shows a total of 0, so it sorts as 0: the sum
                // runs over its values and one 0, from any row of the related records (when
                // there are none at all, every row is empty alike).
                Function::Sum => {
                    let values = rows.select([value.alias(SUMMED)]);
                    let zero = db::table(db::sub(scoped, RELATED))
                        .select([db::raw!("0").alias(SUMMED)])
                        .limit(1);
                    return Ok(db::expr(db::union_all([values, zero]).select([col(SUMMED).sum()])));
                }
                Function::Max => value.max(),
                Function::Min => value.min(),
                Function::Avg => value.avg(),
            };
            Ok(db::expr(rows.select([value])))
        })
    }

    fn found<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: Option<&'static str>,
        term: &'a str,
        names: &'a crate::i18n::Names<'a>,
    ) -> Boxed<'a, Builder> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            let conditions = match show {
                Some(column) => shape.search_column(column, term, names),
                None => shape.search(term, names),
            };
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            // `db::any` of nothing matches no row: nothing is found.
            Ok(R::scoped(request)
                .await?
                .filter(laravel::db::any(conditions))
                .select_column(by))
        })
    }

    fn picked<'a>(&'a self, request: &'a Request, owner: Option<Owner>, keys: &'a [String]) -> Boxed<'a, Builder> {
        Box::pin(async move {
            let by = owner.map_or(<R::Model as Model>::META.key.name(), |owner| owner.name);
            Ok(self.among(R::scoped(request).await?, owner, keys).select_column(by))
        })
    }

    fn picked_records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<Owner>,
        keys: &'a [String],
    ) -> Boxed<'a, Vec<Offered>> {
        Box::pin(async move {
            let rows = self.among(R::scoped(request).await?, owner, keys).get().await?;
            let by = owner.map(|owner| owner.name);
            Ok(rows.iter().map(|row| offered::<R>(row, by, None)).collect())
        })
    }

    fn sort_value<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr> {
        Box::pin(async move {
            use laravel::db::{self, col};
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            // Under a name of its own, so a relation to the same table compares the right rows.
            let rows = db::table(db::sub(R::scoped(request).await?, RELATED));
            Ok(db::expr(
                rows.filter(col(format!("{RELATED}.{by}")).eq(col(outer)))
                    .select([col(format!("{RELATED}.{show}"))])
                    .limit(1),
            ))
        })
    }

    fn place(&self, editing: bool) -> Place {
        self.form.as_ref().map_or(Place::Page, |form| form.place(editing))
    }

    fn form_guards(&self) -> (Option<bool>, Option<bool>) {
        self.form.as_ref().map(Form::guards).unwrap_or_default()
    }

    fn after_save(&self, editing: bool) -> Option<form::AfterSave> {
        self.form.as_ref().and_then(|form| form.after_save(editing))
    }

    fn creates_another(&self) -> bool {
        self.form.as_ref().is_some_and(Form::creates_another)
    }

    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(async move { Ok(self.creates && policy_allows::<R>(request, Operation::Create).await?) })
    }

    fn screen<'a>(
        &'a self,
        which: crate::screen::Which,
        seed: ScreenSeed<'a>,
    ) -> Boxed<'a, Option<crate::screen::Placed>> {
        Box::pin(async move {
            let screen = self.screens.of(which);
            if screen.is_empty() {
                return Ok(None);
            }
            let record = seed
                .record
                .and_then(|record| record.downcast_ref::<R::Model>())
                .cloned();
            let placed = screen
                .placed(|| {
                    crate::ScreenContext::new(
                        seed.user.clone(),
                        record.clone(),
                        seed.lang.clone(),
                        seed.query.clone(),
                        (seed.i18n.clone(), seed.zone.clone()),
                    )
                })
                .await?;
            Ok(Some(placed))
        })
    }

    fn badge<'a>(&'a self, seed: ScreenSeed<'a>) -> Boxed<'a, Option<crate::block::Badge>> {
        Box::pin(R::badge(crate::ScreenContext::new(
            seed.user,
            None,
            seed.lang,
            seed.query,
            (seed.i18n, seed.zone),
        )))
    }

    fn record_actions<'a>(
        &'a self,
        request: &'a Request,
        record: &'a Record,
        may_delete: bool,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<ActionButton>> {
        Box::pin(async move {
            let offered = |spec: &&Spec<R::Model>| spec.on_record && !is_delete(spec) && (may_delete || !deletes(spec));
            let Some(record) = record.downcast_ref::<R::Model>() else {
                return Ok(Vec::new());
            };
            let title = R::title(record);
            let mut buttons = Vec::new();
            for spec in self.actions.row.iter().filter(offered) {
                if self.may_run(request, spec, record).await? {
                    buttons.push(self.button(Kind::Row, spec, Some(&title), cx));
                }
            }
            Ok(buttons)
        })
    }

    fn sees<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move { Ok(self.find(request, key).await?.is_some()) })
    }

    fn record_rights<'a>(&'a self, request: &'a Request, record: &'a Record) -> Boxed<'a, (bool, bool)> {
        Box::pin(async move {
            let Some(record) = record.downcast_ref::<R::Model>() else {
                return Ok((false, false));
            };
            let editable = self.edits && policy_allows::<R>(request, Operation::Update(record)).await?;
            let deletable = self.actions.delete && policy_allows::<R>(request, Operation::Delete(record)).await?;
            Ok((editable, deletable))
        })
    }

    fn record_for_page<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Option<(Record, String)>> {
        Box::pin(async move {
            let Some(record) = self.find(request, key).await? else {
                return Ok(None);
            };
            if !policy_allows::<R>(request, Operation::View(&record)).await? {
                return Err(laravel::abort(403));
            }
            let title = R::title(&record);
            Ok(Some((Box::new(record) as Record, title)))
        })
    }

    fn may_update<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            if !self.edits {
                return Ok(false);
            }
            match self.find(request, key).await? {
                Some(record) => policy_allows::<R>(request, Operation::Update(&record)).await,
                None => Ok(false),
            }
        })
    }

    fn may_view_record<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            if !self.actions.view {
                return Ok(false);
            }
            match self.find(request, key).await? {
                Some(record) => policy_allows::<R>(request, Operation::View(&record)).await,
                None => Ok(false),
            }
        })
    }

    fn picker(&self, field: &str, defaults: form::PickerDefaults) -> Option<form::Picker> {
        self.form.as_ref()?.picker(field, defaults)
    }

    fn picker_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::picker_fields).unwrap_or_default()
    }

    fn records_filter(&self, name: &str) -> Option<(TypeId, Option<Owner>)> {
        let filter = self.table.filters.iter().find(|filter| filter.name == name)?;
        if filter.kind != FilterKind::Records {
            return None;
        }
        match filter.relation.as_ref()? {
            FilterRelation::BelongsTo { related, owner, .. } => Some((*related, *owner)),
            FilterRelation::Many { related, .. } => Some((*related, None)),
        }
    }

    fn pick<'a>(&'a self, request: &'a Request, asked: Pick<'a>) -> Boxed<'a, Picked> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            let mut query = R::scoped(request).await?;
            if let Some(narrow) = asked.narrowing.and_then(form::Narrowing::of::<R::Model>) {
                query = narrow(query);
            }
            if !asked.search.is_empty() {
                // `db::any` of nothing matches no row: a table that searches nothing finds nothing.
                query = query.filter(laravel::db::any(shape.search(asked.search, &asked.names)));
            }
            let query = list::ordered(&shape, &ListState::default(), query);
            let offset = asked.page.saturating_sub(1).saturating_mul(PICK_PAGE);
            let mut rows = query.offset(offset).limit(PICK_PAGE + 1).get().await?;
            let more = rows.len() as u64 > PICK_PAGE;
            rows.truncate(PICK_PAGE as usize);
            let mut records = Vec::with_capacity(rows.len());
            for record in &rows {
                records.push(
                    self.offered_record(request, record, asked.owner, asked.title, asked.editable)
                        .await?,
                );
            }
            Ok(Picked { records, more })
        })
    }

    fn offer<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        current: Option<&'a str>,
    ) -> Boxed<'a, Offering> {
        Box::pin(async move {
            let query = self.offered(request, picker).await?;
            if query.clone().count().await? <= PRELOAD {
                let shape = Shape::new(&self.table, self.facts().await?);
                let rows = list::ordered(&shape, &ListState::default(), query).get().await?;
                let mut all = Vec::with_capacity(rows.len());
                for record in &rows {
                    all.push(self.offered_as(request, record, picker).await?);
                }
                return Ok(Offering {
                    current: current
                        .and_then(|value| all.iter().find(|record| record.key == value))
                        .map(|record| Offered {
                            key: record.key.clone(),
                            title: record.title.clone(),
                            edit: record.edit.clone(),
                        }),
                    all: Some(all),
                });
            }
            let current = match current {
                Some(value) => match self.with_value(query, picker.owner, value).first().await? {
                    Some(record) => Some(self.offered_as(request, &record, picker).await?),
                    None => None,
                },
                None => None,
            };
            Ok(Offering { all: None, current })
        })
    }

    fn offers<'a>(&'a self, request: &'a Request, picker: &'a form::Picker, value: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            let offered = self.offered(request, picker).await?;
            Ok(self.with_value(offered, picker.owner, value).count().await? > 0)
        })
    }

    fn offers_all<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, bool> {
        Box::pin(async move {
            let distinct: HashSet<&String> = values.iter().collect();
            let offered = self.offered(request, picker).await?;
            Ok(self.among(offered, None, values).count().await? == distinct.len() as u64)
        })
    }

    fn stored<'a>(&'a self, request: &'a Request, key: &'a str, column: &'a str) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            Ok(self
                .find(request, key)
                .await?
                .map(|record| value_of(&record, Some(column))))
        })
    }

    fn new_form<'a>(&'a self, request: &'a Request, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>> {
        Box::pin(async move {
            let Some(form) = &self.form else {
                return Ok(Vec::new());
            };
            let names = reader.names();
            let start = R::create_values(request).await?;
            let mut sections = form::starting(form, None, start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, None, &mut sections, reader).await?;
            self.fill_pickers(request, form, None, None, &mut sections, reader)
                .await?;
            Ok(sections)
        })
    }

    fn replica_form<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<SectionView>> {
        Box::pin(async move {
            let replicate = self.actions.row.iter().find_map(|spec| match &spec.run {
                Run::Replicate(except) => Some((spec, except)),
                _ => None,
            });
            let (Some(form), Some((spec, except)), true) = (&self.form, replicate, self.creates) else {
                return Err(laravel::abort(404));
            };
            let Some(source) = self.find(request, key).await? else {
                return Err(laravel::abort(404));
            };
            if !self.may_run(request, spec, &source).await? {
                return Err(laravel::abort(403));
            }
            let names = reader.names();
            let start = R::create_values(request).await?;
            let mut sections = form::replica(form, &source, except, start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, None, &mut sections, reader).await?;
            self.fill_pickers(request, form, None, Some((&source, except)), &mut sections, reader)
                .await?;
            Ok(sections)
        })
    }

    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>> {
        Box::pin(async move {
            let (Some(form), Some(record)) = (&self.form, self.editable(request, key).await?) else {
                return Ok(None);
            };
            let names = reader.names();
            let start = R::edit_values(request, &record).await?;
            let mut sections = form::starting(form, Some(&record), start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, Some(&record), &mut sections, reader)
                .await?;
            self.fill_pickers(request, form, Some(&record), None, &mut sections, reader)
                .await?;
            self.stored_files(form, sections.iter_mut().flat_map(|section| section.fields.iter_mut()))
                .await;
            Ok(Some(EditForm {
                title: R::title(&record),
                sections,
                deletable: self.actions.delete && policy_allows::<R>(request, Operation::Delete(&record)).await?,
                viewable: self.actions.view && policy_allows::<R>(request, Operation::View(&record)).await?,
                lists: self.bases(&record, &reader.panel.resources),
                record: Box::new(record),
            }))
        })
    }

    fn view_place(&self) -> Option<Option<Place>> {
        self.actions.view.then_some(self.view_place)
    }

    fn record_page<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<RecordPage>> {
        Box::pin(self.record_page(request, key, cx))
    }

    fn neighbours<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, list::Neighbours> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            let state = &seen_filters(&shape, shape.clean(state), cx);
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, state, parent, false, cx).await?;
            let scoped = R::scoped(request).await?;
            list::neighbours(scoped, &shape, state, related, cx, key).await
        })
    }

    fn moment_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::moments).unwrap_or_default()
    }

    fn money_fields(&self) -> Vec<Money> {
        self.form.as_ref().map(Form::money_fields).unwrap_or_default()
    }

    fn field_labels(&self, names: &crate::i18n::Names<'_>) -> Vec<(&'static str, String)> {
        self.form.as_ref().map(|form| form.labels(names)).unwrap_or_default()
    }

    fn list_shapes(&self) -> Vec<(&'static str, ListShape)> {
        self.form.as_ref().map(Form::list_shapes).unwrap_or_default()
    }

    fn file_lists(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::file_lists).unwrap_or_default()
    }

    fn unkept_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::unkept_fields).unwrap_or_default()
    }

    fn password_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::password_fields).unwrap_or_default()
    }

    fn unsent_fields(&self, editing: bool) -> Vec<&'static str> {
        self.form.as_ref().map(|form| form.unsent(editing)).unwrap_or_default()
    }

    fn store<'a>(
        &'a self,
        request: &'a Request,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        via: Option<Via>,
    ) -> Boxed<'a, Saved> {
        Box::pin(async move {
            if !self.creates {
                return Err(laravel::abort(404));
            }
            if !self.may_create(request).await? {
                return Err(laravel::abort(403));
            }
            let (within, foreign_key, attach) = match via {
                Some(via) => match via.query.downcast::<Builder<R::Model>>() {
                    Ok(query) => (Some(*query), via.foreign_key, via.attach),
                    Err(_) => return Err(laravel::abort(404)),
                },
                None => (None, "", None),
            };
            let outside = std::sync::atomic::AtomicBool::new(false);
            let uploads = self.uploads(Removed::default(), false);
            let links = Links::default();
            // The record and its links together, or neither; and, from a related list, only
            // when the list's relation holds it.
            let saved = laravel::db::transaction(async |_| match R::create(request, &uploads, &links).await? {
                Ok(record) => {
                    self.write_links(request, &record, links.take(), seen, true).await?;
                    // From a many-to-many's list: linked to the list's record, after the form's
                    // own links, which would otherwise replace it.
                    if let Some(attach) = &attach {
                        let linked = match &within {
                            Some(within) => self.holds(within.clone(), &record).await?,
                            None => false,
                        };
                        if !linked {
                            attach(vec![list::key_of(&record)]).await?;
                        }
                    }
                    if let Some(within) = within
                        && !self.holds(within, &record).await?
                    {
                        outside.store(true, std::sync::atomic::Ordering::Relaxed);
                        return Err(laravel::Error::msg("Navis: the related list doesn't hold the record"));
                    }
                    Ok(Ok(record))
                }
                Err(errors) => Ok(Err(errors)),
            })
            .await;
            match saved {
                Ok(Ok(record)) => self.saved_for(request, &record, picking).await,
                Ok(Err(errors)) => Ok(Saved::Invalid(errors)),
                Err(error) => {
                    uploads.undo().await;
                    if let Some(errors) = error.downcast_ref::<InvalidInput>() {
                        return Ok(Saved::Invalid(errors.clone()));
                    }
                    if outside.load(std::sync::atomic::Ordering::Relaxed) {
                        tracing::debug!(
                            resource = %self.info.plural,
                            "Navis: a record created from a related list isn't one of the list's records, so it wasn't kept; \
                             a list whose relation can't be written that way takes `.read_only()` or `.without_create()`"
                        );
                        return Ok(Saved::Outside(foreign_key));
                    }
                    Err(error)
                }
            }
        })
    }

    fn update<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        removed: Removed,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
    ) -> Boxed<'a, Saved> {
        Box::pin(async move {
            let Some(record) = self.editable(request, key).await? else {
                return Ok(Saved::Missing);
            };
            let uploads = self.uploads(removed, true);
            let links = Links::default();
            // The record and its links together, or neither.
            let saved =
                laravel::db::transaction(async |_| match R::update(request, record, &uploads, &links).await? {
                    Ok(record) => {
                        self.write_links(request, &record, links.take(), seen, false).await?;
                        Ok(Ok(record))
                    }
                    Err(errors) => Ok(Err(errors)),
                })
                .await;
            match saved {
                Ok(Ok(record)) => {
                    // Only now that nothing can take the record back: the files it replaced.
                    uploads.forget_gone().await;
                    self.saved_for(request, &record, picking).await
                }
                Ok(Err(errors)) => Ok(Saved::Invalid(errors)),
                Err(error) => {
                    uploads.undo().await;
                    // What the resource's `update` found wrong, as its validation would say it.
                    match error.downcast_ref::<InvalidInput>() {
                        Some(errors) => Ok(Saved::Invalid(errors.clone())),
                        None => Err(error),
                    }
                }
            }
        })
    }

    fn action(&self, kind: Kind, slug: &str) -> Option<ActionInfo> {
        self.spec(kind, slug).map(|spec| ActionInfo {
            label: spec.label.clone(),
            color: spec.color,
            confirm: spec.confirm.clone(),
            explain: spec.explain.clone(),
            asks: spec.form.is_some(),
            guards: spec.form.as_ref().map(Form::guards).unwrap_or_default(),
            replicate: matches!(spec.run, Run::Replicate(_)),
            deletes: deletes(spec),
        })
    }

    fn action_shapes(&self, kind: Kind, slug: &str) -> Shapes {
        self.spec(kind, slug)
            .and_then(|spec| spec.form.as_ref())
            .map(Form::shapes)
            .unwrap_or_default()
    }

    fn action_page<'a>(
        &'a self,
        request: &'a Request,
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<ActionPage>> {
        Box::pin(async move {
            let Some(spec) = self.spec(kind, slug) else {
                return Ok(None);
            };
            let (records, gone) = self.records(request, keys).await?;
            let mut page = ActionPage {
                titles: Vec::new(),
                keys: Vec::new(),
                sections: Vec::new(),
                refused: 0,
                gone,
            };
            let mut first = None;
            for (key, record) in records {
                if self.may_run(request, spec, &record).await? {
                    page.titles.push(R::title(&record));
                    page.keys.push(key);
                    first.get_or_insert(record);
                } else {
                    page.refused += 1;
                }
            }
            if page.keys.is_empty() {
                return Ok(Some(page));
            }
            if let Some(form) = &spec.form {
                // A row action's fields start with its record's values.
                let record = first.as_ref().filter(|_| kind == Kind::Row);
                page.sections = form::view(form, record, &reader.names(), reader.zone);
            }
            Ok(Some(page))
        })
    }

    fn field_action<'a>(
        &'a self,
        (request, parts): (&'a Request, Parts),
        key: Option<&'a str>,
        field: &'a str,
        slug: &'a str,
        sent: FieldSent,
    ) -> Boxed<'a, FieldRan> {
        Box::pin(async move {
            let Some(spec) = self.form.as_ref().and_then(|form| form.affix_of(field, slug)) else {
                return Err(laravel::abort(404));
            };
            let record = match key {
                Some(key) => {
                    let Some(record) = self.find(request, key).await? else {
                        return Err(laravel::abort(404));
                    };
                    Some(record)
                }
                None => None,
            };
            if !self.may_run_in_form(request, spec, record.as_ref()).await? {
                return Err(laravel::abort(403));
            }
            if let Some(question) = spec.confirm.as_deref().filter(|_| !sent.confirmed) {
                return Ok(FieldRan::Asks {
                    question: question.to_owned(),
                    explain: spec.explain.clone(),
                    label: spec.label.clone(),
                    color: spec.color.as_str(),
                    title: record.as_ref().map(R::title),
                });
            }
            let Run::Form(run) = &spec.run else {
                return Err(laravel::abort(404));
            };
            Ok(FieldRan::Done(
                run(parts, record, action::Values::new(sent.values)).await?,
            ))
        })
    }

    fn bulk_limit(&self) -> usize {
        self.actions.bulk_limit
    }

    fn run_action<'a>(
        &'a self,
        (request, parts): (&'a Request, Parts),
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
    ) -> Boxed<'a, Ran> {
        Box::pin(async move {
            let Some(spec) = self.spec(kind, slug) else {
                return Err(laravel::abort(404));
            };
            let (records, gone) = self.records(request, keys).await?;
            let mut allowed = Vec::new();
            let mut refused = 0;
            for (_, record) in records {
                if self.may_run(request, spec, &record).await? {
                    allowed.push(record);
                } else {
                    refused += 1;
                }
            }
            if allowed.is_empty() {
                return Ok(Ran::Done {
                    done: Done::default(),
                    ran: 0,
                    refused,
                    gone,
                });
            }
            let input = match (spec.read)(request).await? {
                Ok(input) => input,
                Err(errors) => return Ok(Ran::Invalid(errors)),
            };
            let ran = allowed.len() as u64;
            let done = match &spec.run {
                Run::One(run) => {
                    // A row action runs on its one record.
                    let mut allowed = allowed;
                    allowed.truncate(1);
                    match allowed.pop() {
                        Some(record) => run(parts, record, input).await?,
                        None => Done::default(),
                    }
                }
                Run::Many(run) => run(parts, allowed, input).await?,
                Run::Missing | Run::Form(_) | Run::Replicate(_) => return Err(laravel::abort(404)),
            };
            Ok(Ran::Done {
                done,
                ran,
                refused,
                gone,
            })
        })
    }
}

/// What a many-to-many's list does with the links of `record`.
fn bound_links<M: Model + Clone>(links: &Linking<M>, record: &M) -> LinkOps {
    let keys_do = |work: &crate::relation::WithKeys<M, ()>| -> KeysDo<()> {
        let (work, record) = (Arc::clone(work), record.clone());
        Arc::new(move |keys| work(&record, keys))
    };
    let detach: KeysDo<u64> = {
        let (work, record) = (Arc::clone(&links.detach), record.clone());
        Arc::new(move |keys| work(&record, keys))
    };
    let update = {
        let (work, record) = (Arc::clone(&links.update), record.clone());
        Arc::new(move |key: String, values: Box<dyn Any + Send>| work(&record, key, values))
    };
    let joins = links.joins.as_ref().map(|work| {
        let (work, record) = (Arc::clone(work), record.clone());
        Arc::new(move |keys: Vec<String>| work(&record, keys)) as KeysDo<HashMap<String, serde_json::Value>>
    });
    LinkOps {
        attach: keys_do(&links.attach),
        detach,
        update,
        joins,
        linked: (links.narrow)(record, true),
        unlinked: (links.narrow)(record, false),
    }
}

/// Whether `spec` is the built-in delete.
fn is_delete<M: Model>(spec: &Spec<M>) -> bool {
    spec.slug() == "delete" && matches!(spec.gate, Gate::Permission(Permission::Delete))
}

/// Whether `spec` is allowed as deleting is, by the policy's `delete`: the built-in delete, and
/// an action with `.permission(Permission::Delete)`. A related list without delete leaves them
/// all out.
fn deletes<M: Model>(spec: &Spec<M>) -> bool {
    matches!(spec.gate, Gate::Permission(Permission::Delete))
}

/// The resource's actions, checked, with the built-in delete last. A row action runs on one
/// record and a bulk action on several, two of a kind can't share an address, and only a row
/// action is offered on the record.
fn checked_actions<R: Queries + Access + Writes>(
    mut actions: Actions<R::Model>,
    shelves: &[Shelf],
) -> Actions<R::Model> {
    let resource = short_name(std::any::type_name::<R>());
    assert!(
        actions.bulk_limit > 0,
        "Navis: `{resource}`'s `bulk_limit` is 0, so no bulk action could run; give it at least 1"
    );
    if actions.delete {
        actions.row.push(delete::<R>(shelves.to_vec(), "Delete :title?"));
        actions.bulk.push(delete_many::<R>(shelves.to_vec()));
    }
    for (kind, specs, run) in [
        ("row", &actions.row, "`.run(..)`"),
        ("bulk", &actions.bulk, "`.run_many(..)`"),
    ] {
        let mut slugs = std::collections::HashSet::new();
        for spec in specs {
            let replicates = kind == "row" && matches!(spec.run, Run::Replicate(_));
            assert!(
                spec.run_kind() == run || replicates,
                "Navis: the {kind} action `{}` of `{resource}` runs with {}; a {kind} action runs with {run}",
                spec.label,
                spec.run_kind()
            );
            assert!(
                slugs.insert(spec.slug()),
                "Navis: two {kind} actions of `{resource}` have the address `{}`; give one another name",
                spec.slug()
            );
            assert!(
                kind == "row" || !spec.on_record,
                "Navis: the bulk action `{}` of `{resource}` is offered on the record with `.on_record(true)`, \
                 which works on row actions only; offer a row action on the record instead",
                spec.label
            );
            if let Some(form) = &spec.form {
                form.check_action_form(&format!("the action `{}` of `{resource}`", spec.label));
                assert!(
                    form.files().next().is_none(),
                    "Navis: the action `{}` of `{resource}` asks for a file, which an action's form can't take yet",
                    spec.label
                );
            }
        }
    }
    actions
}

/// Stops at start when a form of the resource doesn't send a field that the form's input struct
/// can't do without: it is neither an `Option` nor a `Sometimes`, so every save from that form
/// would fail. Also when a field is said to be in the one form that hasn't it.
fn check_unsent<R: Queries + Access + Writes>(form: &Form<R::Model>, creates: bool, edits: bool) {
    let resource = short_name(std::any::type_name::<R>());
    let (store_input, update_input) = R::inputs();
    let forms = [
        (false, creates, R::fields(), store_input, "the form for a new record"),
        (true, edits, R::update_fields(), update_input, "the edit form"),
    ];
    for (name, per_form) in form.per_form() {
        // A field said to be only in one form, whose input struct hasn't it, is in no form.
        let other = match per_form {
            form::PerForm::OnlyOnCreate => Some(true),
            form::PerForm::OnlyOnEdit => Some(false),
            _ => None,
        };
        if let Some(editing) = other {
            assert!(
                !form.only_in(name, editing),
                "Navis: the form of `{resource}` says `{name}` is {}, but only the other form's input struct has it, so no form would show it",
                per_form.method()
            );
        }
        for (editing, offered, fields, input, which) in &forms {
            if !*offered || per_form.sends(*editing) {
                continue;
            }
            let required = fields
                .iter()
                .flatten()
                .find(|field| field.name == name)
                .filter(|field| !field.may_be_left_out());
            if required.is_some() {
                let input = input.map_or("the input struct", short_name);
                panic!(
                    "Navis: the field `{name}` isn't sent by {which} ({}), so `{input}::{name}` must be an `Option`/`Sometimes`",
                    per_form.method()
                );
            }
        }
    }
}

/// Stops at start when the resource lists [`Action::replicate`](crate::Action::replicate) but
/// creates no records, so the copy would have no form to open.
fn check_replicate<R: Queries + Access + Writes>(actions: &Actions<R::Model>, creates: bool) {
    let replicates = actions.row.iter().any(|spec| matches!(spec.run, Run::Replicate(_)));
    assert!(
        !replicates || creates,
        "Navis: `{}` lists `Action::replicate()`, but it creates no records, so a copy has no form to open; give it a `store` or an `input = ..`",
        short_name(std::any::type_name::<R>())
    );
}

/// The built-in delete of one record, through the same API as an application's actions: the
/// resource's `destroy`, or the model's delete, and then the record's files.
fn delete<R: Queries + Access + Writes>(shelves: Vec<Shelf>, question: &str) -> Spec<R::Model> {
    let mut spec = action::Action::new("Delete")
        .icon(Icon::Trash)
        .color(Color::Danger)
        .confirm(question)
        .explain("This record will be deleted permanently.")
        .permission(Permission::Delete)
        .into_spec();
    spec.run = Run::One(Arc::new(
        move |parts: Parts, record: R::Model, _: Box<dyn Any + Send>| {
            let shelves = shelves.clone();
            Box::pin(async move {
                let parts = Some(parts);
                let gone = files_of::<R>(&record, &shelves);
                let key = list::key_of(&record);
                laravel::db::transaction(async |_| R::destroy(parts, record).await).await?;
                forget_files_of_gone::<R>(shelves, vec![(key, gone)]).await?;
                Ok(Done::notice("Deleted"))
            })
        },
    ));
    spec
}

/// The built-in delete of the selected records: the resource's `destroy` for each, or the
/// model's delete.
fn delete_many<R: Queries + Access + Writes>(shelves: Vec<Shelf>) -> Spec<R::Model> {
    let mut spec = action::Action::new("Delete")
        .icon(Icon::Trash)
        .color(Color::Danger)
        .confirm("Delete selected :plural")
        .explain("The selected records will be deleted permanently.")
        .permission(Permission::Delete)
        .into_spec();
    spec.run = Run::Many(Arc::new(
        move |parts: Parts, records: Vec<R::Model>, _: Box<dyn Any + Send>| {
            let shelves = shelves.clone();
            Box::pin(async move {
                let parts = Some(parts);
                // All or none: a record the database refuses keeps the others. Files go after
                // the commit, so a rollback never leaves a record without its files.
                let files: Vec<_> = records
                    .iter()
                    .map(|record| (list::key_of(record), files_of::<R>(record, &shelves)))
                    .collect();
                laravel::db::transaction(async |_| {
                    for record in records {
                        R::destroy(parts.clone(), record).await?;
                    }
                    Ok(())
                })
                .await?;
                forget_files_of_gone::<R>(shelves, files).await?;
                Ok(Done::notice("Deleted"))
            })
        },
    ));
    spec
}

/// Removes the files of the records `destroy` took away: those no longer there, by key. A
/// record a resource's `destroy` keeps, such as one it only archives, keeps its files.
async fn forget_files_of_gone<R: Queries>(
    shelves: Vec<Shelf>,
    records: Vec<(String, Vec<(&'static str, String)>)>,
) -> laravel::Result<()> {
    let name = <R::Model as Model>::META.key.name();
    let mut files = Vec::new();
    for (key, of_record) in records {
        if of_record.is_empty() {
            continue;
        }
        let Some(key) = R::parse_key(&key) else {
            continue;
        };
        if R::query().filter(laravel::db::col(name).eq(key)).count().await? == 0 {
            files.extend(of_record);
        }
    }
    forget_files(shelves, files).await;
    Ok(())
}

/// The files a record points at, by field.
fn files_of<R: Queries>(record: &R::Model, shelves: &[Shelf]) -> Vec<(&'static str, String)> {
    shelves
        .iter()
        .flat_map(|shelf| {
            let column = R::Model::META.columns.iter().find(|column| column.name == shelf.field);
            let value = column.and_then(|column| cell::read((column.value)(record)).1);
            stored_paths(value).into_iter().map(move |path| (shelf.field, path))
        })
        .collect()
}

/// Removes the files of deleted records from their disks.
async fn forget_files(shelves: Vec<Shelf>, files: Vec<(&'static str, String)>) {
    let uploads = Uploads::new(shelves, Vec::new(), Vec::new());
    for (field, path) in files {
        uploads.forget(field, &path).await;
    }
}

/// Where a file column says its files are: one path, or a JSON list of them.
fn stored_paths(value: Option<cell::Scalar>) -> Vec<String> {
    match value {
        None => Vec::new(),
        Some(cell::Scalar::Json(serde_json::Value::Array(paths))) => paths
            .into_iter()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .filter(|path| !path.is_empty())
            .collect(),
        Some(value) => {
            let path = value.plain();
            if path.is_empty() { Vec::new() } else { vec![path] }
        }
    }
}

/// The resource's form, checked. A column the model requires and the form doesn't fill can't be
/// told from one the application fills itself, so it is only reported, once, at start.
fn checked_form<R: Queries + Access + Writes>(
    fields: Vec<Field>,
    (create_only, edit_only): Apart,
    relations: &[RelationSpec],
) -> Form<R::Model> {
    let generated = Form::generated(fields, Some(relations.to_vec())).apart(create_only, edit_only);
    let form = R::form(generated).checked();
    let resource = short_name(std::any::type_name::<R>());
    // A file field the attribute doesn't name would be dropped without a word, and a name that
    // isn't a file field can't be stored.
    for file in form.files() {
        assert!(
            R::files().contains(&file),
            "Navis: `{file}` of `{resource}`'s input is a file field; name it in the attribute: `files({file})`"
        );
    }
    // A list or map the attribute doesn't name would never be written, and a name that isn't one
    // can't be.
    let links = form.link_fields();
    for field in form.lists().filter(|field| !links.contains(field)) {
        assert!(
            R::json().contains(&field),
            "Navis: `{field}` of `{resource}`'s input is a list or map; give it `#[fill(skip)]` and name it in the attribute: `json({field})`"
        );
    }
    for field in R::json() {
        assert!(
            form.lists().any(|list| list == *field),
            "Navis: `json({field})` on `{resource}` names no list or map of its input"
        );
    }
    for file in R::files() {
        assert!(
            form.files().any(|field| field == *file),
            "Navis: `files({file})` on `{resource}` names no `UploadedFile` field of its input"
        );
    }
    // `fields/{field}/pick` is where a picker's form goes without the script.
    for affix in form.affixes() {
        assert!(
            affix.spec.slug() != "pick",
            "Navis: the action `{}` on `{}` of `{resource}`'s form has the address `pick`, which a picker keeps; give it another label",
            affix.spec.label,
            affix.field
        );
    }
    let meta = &<R::Model as Model>::META;
    let missing: Vec<&str> = meta
        .columns
        .iter()
        .filter(|column| column.required && !form.names().any(|name| name == column.name))
        .map(|column| column.name)
        .collect();
    if !missing.is_empty() {
        tracing::warn!(
            model = meta.name,
            columns = missing.join(", "),
            "Navis: the form's input struct doesn't fill these required columns, so creating a record fails \
             unless the application sets them"
        );
    }
    form
}

/// The names of the fields only the form for a new record has, and of those only the form for
/// a record has.
type Apart = (Vec<&'static str>, Vec<&'static str>);

/// The fields of the forms for a new record and for a record as one form's: those of both input
/// structs, the first's first, with the names only the first has and only the second has.
fn joined(created: Option<Vec<Field>>, edited: Option<Vec<Field>>) -> (Option<Vec<Field>>, Apart) {
    let (Some(mut fields), Some(edited)) = (created.clone(), edited.clone()) else {
        return (created.or(edited), (Vec::new(), Vec::new()));
    };
    let names = |fields: &[Field]| fields.iter().map(|field| field.name).collect::<Vec<_>>();
    let (create_names, edit_names) = (names(&fields), names(&edited));
    let create_only = create_names
        .iter()
        .copied()
        .filter(|name| !edit_names.contains(name))
        .collect();
    let edit_only: Vec<&'static str> = edit_names
        .iter()
        .copied()
        .filter(|name| !create_names.contains(name))
        .collect();
    fields.extend(edited.into_iter().filter(|field| edit_only.contains(&field.name)));
    (Some(fields), (create_only, edit_only))
}

/// A record as a picker offers it: its value (the key, or the column `owner`) and its title, as
/// the field calls it or else the resource's.
fn offered<R: Resource>(record: &R::Model, owner: Option<&str>, title: Option<&form::Titling>) -> Offered {
    Offered {
        key: value_of(record, owner),
        title: title
            .and_then(|title| title.of(record))
            .unwrap_or_else(|| R::title(record)),
        edit: None,
    }
}

/// The value of `record`'s column `column` (its key without one), as a form sends it.
fn value_of<M: Model>(record: &M, column: Option<&str>) -> String {
    let Some(column) = column else {
        return list::key_of(record);
    };
    M::META
        .columns
        .iter()
        .find(|field| field.name == column)
        .and_then(|field| cell::read((field.value)(record)).1)
        .map(|value| value.plain())
        .unwrap_or_default()
}

/// The name a related table goes by in a query that sorts another table by its values.
const RELATED: &str = "navis_related";

/// The name of the values a sort by a sum adds up.
const SUMMED: &str = "navis_summed";

/// The resource a relation's column shows, when the user sees it.
fn seen_related<'a>(cx: &ViewContext<'a>, relation: &RelationColumn) -> Option<&'a Arc<dyn AnyResource>> {
    let related = of_model(&cx.panel.resources, relation.related).ok().flatten()?;
    cx.visible.contains(&related.info().slug).then_some(related)
}

/// What the table's columns of relations add to its query for `state`: rows whose related
/// records the search finds, the related value the rows are sorted by, and what loads the
/// to-many columns' values with the rows, for a `page` or a download. A related resource the user doesn't see isn't searched or loaded, and a
/// belongs-to to it sorts by the key the rows hold.
async fn relation_query<M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    state: &ListState,
    parent: (&Info, &[RelationSpec]),
    page: bool,
    cx: &ViewContext<'_>,
) -> laravel::Result<RelationQuery<M>> {
    let mut query = RelationQuery::default();
    let names = cx.names();
    let sorted = shape.sorted_relation(state).map(|column| column.name.as_ref());
    // The relations' filters, through the records the user sees in their related resource.
    for (filter, chosen) in shape.chosen(state) {
        let Some(by) = &filter.relation else {
            continue;
        };
        let Some(related) = seen_model(cx, by.related()) else {
            continue;
        };
        match (by, chosen) {
            (FilterRelation::BelongsTo { foreign_key, owner, .. }, Chosen::Records(keys)) => {
                let kept = related.picked(request, *owner, &keys).await?;
                let held = laravel::db::col(format!("{}.{foreign_key}", M::META.table));
                query.filters.push(held.is_in(kept));
            }
            (FilterRelation::Many { exists_where, .. }, Chosen::Records(keys)) => {
                query
                    .filters
                    .push(exists_where(related.keeps_picked(request, &keys).await?));
            }
            (FilterRelation::Many { exists_where, .. }, Chosen::Flag(some)) => {
                let any = exists_where(related.keeps(request, None).await?);
                query.filters.push(if some { any } else { !any });
            }
            (FilterRelation::Many { count_where, .. }, Chosen::AtLeast(count)) => {
                query
                    .filters
                    .push(count_where(related.keeps(request, None).await?).ge(count));
            }
            _ => {}
        }
    }
    for column in shape.columns() {
        if let Some(many) = &column.many {
            let Some(related) = seen_model(cx, many.related) else {
                // Not loaded, so the rows don't hold the value: sorted by the key instead.
                if sorted == Some(column.name.as_ref()) {
                    query.sort = Some(laravel::db::col(format!("{}.{}", M::META.table, M::META.key.name())));
                }
                continue;
            };
            let kept = related.keeps(request, None).await?;
            if let Some(load) = many.loader(page) {
                query.loads.push((load, kept.clone()));
            }
            if matches!(many.shows, Many::Titles(_)) && !state.search.is_empty() && shape.is_searched(column) {
                let found = related.keeps(request, Some((&state.search, &names))).await?;
                query.search.push((many.exists_where)(found));
            }
            if sorted == Some(column.name.as_ref()) {
                query.sort = Some(match many.shows {
                    Many::Titles(_) | Many::Count => (many.count_expr)(kept),
                    Many::Exists => laravel::db::expr((many.exists_where)(kept)),
                    Many::Of(function, of) => {
                        let (foreign_key, outer) = pointing_back::<M>(cx, parent, many.relation, related)?;
                        related
                            .aggregate_value(request, foreign_key, function, of, outer)
                            .await?
                    }
                });
            }
            continue;
        }
        let Some(relation) = &column.relation else {
            continue;
        };
        let key = format!("{}.{}", M::META.table, relation.foreign_key);
        let related = seen_related(cx, relation);
        if let Some(related) = related
            && !state.search.is_empty()
            && shape.is_searched(column)
        {
            let found = related
                .found(request, relation.owner, relation.show, &state.search, &names)
                .await?;
            query.search.push(laravel::db::col(&key).is_in(found));
        }
        if sorted == Some(column.name.as_ref()) {
            query.sort = Some(match (related, relation.show) {
                (Some(related), Some(show)) => related.sort_value(request, relation.owner, show, key).await?,
                _ => laravel::db::col(&key),
            });
        }
    }
    Ok(query)
}

/// `state` without the filters of relations whose related resource the user doesn't see: the
/// table neither draws nor keeps them.
fn seen_filters<M: Model>(shape: &Shape<'_, M>, mut state: ListState, cx: &ViewContext<'_>) -> ListState {
    state.filters.retain(|(name, _)| {
        let relation = shape
            .table()
            .filters
            .iter()
            .find(|filter| filter.name == name.as_str())
            .and_then(|filter| filter.relation.as_ref());
        relation.is_none_or(|by| seen_model(cx, by.related()).is_some())
    });
    state
}

/// What the table's relation filters offer on a page, by the filter's name, for those whose
/// related resource the user sees: every record a filter by records offers when they are few
/// (a count and a query), else where its select asks for them; and the records picked now,
/// with their titles (one query when they weren't all read).
/// The header a filter's form sends with the name of its filter, so the list that comes back
/// has that filter's records to pick from.
pub(crate) const FILTER_HEADER: &str = "navis-filter";

/// The header the script sends, with a filter's name, when it fetches the records that filter
/// offers as its form opens: the list stays at its address.
pub(crate) const OPTIONS_HEADER: &str = "navis-filter-options";

async fn relation_filters<M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    state: &ListState,
    slug: &str,
    cx: &ViewContext<'_>,
) -> laravel::Result<HashMap<&'static str, list::RelationFilter>> {
    let mut filters = HashMap::new();
    let chosen = shape.chosen(state);
    // A list the script swaps in leaves a filter's records out until its form opens, which asks
    // for them by name; a whole page has them all, so the filters work without the script.
    let swapped = request.header("hx-request") == Some("true");
    let wanted = request.header(FILTER_HEADER).or_else(|| request.header(OPTIONS_HEADER));
    for filter in shape.filters() {
        let Some(by) = &filter.relation else {
            continue;
        };
        let Some(related) = seen_model(cx, by.related()) else {
            continue;
        };
        let mut view = list::RelationFilter::default();
        if filter.kind == FilterKind::Records {
            let owner = match by {
                FilterRelation::BelongsTo { owner, .. } => *owner,
                FilterRelation::Many { .. } => None,
            };
            let picker = form::Picker {
                related: by.related(),
                narrowing: None,
                owner,
                title: None,
                creatable: false,
                editable: false,
                many: false,
            };
            let keys = chosen
                .iter()
                .find(|(spec, _)| spec.name == filter.name)
                .and_then(|(_, chosen)| match chosen {
                    Chosen::Records(keys) => Some(keys.as_slice()),
                    _ => None,
                });
            if swapped && wanted != Some(filter.name) {
                view.later = true;
                if let Some(keys) = keys {
                    view.picked = related.picked_records(request, owner, keys).await?;
                }
                filters.insert(filter.name, view);
                continue;
            }
            view.all = related.offer(request, &picker, None).await?.all;
            if let Some(keys) = keys {
                view.picked = match &view.all {
                    Some(all) => all
                        .iter()
                        .filter(|record| keys.contains(&record.key))
                        .cloned()
                        .collect(),
                    None => related.picked_records(request, owner, keys).await?,
                };
            }
            if view.all.is_none() {
                let url = cx.panel.url(&format!("/pick/{slug}/filters/{}", filter.name));
                let back = state.with_page(1).url(cx.here);
                view.pick = Some(list::FilterPick {
                    choose: format!("{url}?back={}", list::encode(&back)),
                    url,
                });
            }
        }
        filters.insert(filter.name, view);
    }
    Ok(filters)
}

/// The related records' column that points back to the rows of `parent`'s relation `name`, and
/// the rows' column it holds the value of, named with the rows' table.
fn pointing_back<M: Model>(
    cx: &ViewContext<'_>,
    (info, relations): (&Info, &[RelationSpec]),
    name: &str,
    related: &Arc<dyn AnyResource>,
) -> laravel::Result<(&'static str, String)> {
    let back = relations
        .iter()
        .find(|relation| relation.name == name)
        .and_then(|relation| {
            crate::relation::inverse(&cx.panel.resources, info, relation)
                .ok()
                .flatten()
        })
        .and_then(|back| related.relations().iter().find(|relation| relation.name == back));
    match back.map(|relation| &relation.kind) {
        Some(RelationKind::BelongsTo { foreign_key, owner }) => {
            let held = owner.map_or(M::META.key.name(), |owner| owner.name);
            Ok((foreign_key, format!("{}.{held}", M::META.table)))
        }
        _ => Err(laravel::Error::msg(format!(
            "Navis: `{}::{name}` has no relation back that a sort could follow",
            M::META.name
        ))),
    }
}

/// The resource of the model `model`, when the user sees it.
fn seen_model<'a>(cx: &ViewContext<'a>, model: TypeId) -> Option<&'a Arc<dyn AnyResource>> {
    let related = of_model(&cx.panel.resources, model).ok().flatten()?;
    cx.visible.contains(&related.info().slug).then_some(related)
}

/// Columns of relations that lead to one related resource and read one of its columns, the key
/// or `owner`: their records are read with one query.
struct RelatedGroup<'a, 'c, M> {
    resource: &'a Arc<dyn AnyResource>,
    owner: Option<&'static str>,
    columns: Vec<&'c ColumnSpec<M>>,
}

impl<M> RelatedGroup<'_, '_, M> {
    /// The values of the rows that lead to the group's records: what the belongs-to columns'
    /// rows hold, and the keys the to-many columns loaded (`many`, by column, by row).
    fn values(&self, rows: &[M], many: &HashMap<String, Vec<ManyCell>>) -> Vec<laravel::db::Value<'static>> {
        let mut values = Vec::new();
        for column in &self.columns {
            match many.get(column.name.as_ref()) {
                Some(cells) => {
                    for cell in cells {
                        if let ManyCell::Titles { keys, .. } = cell {
                            values.extend(keys.iter().map(ManyCell::value));
                        }
                    }
                }
                None => values.extend(rows.iter().map(|row| column.read.value(row).into_owned())),
            }
        }
        values
    }
}

/// The table's columns of relations that show related records' titles or values, of related
/// resources the user sees, grouped by that resource and the related column the rows hold.
fn related_groups<'a, 'c, M: Model>(shape: &Shape<'c, M>, cx: &ViewContext<'a>) -> Vec<RelatedGroup<'a, 'c, M>> {
    let mut groups: Vec<RelatedGroup<'a, 'c, M>> = Vec::new();
    for column in shape.columns() {
        let (resource, owner) = match (&column.relation, &column.many) {
            (Some(relation), _) => (seen_related(cx, relation), relation.owner),
            (None, Some(many)) if matches!(many.shows, Many::Titles(_)) => (seen_model(cx, many.related), None),
            _ => continue,
        };
        let Some(resource) = resource else {
            continue;
        };
        let group = groups
            .iter_mut()
            .find(|group| group.resource.info().slug == resource.info().slug && group.owner == owner);
        match group {
            Some(group) => group.columns.push(column),
            None => groups.push(RelatedGroup {
                resource,
                owner,
                columns: vec![column],
            }),
        }
    }
    groups
}

/// The columns of related models `columns` show.
fn shows_of<M>(columns: &[&ColumnSpec<M>]) -> Vec<&'static str> {
    let mut shows = Vec::new();
    for column in columns {
        if let Some(show) = column.relation.as_ref().and_then(|relation| relation.show)
            && !shows.contains(&show)
        {
            shows.push(show);
        }
    }
    shows
}

/// The to-many columns' values in `rows`, by column, by row; written by the framework beside
/// each row's columns, read through its JSON. A column whose related resource the user doesn't
/// see has none.
pub(crate) fn many_values<M: Model + serde::Serialize>(
    shape: &Shape<'_, M>,
    rows: &[M],
    cx: &ViewContext<'_>,
) -> HashMap<String, Vec<ManyCell>> {
    let columns: Vec<_> = shape
        .columns()
        .into_iter()
        .filter_map(|column| column.many.as_ref().map(|many| (column.name.to_string(), many)))
        .filter_map(|(name, many)| seen_model(cx, many.related).map(|related| (name, many, related.key_field())))
        .collect();
    if columns.is_empty() {
        return HashMap::new();
    }
    let rows: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| serde_json::to_value(row).unwrap_or_default())
        .collect();
    columns
        .into_iter()
        .map(|(name, many, key)| {
            let reader = many.reader();
            (name, rows.iter().map(|row| reader.read(row, key)).collect())
        })
        .collect()
}

/// What the columns of relations show for `rows`, whose to-many columns hold `many`: one query
/// for each related resource.
async fn page_titles<'a, M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    rows: &[M],
    many: &HashMap<String, Vec<ManyCell>>,
    cx: &ViewContext<'a>,
) -> laravel::Result<HashMap<String, ColumnTitles<'a>>> {
    let mut titles = HashMap::new();
    for column in shape.columns() {
        if column.relation.is_some() || column.many.is_some() {
            titles.insert(column.name.to_string(), ColumnTitles::Hidden);
        }
    }
    for group in related_groups(shape, cx) {
        let shows = shows_of(&group.columns);
        let values = group.values(rows, many);
        let related = group.resource;
        let records = Arc::new(related.records(request, group.owner, &shows, values).await?);
        let link = cx.panel.url(&format!("/{}", related.info().slug));
        for column in group.columns {
            let show = column.relation.as_ref().and_then(|relation| relation.show);
            titles.insert(
                column.name.to_string(),
                ColumnTitles::Shown {
                    records: Arc::clone(&records),
                    link: link.clone(),
                    look: show.and_then(|show| related.look(show)),
                },
            );
        }
    }
    Ok(titles)
}

/// The records of `query` whose column `by` holds one of `values`: each value asked once, and
/// no query without any.
async fn related_rows<M: Model>(
    query: Builder<M>,
    by: &'static str,
    values: Vec<laravel::db::Value<'static>>,
) -> laravel::Result<Vec<M>> {
    let mut seen = HashSet::new();
    let values: Vec<_> = values
        .into_iter()
        .filter(|value| {
            cell::read(value.clone())
                .1
                .is_some_and(|value| seen.insert(value.plain()))
        })
        .collect();
    if values.is_empty() {
        return Ok(Vec::new());
    }
    query.filter(laravel::db::col(by).is_in(values)).get().await
}

/// A related record as a relation's column shows it: titled by its resource, with the values of
/// its columns `shows`.
fn titled<R: Resource>(row: &R::Model, shows: &[&'static str], edit: bool, view: bool) -> Titled {
    let values = shows
        .iter()
        .filter_map(|show| {
            let field = <R::Model as Model>::META
                .columns
                .iter()
                .find(|field| field.name == *show)?;
            Some((*show, (field.value)(row).into_owned()))
        })
        .collect();
    Titled {
        title: R::title(row),
        key: list::key_of(row),
        values,
        edit,
        view,
    }
}

/// A record offered, as a select's option.
/// A value a form sent for one field, as text.
fn text_of(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn choice(record: Offered) -> list::Choice {
    list::Choice {
        value: record.key,
        label: record.title,
        icon: None,
        color: None,
        edit: record.edit,
    }
}

/// A record's title when the resource gives none: a column that usually names a record, else the
/// table's first unique column, else the key, as `#12`.
fn default_title<M: Model>(record: &M) -> String {
    const NAMING: [&str; 7] = ["name", "title", "label", "subject", "reference", "sku", "email"];
    let text = |name: &str| {
        let column = M::META.columns.iter().find(|column| column.name == name)?;
        match crate::table::cell::read((column.value)(record)).1? {
            crate::table::cell::Scalar::Text(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    };
    let unique = || crate::title::unique_column::<M>().and_then(text);
    NAMING
        .iter()
        .find_map(|name| text(name))
        .or_else(unique)
        .unwrap_or_else(|| {
            let key = M::META.columns.iter().find(|column| column.name == M::META.key.name());
            let key = key.and_then(|column| crate::table::cell::read((column.value)(record)).1);
            format!("#{}", key.map(|key| key.plain()).unwrap_or_default())
        })
}

/// The last part of a type's path: `app::admin::OrderItems` is `OrderItems`.
fn short_name(path: &'static str) -> &'static str {
    path.rsplit("::").next().unwrap_or(path)
}

/// A name in code as words: `OrderItems` and `order_items` are both "Order items".
pub(crate) fn words(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
        if ch == '_' {
            out.push(' ');
        } else if ch.is_uppercase() && !out.is_empty() {
            out.push(' ');
            out.extend(ch.to_lowercase());
        } else if out.is_empty() {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use super::{Info, only, short_name, words};
    use crate::Icon;

    fn info<M: 'static>(plural: &str, model_name: &'static str, morph: &'static str) -> Info {
        Info {
            slug: plural.to_lowercase(),
            label: model_name.into(),
            plural: plural.into(),
            icon: Icon::Table,
            group: None,
            in_menu: true,
            model: TypeId::of::<M>(),
            resource: TypeId::of::<M>(),
            model_name,
            morph,
        }
    }

    #[test]
    fn a_resource_is_found_by_its_model_and_its_morph_name() {
        let infos = [
            info::<u8>("Posts", "Post", "post"),
            info::<u16>("Users", "User", "user"),
        ];
        let by_model = only(infos.iter(), |info| info.model == TypeId::of::<u16>());
        assert_eq!(
            by_model.map(|found| found.map(|info| info.plural.as_str())),
            Ok(Some("Users"))
        );
        let by_morph = only(infos.iter(), |info| info.morph == "post");
        assert_eq!(
            by_morph.map(|found| found.map(|info| info.plural.as_str())),
            Ok(Some("Posts"))
        );
        let none = only(infos.iter(), |info| info.model == TypeId::of::<u32>());
        assert_eq!(none.map(|found| found.is_some()), Ok(false));
    }

    #[test]
    fn two_resources_of_one_model_are_named_when_looked_up() {
        let infos = [
            info::<u8>("Orders", "Order", "order"),
            info::<u8>("Shipments", "Order", "order"),
        ];
        assert_eq!(
            only(infos.iter(), |info| info.model == TypeId::of::<u8>()).map(|found| found.is_some()),
            Err("`Order` is shown by more than one resource (`Orders`, `Shipments`), so a relation to it can't tell which to use".to_owned())
        );
    }

    #[test]
    fn names_in_code_become_words() {
        assert_eq!(words("OrderItems"), "Order items");
        assert_eq!(words("price_cents"), "Price cents");
        assert_eq!(words("id"), "Id");
        assert_eq!(short_name("app::admin::OrderItems"), "OrderItems");
    }
}
