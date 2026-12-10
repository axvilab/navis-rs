//! Actions: what a user runs on one record, on the selected records, or from a form's field.
//!
//! A resource lists its actions in `fn actions`. A row action runs on one record and sits with
//! the row's edit and delete; a bulk action runs on the selected rows and sits in the bar that
//! shows while rows are selected:
//!
//! ```ignore
//! fn actions(actions: Actions<Product>) -> Actions<Product> {
//!     actions
//!         .row(
//!             Action::new("Restock")
//!                 .icon(Icon::PackagePlus)
//!                 .input::<Restock>()
//!                 .visible(|product: &Product| product.status != Status::Archived)
//!                 .run(async |mut product: Product, restock: Restock| {
//!                     let stock = product.stock + restock.quantity;
//!                     product.update().stock(stock).await?;
//!                     Ok(Done::notice("Restocked"))
//!                 }),
//!         )
//!         .bulk(
//!             Action::new("Mark featured")
//!                 .icon(Icon::Star)
//!                 .confirm("Feature :count products?")
//!                 .run_many(async |products: Vec<Product>| {
//!                     for mut product in products {
//!                         product.update().is_featured(true).await?;
//!                     }
//!                     Ok(Done::notice("Featured"))
//!                 }),
//!         )
//! }
//! ```
//!
//! An action is allowed where the resource's policy allows changing the record (`update`);
//! [`Action::policy`] names another method of a policy, and [`Action::permission`] asks the
//! resource's policy for deleting instead. A user who may not run an action doesn't see it, and
//! the server asks again when it is sent. Delete is an action like any other, built in: see
//! [`Actions::without_delete`].
//!
//! An action that asks something names the application's own `#[laravel::input]` struct with
//! [`Action::input`]; its form is generated from the struct like a resource's, with the same
//! validation and errors. An action that takes long dispatches a queued job and answers at once:
//!
//! ```ignore
//! Action::new("Send the catalogue")
//!     .run_many(async |customers: Vec<Customer>| {
//!         let ids = customers.iter().map(|customer| customer.id).collect();
//!         SendCatalogue { customers: ids }.dispatch().await?;
//!         Ok(Done::notice("The catalogue is on its way"))
//!     })
//! ```

