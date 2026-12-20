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
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::action::{self, Actions, Done, Gate, Permission, Run, Spec};
use crate::allowed::Rules;
use crate::form::probe::Field;
use crate::form::upload::{FileView, Shelf, Uploads};
use crate::form::{
    self, Condition, FieldsCheck, Form, FormCheck, FormSpec, ListShape, Money, Place, SectionView, Shapes,
    WithheldFields,
};
use crate::i18n::Reader;
use crate::menu::{MenuGroup, MenuParent};
use crate::page::ErasedPage;
use crate::record_view::{EntrySection, EntrySpec, RecordView};
use crate::refusal::{self, Answer, Refusals};
use crate::relation::{
    Linking, ListSpec, Narrows, Owner, Pending, Related, RelatedQuery, RelationKind, RelationSpec, Relations, Tie,
};
use crate::table::columns::{Arranged, Choices, Sent};
use crate::table::filter::{Chosen, FilterRelation, FilterShape, Starts};
use crate::table::list::{
    self, ActionButton, Facts, ListState, Reads, RelationQuery, RowRights, Shape, TableView, ViewContext,
};
use crate::table::{
    Borrowed, ColumnSpec, ColumnTitles, Function, GroupSpec, KindTitles, Look, Many, ManyCell, RelationColumn, Table,
    TableSpec, TitleLookup, Titled, Withheld, cell, export,
};
use crate::{Color, Icon};

mod adjust;
mod any;
mod checks;
mod handle;
mod handle_any;
mod order;
mod pickers;
mod records;
mod related;
mod rows;
mod traits;
mod waits;

pub use self::adjust::Adjust;
pub(crate) use self::adjust::Adjusted;
use self::adjust::{Changes, changes_of};
pub(crate) use self::any::*;
use self::checks::*;
use self::handle::*;
pub(crate) use self::order::{Moved, Place as RowPlace};
use self::pickers::*;
use self::records::Records;
pub(crate) use self::related::*;
pub(crate) use self::rows::{LineFiles, LinesAsked, OfLine, ReadRows, SentRows};
use self::rows::{RowsFrom, number_of};
pub use self::traits::*;
pub(crate) use self::waits::{Given, given, may_pick};
use self::waits::{Waiting, sent_for};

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
///
/// A badge beside the resource in the menu, such as how many records wait, is its `badge`,
/// written there too, with the same context as a page's badge:
///
/// ```ignore
/// async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>> {
///     let waiting = Order::query().filter(Order::status.eq(OrderStatus::Placed)).count().await?;
///     Ok((waiting > 0).then(|| Badge::new(waiting.to_string()).color(Color::Warning)))
/// }
/// ```
///
/// It is worked out for every page of the panel that shows the menu, so keep it to one quick
/// query, or cache it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a resource",
    label = "not a resource",
    note = "a resource is a type with `#[navis::resource] impl navis::Resource for ..`"
)]
pub trait Resource: Send + Sync + 'static {
    /// The model the resource shows.
    type Model: Model + Serialize + std::fmt::Debug + Send + Sync;

    /// The name of one record, such as "Product". The model's name in words by default.
    const LABEL: Option<&'static str> = None;

    /// The name of many records, such as "Products", shown in the menu and as the table's title.
    /// The resource's name in words by default.
    const PLURAL_LABEL: Option<&'static str> = None;

    /// The part of the address after the panel's path, such as `products`: lower-case letters,
    /// digits, `-` and `_`, beginning and ending with a letter or a digit, and none of the panel's
    /// own pages (`login`, `columns`, `pick`, `related` and the like). `#[navis::resource]` checks
    /// it as the code compiles, so it is written out, `Some("products")`. Without one, the
    /// attribute makes it from the resource's name in lower case with dashes, `OrderItems` is
    /// `order-items`, and writes it here.
    const SLUG: Option<&'static str> = None;

    /// The icon in the menu.
    const ICON: Icon = Icon::Table;

    /// The menu group the resource sits in, a constant defined once:
    /// `const GROUP: Option<MenuGroup> = Some(SALES);`. Without one it sits at the top.
    const GROUP: Option<MenuGroup> = None;

    /// The resource's place in its group, lowest first. Entries of one `sort` stand as resources
    /// by their address, then pages.
    const SORT: i32 = 0;

    /// The resource or the page the resource's entry stands under:
    /// `const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());`. The menu is
    /// one level deep, so a parent that is itself under another doesn't compile.
    const UNDER: Option<MenuParent> = None;

    /// Whether the resource has an entry in the menu. `false` keeps out of it a resource whose
    /// records are reached through other records, such as an order's lines; its pages still
    /// open for whoever may see them.
    const IN_MENU: bool = true;

    /// Whether the panel's search looks among the resource's records, by the columns its own
    /// table searches. `false` keeps out of it a resource nobody looks for by name, or a table
    /// too large to search on every pause in typing. One out of the menu is never searched.
    const IN_SEARCH: bool = true;

    /// What a record is called in the panel: in the question before deleting it, in its form's
    /// title. By default the first of its `name`, `title`, `label`, `subject`, `reference`, `sku`
    /// or `email` columns that has text, else the first column with a unique index of its own
    /// that has text (an order's `number`), else its key; never one that `.allowed(..)` keeps
    /// from some users.
    fn title(record: &Self::Model) -> String {
        default_title(record)
    }

    /// A second line under a record's title where records of several resources are listed
    /// together, as in the panel's search: an order's customer, a user's email. None by default.
    fn description(_record: &Self::Model) -> Option<String> {
        None
    }

    /// The table. It arrives generated from the model; return it changed. Under
    /// `#[navis::resource]` the return type is written `Table<Product>`: the attribute adds the
    /// state the chain ends on, `impl Complete`.
    fn table(table: Table<Self::Model>) -> Table<Self::Model, impl crate::table::Complete> {
        table
    }

    /// The form, when the resource names an input struct. It arrives generated from that struct;
    /// return it changed. Under `#[navis::resource]` the return type is written
    /// `Form<Product>`: the attribute adds the state the chain ends on, `impl Complete`.
    fn form(form: Form<Self::Model>) -> Form<Self::Model, impl crate::form::Complete> {
        form
    }

    /// The actions on a record and on the selected records, besides the built-in delete. See
    /// [`crate::action`].
    fn actions(actions: Actions<Self::Model>) -> Actions<Self::Model> {
        actions
    }

    /// The related lists under a record's form. They arrive generated, one for each has-many,
    /// has-one, through or many-to-many relation the resource names in `relations(..)`, not for
    /// those the form writes, in `sync(..)` and `rows(..)`; return them changed. See
    /// [`Relations`]. Under `#[navis::resource]` the return type is written `Relations<Customer>`:
    /// the attribute adds the state the chain ends on, `impl Complete`.
    fn relations(relations: Relations<Self::Model>) -> Relations<Self::Model, impl crate::relation::cursor::Complete> {
        relations
    }

    /// The record's own page, read only. It arrives laid out like the form, or like the table
    /// for a resource without a form; name its values to lay it out another way, or say where it
    /// opens. See [`RecordView`]. [`Actions::without_view`] takes the page away. Under
    /// `#[navis::resource]` the return type is written `RecordView<Order>`: the attribute adds
    /// the state the chain ends on, `impl Complete`.
    fn view(view: RecordView<Self::Model>) -> RecordView<Self::Model, impl crate::record_view::Complete> {
        view
    }

    /// Blocks of your own on the resource's screens: in the header, above, below or beside
    /// the list, the create and edit pages and a record's page. See [`Screens`](crate::Screens).
    fn screens(screens: crate::Screens<Self::Model>) -> crate::Screens<Self::Model> {
        screens
    }
}

