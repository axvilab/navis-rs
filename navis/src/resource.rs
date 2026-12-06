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

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use laravel::db::Builder;
use laravel::http::Request;
use laravel::model::Model;
use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::Icon;
use crate::form::probe::Field;
use crate::form::upload::{FileView, Uploads};
use crate::form::{self, Form, ListShape, Money, Place, SectionView};
use crate::i18n::Reader;
use crate::table::columns::{Arranged, Choices, Sent};
use crate::table::list::{self, Facts, ListState, RowRights, Shape, TableView, ViewContext};
use crate::table::{Table, cell};

/// A model's screens in the panel. Implement it on a unit struct, with `#[navis::resource]` on
/// the `impl`.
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

    /// What a record is called in the panel: in the question before deleting it, in its form's
    /// title. By default the first of its `name`, `title`, `label`, `subject`, `reference`, `sku`
    /// or `email` columns that has text, else its key.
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
}

/// The model's own queries, which `#[navis::resource]` writes for each resource.
#[doc(hidden)]
pub trait Queries: Resource {
    fn query() -> Builder<Self::Model>;
    fn find(key: <Self::Model as Model>::Key) -> impl Future<Output = laravel::Result<Option<Self::Model>>> + Send;
    fn delete(model: Self::Model) -> impl Future<Output = laravel::Result<()>> + Send;
    /// A record's key from the text it has in an address or a form.
    fn parse_key(text: &str) -> Option<<Self::Model as Model>::Key>;
}