use std::any::Any;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::{Ability, Authenticatable};
use laravel::http::Request;
use laravel::model::{Column, Model};
use laravel::validation::{InvalidInput, ValidatesRequest, ValidationError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::form::Form;
use crate::icon::Icon;
use crate::table::Color;

pub(crate) type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What an action's input became: the application's input struct, or what was wrong with it.
pub(crate) type Read = Arc<
    dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> + Send + Sync,
>;

/// A policy's answer about one record.
pub(crate) type Asks<M> = Arc<dyn for<'a> Fn(&'a Request, &'a M) -> Boxed<'a, laravel::Result<bool>> + Send + Sync>;

/// A policy's answer without a record, about the form for a new one.
pub(crate) type AsksNew = Arc<dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<bool>> + Send + Sync>;

/// What an action does when it runs, on one record or on several, with what it asked.
pub(crate) type RunOne<M> = Arc<dyn Fn(M, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;
pub(crate) type RunMany<M> =
    Arc<dyn Fn(Vec<M>, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

pub(crate) type RunForm<M> = Arc<dyn Fn(Option<M>, Values<M>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

/// Whether an action shows for a record.
pub(crate) type Shows<M> = Arc<dyn Fn(&M) -> bool + Send + Sync>;

/// The actions of a resource: its row actions and its bulk actions. Delete is built in.
pub struct Actions<M: Model> {
    pub(crate) row: Vec<Spec<M>>,
    pub(crate) bulk: Vec<Spec<M>>,
    pub(crate) delete: bool,
    /// Whether a record has its own page, read only, with the eye that opens it.
    pub(crate) view: bool,
    /// The most records a bulk action runs on at once.
    pub(crate) bulk_limit: usize,
}

/// The most records a bulk action runs on at once unless the resource says otherwise: ten
/// times the largest page a user can select rows on.
pub(crate) const BULK_LIMIT: usize = 1000;

impl<M: Model> Actions<M> {
    pub(crate) const fn new() -> Self {
        Self {
            row: Vec::new(),
            bulk: Vec::new(),
            delete: true,
            view: true,
            bulk_limit: BULK_LIMIT,
        }
    }

    /// An action on one record, in the row's actions beside edit and delete. It runs with
    /// [`Action::run`].
    #[must_use]
    pub fn row<I>(mut self, action: Action<M, I>) -> Self {
        self.row.push(action.spec);
        self
    }

    /// An action on the selected rows, in the bar that shows while rows are selected. It runs
    /// with [`Action::run_many`].
    #[must_use]
    pub fn bulk<I>(mut self, action: Action<M, I>) -> Self {
        self.bulk.push(action.spec);
        self
    }

    /// The most selected records a bulk action runs on at once; a request with more is refused
    /// with a notice and runs on none. 1000 by default, more than a page of the table holds.
    ///
    /// # Panics
    ///
    /// At start, when it is 0.
    #[must_use]
    pub const fn bulk_limit(mut self, most: usize) -> Self {
        self.bulk_limit = most;
        self
    }

    /// Without the built-in delete, on rows, on the selected rows and in the edit form. Deleting
    /// is otherwise offered wherever the resource's policy allows it.
    #[must_use]
    pub const fn without_delete(mut self) -> Self {
        self.delete = false;
        self
    }

    /// Without the record's own page, read only, and the eye on rows that opens it: a click on a
    /// row opens the record's form instead. The page is otherwise offered wherever the
    /// resource's policy allows `view`.
    #[must_use]
    pub const fn without_view(mut self) -> Self {
        self.view = false;
        self
    }
}

/// Which of the resource's own policy methods allows an action, when it names no policy method
/// of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Permission {
    /// Changing the record: the policy's `update`, and `create` for a field's action in the form
    /// for a new record.
    #[default]
    Update,
    /// Deleting the record: the policy's `delete`.
    Delete,
}

/// What allows an action on a record.
pub(crate) enum Gate<M> {
    /// One of the resource's own policy methods.
    Permission(Permission),
    /// A policy method the action names.
    Policy(Asks<M>),
}

/// How an action runs, type-erased: on one record, on several, or from a form's field.
pub(crate) enum Run<M> {
    Missing,
    One(RunOne<M>),
    Many(RunMany<M>),
    Form(RunForm<M>),
}

/// An action, whatever it asks: what the panel keeps of an [`Action`].
pub(crate) struct Spec<M: Model> {
    pub label: String,
    pub icon: Option<Icon>,
    pub color: Color,
    pub confirm: Option<String>,
    /// What running it does, said under its question.
    pub explain: Option<String>,
    /// The form of what the action asks, generated from its input struct.
    pub form: Option<Form<M>>,
    pub read: Read,
    pub visible: Option<Shows<M>>,
    pub gate: Gate<M>,
    /// What allows a field's action in the form for a new record, besides the policy's `create`.
    pub gate_new: Option<AsksNew>,
    pub run: Run<M>,
    /// Where a row shows its button, when the action says.
    pub shown: Option<Shown>,
    /// Offered on the record's own form too: [`Action::on_record`].
    pub on_record: bool,
}

/// Where a row shows an action's button: [`Action::shown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Shown {
    /// A button of its own beside edit.
    Inline,
    /// An item of the row's "⋯" menu.
    Menu,
}

impl Shown {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Menu => "menu",
        }
    }
}

impl<M: Model> Spec<M> {
    /// The action's part of its address: its label in lower case with dashes, `mark-shipped`.
    /// Letters outside ASCII are left out; a label of none of them is `action`.
    pub(crate) fn slug(&self) -> String {
        let mut slug = String::new();
        for ch in self.label.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug = slug.trim_end_matches('-');
        if slug.is_empty() {
            "action".to_owned()
        } else {
            slug.to_owned()
        }
    }

    /// Whether the action shows for `record`.
    pub(crate) fn shows(&self, record: Option<&M>) -> bool {
        match (&self.visible, record) {
            (Some(visible), Some(record)) => visible(record),
            _ => true,
        }
    }

    /// What `run` is called in messages at start.
    pub(crate) const fn run_kind(&self) -> &'static str {
        match self.run {
            Run::Missing => "nothing",
            Run::One(_) => "`.run(..)`",
            Run::Many(_) => "`.run_many(..)`",
            Run::Form(_) => "`.run_form(..)`",
        }
    }
}