/// A resource added to the panel with `#[navis::resource]`.
#[doc(hidden)]
pub struct Registration {
    build: fn(&Around<'_>) -> Arc<dyn AnyResource>,
    /// The resource's model, and the relations it names.
    model: TypeId,
    declared: fn() -> Vec<RelationSpec>,
}

/// What a resource is built among: the resources the plugins add, each with its plugin's name,
/// and the changes to all.
struct Around<'a> {
    added: &'a [(&'static str, Registration)],
    adjusted: &'a [&'a Adjusted],
}

impl Around<'_> {
    /// Every resource of the panel, the application's own first.
    fn registrations(&self) -> impl Iterator<Item = (Option<&'static str>, &Registration)> {
        let own = inventory::iter::<Registration>().map(|own| (None, own));
        own.chain(self.added.iter().map(|(plugin, added)| (Some(*plugin), added)))
    }

    /// The relations the resource of `model` names, known before any resource is built: none when
    /// no resource shows it.
    fn declared_by(&self, model: TypeId) -> Vec<RelationSpec> {
        self.registrations()
            .find(|(_, registration)| registration.model == model)
            .map(|(_, registration)| (registration.declared)())
            .unwrap_or_default()
    }
}

impl Registration {
    #[must_use]
    pub const fn of<R: Queries + Access + Writes + Relating>() -> Self {
        Self {
            build: |around| Arc::new(Handle::<R>::new(around)),
            model: TypeId::of::<R::Model>(),
            declared: R::declared,
        }
    }
}

inventory::collect!(Registration);

/// A resource written with `#[navis::resource]`, for a panel of users of type `U`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a resource of a panel whose users are `{U}`",
    label = "not a resource of this panel",
    note = "a resource is marked `#[navis::resource]`, and its functions name the panel's own type of user"
)]
pub trait PanelResource<U>: Queries + Access + Writes + Relating {}