/// Something a user does with a resource, as its policy is asked about it.
#[doc(hidden)]
pub enum Action<'a, M> {
    /// Seeing the resource at all: its place in the menu and its table.
    ViewAny,
    Create,
    Update(&'a M),
    Delete(&'a M),
}

/// Who may do what with a resource, which `#[navis::resource]` writes: the policy's answer when
/// the resource names one, else "yes" for everyone who may enter the panel.
#[doc(hidden)]
pub trait Access: Resource {
    const HAS_POLICY: bool;
    fn allows(request: &Request, action: Action<'_, Self::Model>)
    -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The record a form saved, or what was wrong with the form's input.
#[doc(hidden)]
pub type Checked<M> = Result<M, InvalidInput>;

/// Saving a record from a form, which `#[navis::resource]` writes: through the input struct the
/// resource names, with that struct's validation.
#[doc(hidden)]
pub trait Writes: Resource {
    /// The form's fields, or `None` when the resource names no input struct.
    fn fields() -> Option<Vec<Field>>;
    /// The file fields the attribute names in `files(..)`.
    fn files() -> &'static [&'static str];
    /// The lists and maps the attribute names in `json(..)`.
    fn json() -> &'static [&'static str];
    /// Validates the request's input and creates a record from it.
    fn create(
        request: &Request,
        uploads: &Uploads,
    ) -> impl Future<Output = laravel::Result<Checked<Self::Model>>> + Send;
    /// Validates the request's input and updates `record` from it.
    fn update(
        request: &Request,
        record: Self::Model,
        uploads: &Uploads,
    ) -> impl Future<Output = laravel::Result<Checked<Self::Model>>> + Send;
}

/// A resource added to the panel with `#[navis::resource]`.
#[doc(hidden)]
pub struct Registration {
    build: fn() -> Arc<dyn AnyResource>,
}

impl Registration {
    #[must_use]
    pub const fn of<R: Queries + Access + Writes>() -> Self {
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
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// A resource of any model, as the panel's routes use it.
pub(crate) trait AnyResource: Send + Sync {
    fn info(&self) -> &Info;

    /// Whether the resource names a policy.
    fn has_policy(&self) -> bool;

    /// Whether the user of `request` may see the resource.
    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// The table at the state the address asks for, with what the user may do to each row.
    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView>;

    /// What the user chose in the table's column manager after it was sent as a form, from
    /// what they had chosen before.
    fn choose_columns<'a>(&'a self, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices>;

    /// Whether the resource has a form to create and edit records with.
    fn has_form(&self) -> bool;

    /// Where the form opens: for an existing record when `editing`.
    fn place(&self, editing: bool) -> Place;

    /// Whether the user of `request` may create a record: the resource has a form and its policy
    /// agrees.
    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// The form for a new record.
    fn new_form<'a>(&'a self, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>>;

    /// The form for the record with this key. `None` when there is no such record; a 403 when
    /// the user may not change it.
    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>>;

    /// The form's fields that hold a moment in time: the browser sends them on the panel's clock,
    /// without a zone.
    fn moment_fields(&self) -> Vec<&'static str>;
    /// The fields that hold money.
    fn money_fields(&self) -> Vec<Money>;
    /// The lists and maps the form edits, and how.
    fn list_shapes(&self) -> Vec<(&'static str, ListShape)>;
    /// The fields of several files.
    fn file_lists(&self) -> Vec<&'static str>;

    /// Creates a record from the request's input when the user may.
    fn store<'a>(&'a self, request: &'a Request) -> Boxed<'a, Saved>;

    /// Updates the record with this key from the request's input; `removed` names the file
    /// fields whose file the user asked to remove.
    fn update<'a>(&'a self, request: &'a Request, key: &'a str, removed: Removed) -> Boxed<'a, Saved>;

    /// Deletes the records with these keys that exist and that the user may delete.
    fn delete<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, Deleted>;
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
}

/// What saving a form did.
pub(crate) enum Saved {
    Done,
    /// The input broke the input struct's rules; nothing was written.
    Invalid(InvalidInput),
    /// There is no record with that key.
    Missing,
}

/// What a delete did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Deleted {
    pub deleted: u64,
    /// Records the user may not delete, which were left alone.
    pub refused: u64,
}

/// Every resource of the application, by slug.
///
/// # Panics
///
/// When two resources have the same slug.
pub(crate) fn all() -> BTreeMap<String, Arc<dyn AnyResource>> {
    let mut resources = BTreeMap::new();
    for registration in inventory::iter::<Registration> {
        let resource = (registration.build)();
        let slug = resource.info().slug.clone();
        assert!(
            resources.insert(slug.clone(), resource).is_none(),
            "Navis: two resources have the address `{slug}`; give one of them another `SLUG`"
        );
    }
    resources
}

/// One resource with its definitions, built once.
struct Handle<R: Queries + Access + Writes> {
    info: Info,
    table: Table<R::Model>,
    /// The form, when the resource names an input struct.
    form: Option<Form<R::Model>>,
    /// What the first row seen told about the columns.
    facts: OnceLock<Facts>,
}

impl<R: Queries + Access + Writes> Handle<R> {
    fn new() -> Self {
        let name = short_name(std::any::type_name::<R>());
        Self {
            info: Info {
                slug: R::SLUG.map_or_else(|| words(name).to_lowercase().replace(' ', "-"), str::to_owned),
                label: R::LABEL.map_or_else(|| words(<R::Model as Model>::META.name), str::to_owned),
                plural: R::PLURAL_LABEL.map_or_else(|| words(name), str::to_owned),
                icon: R::ICON,
                group: R::GROUP,
            },
            table: R::table(Table::generated()),
            form: R::fields().map(|fields| checked_form::<R>(fields)),
            facts: OnceLock::new(),
        }
    }

    /// The record with this key when the user may change it: `None` when there is no such record
    /// or no form, a 403 when the policy refuses.
    async fn editable(&self, request: &Request, key: &str) -> laravel::Result<Option<R::Model>> {
        if self.form.is_none() {
            return Ok(None);
        }
        let Some(key) = R::parse_key(key) else {
            return Ok(None);
        };
        let Some(record) = R::find(key).await? else {
            return Ok(None);
        };
        if !R::allows(request, Action::Update(&record)).await? {
            return Err(laravel::abort(403));
        }
        Ok(Some(record))
    }

    /// The files a record points at, as (field, path).
    fn stored_files(&self, record: &R::Model) -> Vec<(&'static str, String)> {
        let Some(form) = &self.form else { return Vec::new() };
        form.files()
            .flat_map(|field| {
                let column = R::Model::META.columns.iter().find(|column| column.name == field);
                let value = column.and_then(|column| cell::read((column.value)(record)).1);
                stored_paths(value).into_iter().map(move |path| (field, path))
            })
            .collect()
    }

    /// The form's file fields for one request.
    fn uploads(&self, removed: Removed) -> Uploads {
        let shelves = self
            .form
            .as_ref()
            .map(|form| form.shelves(&self.info.slug))
            .unwrap_or_default();
        Uploads::new(shelves, removed.fields, removed.files)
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

impl<R: Queries + Access + Writes> AnyResource for Handle<R> {
    fn info(&self) -> &Info {
        &self.info
    }

    fn has_policy(&self) -> bool {
        R::HAS_POLICY
    }

    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(R::allows(request, Action::ViewAny))
    }

    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            let state = &shape.clean(state);
            let page = list::load::<R>(&shape, state, cx.zone).await?;
            let mut rights = Vec::with_capacity(page.rows.len());
            for row in &page.rows {
                rights.push(RowRights {
                    title: R::title(row),
                    edit: self.form.is_some() && R::allows(request, Action::Update(row)).await?,
                    delete: R::allows(request, Action::Delete(row)).await?,
                });
            }
            Ok(list::view(&shape, &page, &rights, state, cx))
        })
    }

    fn choose_columns<'a>(&'a self, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            Ok(Arranged::new(&self.table, shape.columns(), kept).apply(sent))
        })
    }

    fn has_form(&self) -> bool {
        self.form.is_some()
    }

    fn place(&self, editing: bool) -> Place {
        self.form.as_ref().map_or(Place::Page, |form| form.place(editing))
    }

    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(async move { Ok(self.form.is_some() && R::allows(request, Action::Create).await?) })
    }

    fn new_form<'a>(&'a self, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>> {
        Box::pin(async move {
            let Some(form) = &self.form else {
                return Ok(Vec::new());
            };
            let names = reader.names();
            Ok(form::view(form, None, &names, reader.zone))
        })
    }

    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>> {
        Box::pin(async move {
            let (Some(form), Some(record)) = (&self.form, self.editable(request, key).await?) else {
                return Ok(None);
            };
            let names = reader.names();
            let mut sections = form::view(form, Some(&record), &names, reader.zone);
            // The files stored now, with where they can be opened.
            let shelves = form.shelves(&self.info.slug);
            for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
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
            Ok(Some(EditForm {
                title: R::title(&record),
                sections,
                deletable: R::allows(request, Action::Delete(&record)).await?,
            }))
        })
    }

    fn moment_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::moments).unwrap_or_default()
    }

    fn money_fields(&self) -> Vec<Money> {
        self.form.as_ref().map(Form::money_fields).unwrap_or_default()
    }

    fn list_shapes(&self) -> Vec<(&'static str, ListShape)> {
        self.form.as_ref().map(Form::list_shapes).unwrap_or_default()
    }

    fn file_lists(&self) -> Vec<&'static str> {
        self.form.as_ref().map(Form::file_lists).unwrap_or_default()
    }

    fn store<'a>(&'a self, request: &'a Request) -> Boxed<'a, Saved> {
        Box::pin(async move {
            if !self.has_form() {
                return Err(laravel::abort(404));
            }
            if !self.may_create(request).await? {
                return Err(laravel::abort(403));
            }
            Ok(saved(R::create(request, &self.uploads(Removed::default())).await?))
        })
    }

    fn update<'a>(&'a self, request: &'a Request, key: &'a str, removed: Removed) -> Boxed<'a, Saved> {
        Box::pin(async move {
            let Some(record) = self.editable(request, key).await? else {
                return Ok(Saved::Missing);
            };
            Ok(saved(R::update(request, record, &self.uploads(removed)).await?))
        })
    }

    fn delete<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, Deleted> {
        Box::pin(async move {
            let mut done = Deleted::default();
            for key in keys {
                // A key that isn't one, or a record already gone, is nothing to delete.
                let Some(key) = R::parse_key(key) else { continue };
                let Some(record) = R::find(key).await? else { continue };
                if R::allows(request, Action::Delete(&record)).await? {
                    // Its files go with it, once the record is gone.
                    let files = self.stored_files(&record);
                    R::delete(record).await?;
                    let uploads = self.uploads(Removed::default());
                    for (field, path) in files {
                        uploads.forget(field, &path).await;
                    }
                    done.deleted += 1;
                } else {
                    done.refused += 1;
                }
            }
            Ok(done)
        })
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

fn saved<M>(checked: Checked<M>) -> Saved {
    match checked {
        Ok(_) => Saved::Done,
        Err(errors) => Saved::Invalid(errors),
    }
}

/// The resource's form, checked. A column the model requires and the form doesn't fill can't be
/// told from one the application fills itself, so it is only reported, once, at start.
fn checked_form<R: Queries + Access + Writes>(fields: Vec<Field>) -> Form<R::Model> {
    let form = R::form(Form::generated(fields)).checked();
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
    for field in form.lists() {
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

/// A record's title when the resource gives none: a column that usually names a record, else the
/// key, as `#12`.
fn default_title<M: Model>(record: &M) -> String {
    const NAMING: [&str; 7] = ["name", "title", "label", "subject", "reference", "sku", "email"];
    let text = |name: &str| {
        let column = M::META.columns.iter().find(|column| column.name == name)?;
        match crate::table::cell::read((column.value)(record)).1? {
            crate::table::cell::Scalar::Text(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    };
    NAMING.iter().find_map(|name| text(name)).unwrap_or_else(|| {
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
    use super::{short_name, words};

    #[test]
    fn names_in_code_become_words() {
        assert_eq!(words("OrderItems"), "Order items");
        assert_eq!(words("price_cents"), "Price cents");
        assert_eq!(words("id"), "Id");
        assert_eq!(short_name("app::admin::OrderItems"), "OrderItems");
    }
}