/// Something a user runs: on a record ([`Actions::row`]), on the selected records
/// ([`Actions::bulk`]), or from a form's field ([`Form::suffix_action`]). `I` is what it asks:
/// `()` for nothing, so it runs with the records alone, or [`WithInput<T>`] after
/// [`input::<T>()`](Action::input), so it runs with the records and a `T`.
#[must_use = "an action does nothing until a resource lists it"]
pub struct Action<M: Model, I = ()> {
    spec: Spec<M>,
    input: PhantomData<fn() -> I>,
}

/// What an [`Action`] asks once it names the application's input struct `T` with
/// [`Action::input`]: it runs with a `T` beside the records.
pub struct WithInput<T>(PhantomData<fn() -> T>);

fn nothing_asked<'a>(_: &'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> {
    Box::pin(async { Ok(Ok(Box::new(()) as Box<dyn Any + Send>)) })
}

impl<M: Model + Send + Sync + 'static> Action<M, ()> {
    /// An action with this label, which the panel's languages translate like any text.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            spec: Spec {
                label: label.into(),
                icon: None,
                color: Color::Neutral,
                confirm: None,
                explain: None,
                form: None,
                read: Arc::new(nothing_asked),
                visible: None,
                gate: Gate::Permission(Permission::Update),
                gate_new: None,
                run: Run::Missing,
                shown: None,
                on_record: false,
            },
            input: PhantomData,
        }
    }

    /// Asks for the application's `#[laravel::input]` struct `T` before running: a form
    /// generated from its fields, like a resource's, with its validation and errors. A field
    /// named like one of the model's columns starts with the record's value. Name it before
    /// [`run`](Action::run), which then receives a `T` beside the record.
    ///
    /// # Panics
    ///
    /// At start, when the action already runs: `.input::<T>()` comes before `.run(..)`.
    pub fn input<T>(self) -> Action<M, WithInput<T>>
    where
        T: DeserializeOwned + ValidatesRequest + Send + 'static,
    {
        assert!(
            matches!(self.spec.run, Run::Missing),
            "Navis: the action `{}` names its input after it runs; write `.input::<T>()` before {}",
            self.spec.label,
            self.spec.run_kind()
        );
        let fields = crate::form::probe::fields::<T>();
        Action {
            spec: Spec {
                form: Some(Form::generated(fields, None)),
                read: Arc::new(|request: &Request| {
                    Box::pin(async move {
                        match request.validate::<T>().await {
                            Ok(input) => Ok(Ok(Box::new(input) as Box<dyn Any + Send>)),
                            Err(ValidationError::Invalid(errors)) => Ok(Err(errors)),
                            Err(ValidationError::Failed(error)) => Err(error),
                        }
                    })
                }),
                ..self.spec
            },
            input: PhantomData,
        }
    }

    /// Runs on one record. For a row action.
    ///
    /// ```ignore
    /// Action::new("Archive").run(async |mut product: Product| {
    ///     product.update().status(Status::Archived).await?;
    ///     Ok(Done::notice("Archived"))
    /// })
    /// ```
    pub fn run<F, Fut>(mut self, run: F) -> Self
    where
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    {
        self.spec.run = Run::One(Arc::new(move |record, _| Box::pin(run(record))));
        self
    }

    /// Runs once on all the selected records the user may run it on. For a bulk action.
    pub fn run_many<F, Fut>(mut self, run: F) -> Self
    where
        F: Fn(Vec<M>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    {
        self.spec.run = Run::Many(Arc::new(move |records, _| Box::pin(run(records))));
        self
    }

    /// Allows a field's action in the form for a new record where this policy method, which
    /// takes only the user, allows it too, such as `.policy_for_new(ProductPolicy::create_sku)`.
    /// A field's action with its own [`policy`](Action::policy), which is about a record, is not
    /// offered in the form for a new record without one; any other is allowed there by the
    /// resource's policy's `create` alone.
    pub fn policy_for_new<U, Marker>(mut self, ability: impl Ability<U, (), Marker> + 'static) -> Self
    where
        U: Authenticatable + 'static,
        Marker: 'static,
    {
        self.spec.gate_new = Some(Arc::new(move |request: &Request| Box::pin(request.can(ability, ()))));
        self
    }

    /// Runs from a form's field ([`Form::suffix_action`]), with the record being edited (none in
    /// the form for a new record) and what the form holds now. What it returns may set fields
    /// of the form, `Done::set(Product::sku, sku)`, which the user then saves or not.
    pub fn run_form<F, Fut>(mut self, run: F) -> Self
    where
        F: Fn(Option<M>, Values<M>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    {
        self.spec.run = Run::Form(Arc::new(move |record, values| Box::pin(run(record, values))));
        self
    }
}

impl<M: Model + Send + Sync + 'static, T: Send + 'static> Action<M, WithInput<T>> {
    /// Changes the form of what the action asks: labels, help, sections, as a resource's form.
    pub fn form(mut self, change: impl FnOnce(Form<M>) -> Form<M>) -> Self {
        if let Some(form) = self.spec.form.take() {
            self.spec.form = Some(change(form).checked());
        }
        self
    }

    /// Runs on one record with what the action asked. For a row action.
    ///
    /// ```ignore
    /// Action::new("Restock")
    ///     .input::<Restock>()
    ///     .run(async |mut product: Product, restock: Restock| {
    ///         product.update().stock(product.stock + restock.quantity).await?;
    ///         Ok(Done::notice("Restocked"))
    ///     })
    /// ```
    pub fn run<F, Fut>(mut self, run: F) -> Self
    where
        F: Fn(M, T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    {
        self.spec.run = Run::One(Arc::new(move |record, input: Box<dyn Any + Send>| {
            match input.downcast::<T>() {
                Ok(input) => Box::pin(run(record, *input)),
                Err(_) => Box::pin(async { Err(laravel::abort(500)) }),
            }
        }));
        self
    }

    /// Runs once on all the selected records the user may run it on, with what the action
    /// asked. For a bulk action.
    pub fn run_many<F, Fut>(mut self, run: F) -> Self
    where
        F: Fn(Vec<M>, T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    {
        self.spec.run = Run::Many(Arc::new(move |records, input: Box<dyn Any + Send>| {
            match input.downcast::<T>() {
                Ok(input) => Box::pin(run(records, *input)),
                Err(_) => Box::pin(async { Err(laravel::abort(500)) }),
            }
        }));
        self
    }
}

impl<M: Model + Send + Sync + 'static, I> Action<M, I> {
    /// The icon beside the label, or alone where there is no room for the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.spec.icon = Some(icon);
        self
    }

    /// Where a row shows its button, whatever the table's
    /// [`row_actions`](crate::Table::row_actions) say: `.shown(Shown::Inline)` beside edit,
    /// `.shown(Shown::Menu)` in the row's "⋯" menu. On a phone every button but edit goes in
    /// the menu.
    pub fn shown(mut self, shown: Shown) -> Self {
        self.spec.shown = Some(shown);
        self
    }

    /// Offers a row action on the record's own form too: in the header of its edit page and of
    /// its edit dialog, beside Delete, or in their "⋯" menu when the record has more than one
    /// action. It runs on that record and comes back to the form's page.
    pub fn on_record(mut self, on: bool) -> Self {
        self.spec.on_record = on;
        self
    }

    /// The colour of its button: [`Color::Danger`] for what can't be undone.
    pub fn color(mut self, color: Color) -> Self {
        self.spec.color = color;
        self
    }

    /// Asks this question in the panel's dialog before running. `:title` is the record's title
    /// ("the new product" in the form for a new record, which has none yet) and `:count` the
    /// number of selected records (`"Refund :title?"`, `"Archive :count
    /// products?|..."` with the language's count forms). Without the script the question is a
    /// page of its own. An action with an input asks it above its form instead.
    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.spec.confirm = Some(question.into());
        self
    }

    /// What running it does, said under its question (the panel's own delete says the record
    /// goes for good).
    pub(crate) fn explain(mut self, text: impl Into<String>) -> Self {
        self.spec.explain = Some(text.into());
        self
    }

    /// Shows the action only for the records this says yes to. The server asks again when it
    /// runs.
    pub fn visible(mut self, visible: impl Fn(&M) -> bool + Send + Sync + 'static) -> Self {
        self.spec.visible = Some(Arc::new(visible));
        self
    }

    /// Allows the action where this policy method allows it for the record, such as
    /// `.policy(OrderPolicy::refund)`, a method of a `#[policy]` that takes the user and the
    /// record. Without it the resource's policy decides by [`Permission::Update`].
    pub fn policy<U, Marker>(mut self, ability: impl for<'r> Ability<U, &'r M, Marker> + 'static) -> Self
    where
        U: Authenticatable + 'static,
        Marker: 'static,
    {
        self.spec.gate = Gate::Policy(Arc::new(move |request: &Request, record: &M| {
            Box::pin(request.can(ability, record))
        }));
        self
    }

    /// Allows the action where the resource's own policy allows this, such as deleting.
    pub fn permission(mut self, permission: Permission) -> Self {
        self.spec.gate = Gate::Permission(permission);
        self
    }

    pub(crate) fn into_spec(self) -> Spec<M> {
        self.spec
    }
}

/// What a form holds when one of its fields' actions runs, as the user typed it.
pub struct Values<M> {
    values: Map<String, Value>,
    model: PhantomData<fn() -> M>,
}

impl<M> Values<M> {
    pub(crate) const fn new(values: Map<String, Value>) -> Self {
        Self {
            values,
            model: PhantomData,
        }
    }

    /// What the field of this column holds, as text; `None` when the form doesn't send it.
    #[must_use]
    pub fn text<T>(&self, column: Column<M, T>) -> Option<&str> {
        self.text_named(column.name())
    }

    /// What the field of this name holds, as text, for a field that isn't a column.
    #[must_use]
    pub fn text_named(&self, name: &str) -> Option<&str> {
        self.values.get(name).and_then(Value::as_str)
    }
}

/// How a notice looked before notices took a [`Color`] like the rest of the panel.
#[deprecated(since = "0.3.0", note = "use `Color`: `Notice::new(..).color(Color::Info)`")]
#[allow(deprecated)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum Tone {
    /// It worked.
    #[default]
    Success,
    /// Something to know.
    Info,
    /// It worked, but something needs a look.
    Warning,
    /// It didn't work.
    Danger,
}

/// A message an action leaves for the user, shown in the corner of the page it goes on to and
/// translated by the panel's languages. A plain text is a notice of [`Color::Success`]:
///
/// ```ignore
/// Ok(Done::notice("Restocked"))
/// Ok(Done::notice(Notice::new("Archived").color(Color::Info).body("Archived products stay out of the shop.")))
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Notice {
    pub(crate) title: String,
    pub(crate) color: Color,
    pub(crate) body: Option<String>,
    pub(crate) icon: Option<crate::Icon>,
    pub(crate) closes_after: Option<std::time::Duration>,
    pub(crate) stays_open: bool,
    pub(crate) link: Option<(String, String)>,
    pub(crate) size: Option<crate::Size>,
}

impl Notice {
    /// A notice with this text, good news by default.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            title: text.into(),
            color: Color::Success,
            body: None,
            icon: None,
            closes_after: None,
            stays_open: false,
            link: None,
            size: None,
        }
    }

    /// Its colour: good news, [`Color::Success`], goes after a while, as do
    /// [`Color::Info`], [`Color::Primary`] and [`Color::Neutral`]; [`Color::Warning`] and
    /// [`Color::Danger`] stay until they are closed.
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// How it looks, as notices said it before they took a [`Color`].
    #[deprecated(since = "0.3.0", note = "use `.color(Color::..)`")]
    #[allow(deprecated)]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.color = match tone {
            Tone::Success => Color::Success,
            Tone::Info => Color::Info,
            Tone::Warning => Color::Warning,
            Tone::Danger => Color::Danger,
        };
        self
    }

    /// A second line under it.
    pub fn body(mut self, text: impl Into<String>) -> Self {
        self.body = Some(text.into());
        self
    }

    /// An icon of its own, in place of its colour's.
    pub const fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Closes by itself after this long, whatever its colour.
    pub const fn closes_after(mut self, after: std::time::Duration) -> Self {
        self.closes_after = Some(after);
        self.stays_open = false;
        self
    }

    /// Stays until it is closed, whatever its colour.
    pub const fn stays_open(mut self) -> Self {
        self.stays_open = true;
        self.closes_after = None;
        self
    }

    /// A link inside it, such as "Open the order".
    pub fn link(mut self, label: impl Into<String>, url: impl Into<String>) -> Self {
        self.link = Some((label.into(), url.into()));
        self
    }

    /// How big it is: [`Size::Large`](crate::Size) for a notice that must be read.
    pub const fn size(mut self, size: crate::Size) -> Self {
        self.size = Some(size);
        self
    }

    /// Shows it to whoever this request is for: on the page it draws, or, when it goes back
    /// somewhere, on the next one. Works from anywhere in a request of the panel: a page, a
    /// form's `submit`, the blocks of a screen, or code they call.
    pub fn send(self) {
        let mut sent: Vec<crate::shell::Notice> = laravel::context::get_hidden(SENT_KEY).unwrap_or_default();
        sent.push(self.stored());
        laravel::context::add_hidden(SENT_KEY, sent);
    }

    /// The notice as a session or a request keeps it, its texts not yet translated.
    pub(crate) fn stored(&self) -> crate::shell::Notice {
        crate::shell::Notice {
            title: self.title.clone(),
            body: self.body.clone(),
            color: self.color,
            icon: self.icon.and_then(|icon| icon.name().map(str::to_owned)),
            closes_after: self
                .closes_after
                .map(|after| u64::try_from(after.as_millis()).unwrap_or(u64::MAX)),
            stays_open: self.stays_open,
            link: self.link.clone(),
            size: self.size.map(|size| size.as_str().to_owned()),
        }
    }
}