impl Info {
    /// The name of one record in `lang`, such as "Product", translated.
    pub(crate) fn label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        i18n.get(lang, &self.label, &[])
    }

    /// What creates a record, on buttons and as the new record's form's title: the phrase the
    /// panel's texts in `lang` give for "Create " and the label in lower case, such as
    /// "Create customer": "Створити клієнта"; else "New customer" in English, and in another
    /// language the label and "new record", which reads right whatever the label's gender:
    /// "Клієнт: новий запис".
    pub(crate) fn create_label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        let phrase = format!("Create {}", self.label.to_lowercase());
        i18n.own(lang, &phrase)
            .unwrap_or_else(|| self.with_label(i18n, lang, ":Label: new record", "New"))
    }

    /// What changes a picked record, on a picker's edit button: the phrase the panel's texts in
    /// `lang` give for "Edit " and the label in lower case, such as "Edit customer": "Kunden
    /// bearbeiten"; else "Edit customer" in English, and in another language the label and
    /// "edit": "Клієнт: редагування".
    pub(crate) fn edit_label(&self, i18n: &crate::i18n::I18n, lang: &str) -> String {
        let phrase = format!("Edit {}", self.label.to_lowercase());
        i18n.own(lang, &phrase)
            .unwrap_or_else(|| self.with_label(i18n, lang, ":Label: edit", "Edit"))
    }

    /// `text` with the label in `lang`; in English, where nobody reworded it, `verb` and the label.
    fn with_label(&self, i18n: &crate::i18n::I18n, lang: &str, text: &str, verb: &str) -> String {
        let label = self.label(i18n, lang);
        if crate::i18n::is_english(lang) && i18n.own(lang, text).is_none() {
            return format!("{verb} {}", in_sentence(&label));
        }
        i18n.get(lang, text, &[("label", label)])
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
    pub group: Option<MenuGroup>,
    pub sort: i32,
    pub under: Option<MenuParent>,
    pub in_menu: bool,
    pub in_search: bool,
    /// The model it shows, by its type, its name and the name a polymorphic relation's type
    /// column stores for it.
    pub model: TypeId,
    /// The resource's own type, as `#[navis::page(resource = ..)]` names it.
    pub resource: TypeId,
    pub model_name: &'static str,
    pub morph: &'static str,
}

/// Every resource of the application, by slug. A slug in another format, or one of the panel's
/// own pages, doesn't compile: `#[navis::resource]` checks it.
///
/// # Panics
///
/// When two resources have the same slug: the attribute sees one resource at a time. When one
/// `adjusted` isn't in the panel.
pub(crate) fn all(
    added: &[(&'static str, Registration)],
    adjusted: &[&Adjusted],
) -> BTreeMap<String, Arc<dyn AnyResource>> {
    let mut resources = BTreeMap::new();
    let around = Around { added, adjusted };
    for (plugin, registration) in around.registrations() {
        let resource = (registration.build)(&around);
        let slug = resource.info().slug.clone();
        let of = plugin.map_or_else(String::new, |name| format!(", one of them of the plugin `{name}`"));
        assert!(
            resources.insert(slug.clone(), resource).is_none(),
            "Navis: two resources have the address `{slug}`{of}; give one of them another `SLUG`"
        );
    }
    for one in adjusted {
        one.check(&resources);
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

/// A record's title when the resource gives none: a column that usually names a record, else the
/// table's first unique column, else the key, as `#12`.
fn default_title<M: Model + std::fmt::Debug>(record: &M) -> String {
    const NAMING: [&str; 7] = ["name", "title", "label", "subject", "reference", "sku", "email"];
    let text = |name: &str| {
        let column = M::META.columns.iter().find(|column| column.name == name)?;
        if crate::encrypted::holds(record, column) || crate::title::is_guarded::<M>(column.name) {
            return None;
        }
        match crate::table::cell::read((column.value)(record)).1? {
            crate::table::cell::CellValue::Text(text) if !text.trim().is_empty() => Some(text),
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

/// The last part of a type's path, without what it is generic over: `app::admin::OrderItems` is
/// `OrderItems`, and so is `app::admin::OrderItems<app::User>`.
pub(crate) fn short_name(path: &'static str) -> &'static str {
    let path = path.split('<').next().unwrap_or(path);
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

/// An English label inside a sentence: in lower case, but for words such as `API`.
fn in_sentence(label: &str) -> String {
    let word = |word: &str| {
        if word.chars().skip(1).any(char::is_uppercase) {
            word.to_owned()
        } else {
            word.to_lowercase()
        }
    };
    label.split(' ').map(word).collect::<Vec<_>>().join(" ")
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
            sort: 0,
            under: None,
            in_menu: true,
            in_search: true,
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

    #[test]
    fn a_label_in_a_sentence_keeps_its_abbreviations() {
        assert_eq!(super::in_sentence("Order line"), "order line");
        assert_eq!(super::in_sentence("API key"), "API key");
    }
}