/// Where a request keeps the notices sent during it.
pub(crate) const SENT_KEY: &str = "navis.notices";

/// The notices sent during this request, taken: each is shown once.
pub(crate) fn take_sent() -> Vec<crate::shell::Notice> {
    let sent: Vec<crate::shell::Notice> = laravel::context::get_hidden(SENT_KEY).unwrap_or_default();
    if !sent.is_empty() {
        laravel::context::forget_hidden(SENT_KEY);
    }
    sent
}

impl From<&str> for Notice {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Notice {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// What an action did: a notice to show, a page to go to, or values for the form's fields.
#[derive(Debug, Default)]
#[must_use]
pub struct Done {
    pub(crate) notice: Option<Notice>,
    pub(crate) redirect: Option<String>,
    pub(crate) set: Vec<(&'static str, Value)>,
    /// From a field's action: what is wrong with what the form holds, by field.
    pub(crate) invalid: Vec<(&'static str, String)>,
}

impl Done {
    /// Back where the action was run, with this notice: a text, or a [`Notice`] with its tone
    /// and a second line. The table shows the action's result in place.
    pub fn notice(notice: impl Into<Notice>) -> Self {
        Self {
            notice: Some(notice.into()),
            ..Self::default()
        }
    }

    /// Goes on to this address instead, such as the page of what the action made. With
    /// [`and_notice`](Self::and_notice) the next page of the panel shows a notice too.
    pub fn redirect(url: impl Into<String>) -> Self {
        Self {
            redirect: Some(url.into()),
            ..Self::default()
        }
    }

    /// A notice besides going on, or besides the fields set: `Done::redirect(url).and_notice("Created")`.
    pub fn and_notice(mut self, notice: impl Into<Notice>) -> Self {
        self.notice = Some(notice.into());
        self
    }

    /// From a field's action: the form's field of this column holds `value` now, as if the user
    /// had typed it. Nothing is saved until the user saves the form. The value is the column's,
    /// as the record holds it: cents for a `.money_minor(..)` field, which shows them in whole
    /// units as it shows the record's.
    pub fn set<M, T: Serialize>(column: Column<M, T>, value: impl Into<T>) -> Self {
        Self::default().and_set(column, value)
    }

    /// Another field the action fills.
    pub fn and_set<M, T: Serialize>(mut self, column: Column<M, T>, value: impl Into<T>) -> Self {
        let value = serde_json::to_value(value.into()).unwrap_or(Value::Null);
        self.set.push((column.name(), value));
        self
    }

    /// From a field's action that can't run on what the form holds: the form comes back with
    /// `message` under the field of this column, as a broken rule does, and nothing else
    /// changes. The message is text or the id of one of the application's messages.
    ///
    /// ```ignore
    /// let Some(category) = form.text(Product::category) else {
    ///     return Ok(Done::invalid(Product::category, "Choose a category first."));
    /// };
    /// ```
    pub fn invalid<M, T>(column: Column<M, T>, message: impl Into<String>) -> Self {
        Self::default().and_invalid(column, message)
    }

    /// Another field with something wrong.
    pub fn and_invalid<M, T>(mut self, column: Column<M, T>, message: impl Into<String>) -> Self {
        self.invalid.push((column.name(), message.into()));
        self
    }
}

/// A value an action set, as a form's field writes it: text, `1` or `0` for a box to tick.
pub(crate) fn as_typed(value: &Value) -> Value {
    match value {
        Value::Null => Value::String(String::new()),
        Value::Bool(flag) => Value::String(if *flag { "1" } else { "0" }.to_owned()),
        Value::Number(number) => Value::String(number.to_string()),
        Value::String(_) | Value::Array(_) | Value::Object(_) => value.clone(),
    }
}
