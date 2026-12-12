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
//!                 .allowed(|_: &PageContext<User>, product: &Product| product.status != Status::Archived)
//!                 .run(async |cx: RecordContext<User, Product>, stock: Inject<Stock>, restock: Restock| {
//!                     stock.add(cx.record(), restock.quantity).await?;
//!                     Ok(Done::notice(cx.text("Restocked")))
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
//! An action's closure is a handler, as a route's: it takes any of the framework's extractors
//! and the panel's contexts, in any order, then what the panel prepared for it by position (the
//! selected records of a bulk action, the record and the form of a field's action), and last,
//! when the action asks something, the application's `#[laravel::input]` struct. A row action's
//! record is in its `RecordContext`.
//!
//! An action is allowed where the resource's policy allows changing the record (`update`);
//! [`Action::policy`] names another method of a policy, [`Action::permission`] asks the
//! resource's policy for deleting instead, and [`Action::allowed`] narrows it for the user and
//! the record. A user who may not run an action doesn't see it, and the server asks again when it
//! is sent. Delete is an action like any other, built in: see [`Actions::without_delete`].
//!
//! An action whose closure takes an input struct last asks for it first: its form is generated
//! from the struct like a resource's, with the same validation and errors. An action that takes
//! long dispatches a queued job and answers at once:
//!
//! ```ignore
//! Action::new("Send the catalogue")
//!     .run_many(async |customers: Vec<Customer>| {
//!         let ids = customers.iter().map(|customer| customer.id).collect();
//!         SendCatalogue { customers: ids }.dispatch().await?;
//!         Ok(Done::notice("The catalogue is on its way"))
//!     })
//! ```

use std::any::{Any, TypeId};
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::{Ability, Authenticatable};
use laravel::axum::http::request::Parts;
use laravel::http::Request;
use laravel::model::{Column, Model};
use laravel::validation::{InvalidInput, ValidatesRequest};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::block::InputField;
use crate::form::{Complete, Form, FormSpec, NoItem};
use crate::icon::Icon;
use crate::page::PageContext;
use crate::table::Color;

mod handler;

pub use handler::{Asked, ByExtractors, ByInput, ByRecord, FormHandler, ManyHandler, RunHandler};

pub(crate) type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What an action's input became: the application's input struct, or what was wrong with it.
pub(crate) type Read = Arc<
    dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> + Send + Sync,
>;

/// A policy's answer about one record.
pub(crate) type Asks<M> = Arc<dyn for<'a> Fn(&'a Request, &'a M) -> Boxed<'a, laravel::Result<bool>> + Send + Sync>;

/// A policy's answer without a record, about the form for a new one.
pub(crate) type AsksNew = Arc<dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<bool>> + Send + Sync>;

/// What an action does when it runs, on one record or on several, with what it asked: its
/// closure, its arguments extracted from the request's parts.
pub(crate) type RunOne<M> =
    Arc<dyn Fn(Parts, M, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;
pub(crate) type RunMany<M> =
    Arc<dyn Fn(Parts, Vec<M>, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

pub(crate) type RunForm<M> =
    Arc<dyn Fn(Parts, Option<M>, Values<M>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

/// Whether the user of a request may run an action on a record.
pub(crate) type Allows<M> = Arc<dyn Fn(&Request, &M) -> laravel::Result<bool> + Send + Sync>;

/// The actions of a resource: its row actions and its bulk actions. Delete is built in.
pub struct Actions<M: Model> {
    pub(crate) row: Vec<Spec<M>>,
    pub(crate) bulk: Vec<Spec<M>>,
    pub(crate) delete: bool,
    /// Whether a record has its own page, read only, with the eye that opens it.
    pub(crate) view: bool,
    /// Whether the form for a new record and the form for a record are offered, where the
    /// resource has them.
    pub(crate) create: bool,
    pub(crate) edit: bool,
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
            create: true,
            edit: true,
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

    /// Without creating records: no "New" button, no form for a new record, nowhere else to
    /// create one from (a related list, a picker, [`Action::replicate`]), and its address answers
    /// as for a resource that has no such form. For a resource whose one `input = ..` would
    /// otherwise give it both forms. Who may create is the policy's or `allowed`'s to say.
    #[must_use]
    pub const fn without_create(mut self) -> Self {
        self.create = false;
        self
    }

    /// Without changing records: no edit button, no form for a record, and its address answers
    /// as for a resource that has no such form. For a resource whose one `input = ..` would
    /// otherwise give it both forms. Who may change a record is the policy's or `allowed`'s to
    /// say.
    #[must_use]
    pub const fn without_edit(mut self) -> Self {
        self.edit = false;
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
    /// Creating a record and viewing the one it copies: [`Action::replicate`].
    Replicate,
}

/// How an action runs, type-erased: on one record, on several, or from a form's field.
pub(crate) enum Run<M> {
    Missing,
    One(RunOne<M>),
    Many(RunMany<M>),
    Form(RunForm<M>),
    /// Opens the form for a new record filled from the record, but the columns named.
    Replicate(Vec<&'static str>),
}

/// An action, whatever it asks: what the panel keeps of an [`Action`].
pub(crate) struct Spec<M: Model> {
    /// What the action is called in code and in its address: `restock`, `mark-shipped`.
    pub name: String,
    /// What its button says, translated like any text.
    pub label: String,
    pub icon: Option<Icon>,
    pub color: Color,
    pub confirm: Option<String>,
    /// What running it does, said under its question.
    pub explain: Option<String>,
    /// The form of what the action asks, generated from its input struct.
    pub form: Option<FormSpec<M>>,
    pub read: Read,
    /// The input struct its closure takes, by type and name.
    pub input: Option<(TypeId, &'static str)>,
    pub allowed: Option<Allows<M>>,
    pub gate: Gate<M>,
    /// What allows a field's action in the form for a new record, besides the policy's `create`.
    pub gate_new: Option<AsksNew>,
    pub run: Run<M>,
    /// Where a row shows its button, when the action says.
    pub shown: Option<Shown>,
    /// Offered in the record's header too: [`Action::on_record`].
    pub on_record: bool,
}

/// Where a row, and the record's header, show an action's button: [`Action::shown`].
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
    /// The action's part of its address: its name in lower case with dashes, `mark-shipped`.
    /// Letters outside ASCII are left out; `new` refuses a name of none of them.
    pub(crate) fn slug(&self) -> String {
        let mut slug = String::new();
        for ch in self.name.chars() {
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

    /// Whether the user of `request` may run the action on `record`, as its `allowed` says.
    pub(crate) fn allows(&self, request: &Request, record: &M) -> laravel::Result<bool> {
        self.allowed
            .as_ref()
            .map_or(Ok(true), |allowed| allowed(request, record))
    }

    /// The same action, asking what its closure takes last, `asked`: a form generated from the
    /// input struct, unless `.input::<T>()` named the same one before.
    ///
    /// # Panics
    ///
    /// At start, when `.input::<T>()` named another input struct than the closure takes.
    fn asking(mut self, asked: Option<Asked>, run: &str) -> Self {
        match (self.input, asked) {
            (None, None) => {}
            (None, Some(asked)) => {
                self.form = Some(FormSpec::generated(asked.fields, None, vec![asked.name]));
                self.read = asked.read;
                self.input = Some((asked.id, asked.name));
            }
            (Some((named, _)), Some(asked)) if named == asked.id => {}
            (Some((_, named)), Some(asked)) => panic!(
                "Navis: the action `{}` names `{named}` with `.input::<T>()`, but its {run} takes `{}`; leave \
                 `.input::<T>()` out: the input struct is the closure's last argument",
                self.label, asked.name
            ),
            (Some((_, named)), None) => panic!(
                "Navis: the action `{}` names `{named}` with `.input::<T>()`, but its {run} takes no input \
                 struct; take it as the closure's last argument",
                self.label
            ),
        }
        self
    }

    /// What `run` is called in messages at start.
    pub(crate) const fn run_kind(&self) -> &'static str {
        match self.run {
            Run::Missing => "nothing",
            Run::One(_) => "`.run(..)`",
            Run::Many(_) => "`.run_many(..)`",
            Run::Form(_) => "`.run_form(..)`",
            Run::Replicate(_) => "`Action::replicate()`",
        }
    }
}

/// Something a user runs: on a record ([`Actions::row`]), on the selected records
/// ([`Actions::bulk`]), or from a form's field ([`Form::suffix_action`]). `I` is what it asks:
/// `()` for nothing, or [`WithInput<T>`] once its closure takes the input struct `T` last;
/// [`Replicate`] for [`Action::replicate`].
#[must_use = "an action does nothing until a resource lists it"]
pub struct Action<M: Model, I = ()> {
    spec: Spec<M>,
    input: PhantomData<fn() -> I>,
}

/// What an [`Action`] asks once its closure takes the application's input struct `T` last.
pub struct WithInput<T>(PhantomData<fn() -> T>);

/// What [`Action::replicate`] is: it asks nothing itself, the form for a new record does.
pub struct Replicate(());

fn nothing_asked<'a>(_: &'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> {
    Box::pin(async { Ok(Ok(Box::new(()) as Box<dyn Any + Send>)) })
}

impl<M: Model + Send + Sync + 'static> Action<M, ()> {
    /// An action named `name`, in Latin letters, digits and dashes: what it is called in code
    /// and in its address, unique among the resource's actions of its kind. Its button says the
    /// name in words, `restock` as "Restock", translated like any text, unless
    /// [`label`](Action::label) says otherwise.
    ///
    /// ```ignore
    /// Action::new("restock")                    // "Restock"
    /// Action::new("restock").label("Top up")    // "Top up"
    /// ```
    ///
    /// # Panics
    ///
    /// When the name has no Latin letter or digit, which its address is made of: name it in
    /// them and give the button any words with `.label(..)`.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(
            name.chars().any(|ch| ch.is_ascii_alphanumeric()),
            "Navis: the action `{name}` has no Latin letters in its name, which its address is made of; name it in Latin letters, `Action::new(\"restock\")`, and give its button any words with `.label(..)`"
        );
        Self {
            spec: Spec {
                label: caption_of(&name),
                name,
                icon: None,
                color: Color::Neutral,
                confirm: None,
                explain: None,
                form: None,
                read: Arc::new(nothing_asked),
                input: None,
                allowed: None,
                gate: Gate::Permission(Permission::Update),
                gate_new: None,
                run: Run::Missing,
                shown: None,
                on_record: false,
            },
            input: PhantomData,
        }
    }

    /// Asks for the application's `#[laravel::input]` struct `T` before running, as the closure
    /// given to [`run`](Action::run) does now when it takes a `T` last.
    ///
    /// # Panics
    ///
    /// At start, when the action already runs: `.input::<T>()` comes before `.run(..)`.
    #[deprecated(
        since = "0.4.0",
        note = "leave it out: the input struct is read from the last argument of `.run(..)`'s closure"
    )]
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
        Action {
            spec: self.spec.asking(Some(Asked::of::<T>()), "`.input::<T>()`"),
            input: PhantomData,
        }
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

    /// Runs from a form's field ([`Form::suffix_action`]). Its closure is a handler, as a
    /// route's: it takes any extractors, such as `PageContext<User>` or `Inject<Mailer>`, then
    /// the record being edited (none in the form for a new record) and what the form holds now.
    /// What it returns may set fields of the form, `Done::set(Product::sku, sku)`, which the user
    /// then saves or not.
    ///
    /// ```ignore
    /// Action::new("Generate a SKU").run_form(
    ///     async |cx: PageContext<User>, product: Option<Product>, form: Values<Product>| {
    ///         let prefix = form.text(Product::category).unwrap_or("SKU");
    ///         Ok(Done::set(Product::sku, format!("{prefix}-{}", cx.user().id)))
    ///     },
    /// )
    /// ```
    pub fn run_form<H, Args>(mut self, run: H) -> Self
    where
        H: FormHandler<M, Args>,
    {
        let run = Arc::new(run);
        self.spec.run = Run::Form(Arc::new(move |parts, record, values| {
            Arc::clone(&run).call(parts, record, values)
        }));
        self
    }
}

impl<M: Model + Send + Sync + 'static> Action<M, Replicate> {
    /// The built-in row action that copies a record, off until a resource lists it:
    ///
    /// ```ignore
    /// actions.row(Action::replicate().except([Post::slug]))
    /// ```
    ///
    /// It opens the form for a new record filled from the record's values in the form's fields,
    /// and saving it is creating a record like any other: the store's input struct checks it (a
    /// slug that must be unique says so under its field), the resource's `store` saves it, with
    /// the links of `sync(..)`, in one transaction. A file field starts empty: a copy never
    /// shares its source's files. Where the resource's `create` gives the new form values, the
    /// record's win for the fields it fills, and `create`'s fill the rest.
    ///
    /// It is offered where the user may create a record and see this one (the policy's or
    /// `allowed`'s `Create` and `View`), and [`allowed`](Action::allowed) may narrow it. Its
    /// button says "Duplicate" with a copy icon; [`on_record`](Action::on_record) offers it on
    /// the record's form too.
    pub fn replicate() -> Self {
        let mut spec = Action::<M, ()>::new("replicate")
            .label("Duplicate")
            .icon(Icon::Copy)
            .into_spec();
        spec.gate = Gate::Replicate;
        spec.run = Run::Replicate(Vec::new());
        Self {
            spec,
            input: PhantomData,
        }
    }

    /// Leaves these columns out of the copy: their fields start as in the form for a new record.
    /// The framework's word and shape: columns of one type as an array, of several as a tuple.
    ///
    /// ```ignore
    /// Action::replicate().except((Post::slug, Post::published_at))
    /// ```
    pub fn except(mut self, columns: impl laravel::model::Columns<M>) -> Self {
        if let Run::Replicate(except) = &mut self.spec.run {
            except.extend(columns.names());
        }
        self
    }
}

impl<M: Model + Send + Sync + 'static, T: Send + 'static> Action<M, WithInput<T>> {
    /// Changes the form of what the action asks: labels, help, sections, as a resource's form.
    /// It comes after [`run`](Action::run), whose closure's last argument, the input struct
    /// `T`, the form is generated from. It names `T`'s fields, with `#[derive(navis::Fields)]`
    /// on the struct:
    ///
    /// ```ignore
    /// .form(|form| form.field(Restock::note).helper("Kept with the delivery."))
    /// ```
    ///
    /// What only a resource's form does doesn't compile on it: a field's
    /// `suffix_action`/`prefix_action`, a `.block(..)` among the fields, `disabled` and the
    /// other places in the two forms, `create_in`, `edit_in`, `open_in`, `after_create`,
    /// `after_update`, `without_create_another` and the pickers' settings.
    pub fn form<C: Complete>(mut self, change: impl FnOnce(Form<M, NoItem, T>) -> Form<M, C, T>) -> Self {
        if let Some(form) = self.spec.form.take() {
            self.spec.form = Some(change(Form::at(form)).finished().checked());
        }
        self
    }
}

impl<M: Model + Send + Sync + 'static, I> Action<M, I> {
    /// Runs on one record. For a row action. Its closure is a handler, as a route's: it takes
    /// any extractors, in any order, such as `RecordContext<User, Product>`, which holds the
    /// record, the signed-in user and their language, or `Inject<Stock>`; and last, when the
    /// action asks something, the application's `#[laravel::input]` struct, whose form is
    /// generated from its fields like a resource's, with the same validation and errors. A field
    /// named like one of the model's columns starts with the record's value.
    ///
    /// ```ignore
    /// Action::new("Restock").run(async |cx: RecordContext<User, Product>, stock: Inject<Stock>, input: Restock| {
    ///     stock.add(cx.record(), input.amount).await?;
    ///     Ok(Done::notice(cx.text("Restocked")))
    /// })
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the deprecated `.input::<T>()` named another input struct than the
    /// closure takes.
    pub fn run<H, Args>(self, run: H) -> Action<M, H::Asks>
    where
        H: RunHandler<M, Args>,
    {
        let mut spec = self.spec.asking(H::asks(), "`.run(..)`");
        let run = Arc::new(run);
        spec.run = Run::One(Arc::new(move |parts, record, input| {
            Arc::clone(&run).call(parts, record, input)
        }));
        Action {
            spec,
            input: PhantomData,
        }
    }

    /// Runs once on all the selected records the user may run it on. For a bulk action. Its
    /// closure takes any extractors, such as `PageContext<User>`, then the records, and last,
    /// when the action asks something, the input struct, as [`run`](Action::run)'s does.
    ///
    /// ```ignore
    /// Action::new("Export").run_many(async |cx: PageContext<User>, products: Vec<Product>| {
    ///     Ok(Done::notice(format!("{} products for {}", products.len(), cx.user().name)))
    /// })
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the deprecated `.input::<T>()` named another input struct than the
    /// closure takes.
    pub fn run_many<H, Args>(self, run: H) -> Action<M, H::Asks>
    where
        H: ManyHandler<M, Args>,
    {
        let mut spec = self.spec.asking(H::asks(), "`.run_many(..)`");
        let run = Arc::new(run);
        spec.run = Run::Many(Arc::new(move |parts, records, input| {
            Arc::clone(&run).call(parts, records, input)
        }));
        Action {
            spec,
            input: PhantomData,
        }
    }

    /// What its button says in place of its name in words, translated like any text.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.spec.label = text.into();
        self
    }

    /// The icon beside the label, or alone where there is no room for the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.spec.icon = Some(icon);
        self
    }

    /// Where a row shows its button, whatever the table's
    /// [`row_actions`](crate::Table::row_actions) say: `.shown(Shown::Inline)` beside edit,
    /// `.shown(Shown::Menu)` in the row's "⋯" menu. The record's header does the same with an
    /// action offered there by [`on_record`](Action::on_record). On a phone every button but
    /// edit goes in the menu.
    pub fn shown(mut self, shown: Shown) -> Self {
        self.spec.shown = Some(shown);
        self
    }

    /// Offers a row action on the record itself too: in the header of the record's view page and
    /// view dialog, of its edit page and edit dialog, and of the pages the application wrote
    /// for it, beside Delete, or in
    /// their "⋯" menu when the record has more than one action; [`shown`](Action::shown) puts it
    /// in either place instead. It runs on that record and comes back to the page it was run
    /// from. Only a row action is offered on the record: a bulk action with `.on_record(true)`
    /// stops the panel at start.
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

    /// Allows the action only on the records this says yes to, for the user of the context:
    /// it shows only for them, and the server refuses it otherwise with a 403. The same word
    /// as a page's and a resource's `allowed`; a policy, if any, must allow it too. A field's
    /// action in the form for a new record has no record to ask about, so this isn't asked
    /// there: the policy's `create` is, and [`policy_for_new`](Action::policy_for_new) when the
    /// action names its own policy.
    ///
    /// ```ignore
    /// Action::new("Publish").allowed(|cx: &PageContext<User>, post: &Post| post.author_id == cx.user().id)
    /// ```
    pub fn allowed<U>(mut self, allowed: impl Fn(&PageContext<U>, &M) -> bool + Send + Sync + 'static) -> Self
    where
        U: Send + Sync + 'static,
    {
        self.spec.allowed = Some(Arc::new(move |request: &Request, record: &M| {
            let cx = crate::page::ErasedPage::current(request)?.typed::<U>()?;
            Ok(allowed(&cx, record))
        }));
        self
    }

    /// Shows the action only for the records this says yes to. The server asks again when it
    /// runs.
    #[deprecated(since = "0.4.0", note = "use `.allowed(..)`")]
    pub fn visible(mut self, visible: impl Fn(&M) -> bool + Send + Sync + 'static) -> Self {
        self.spec.allowed = Some(Arc::new(move |_: &Request, record: &M| Ok(visible(record))));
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
///
/// ```ignore
/// let category: Option<Category> = form.get(Product::category);
/// let letters = form.text(Product::name).unwrap_or_default();
/// ```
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

    /// What the field holds, read as its type: a column of the model, `Product::category`, or a
    /// field of the resource's input struct, `StoreProduct::note`. `None` when the form doesn't
    /// send it, sends it empty, or sends what isn't one: a field still being typed in may hold
    /// anything. A field of an `Option` gives `Option<Option<T>>`; `.flatten()` makes it one.
    #[must_use]
    pub fn get<X: FieldValue<M>>(&self, field: X) -> Option<X::Value>
    where
        X::Value: DeserializeOwned,
    {
        read_sent(self.values.get(field.name())?)
    }

    /// What the field of this column holds, as text; `None` when the form doesn't send it.
    #[must_use]
    pub fn text<T>(&self, column: Column<M, T>) -> Option<&str> {
        self.sent_text(column.name())
    }

    /// What the field of this name holds, as text, for a field that isn't a column.
    #[deprecated(
        since = "0.5.0",
        note = "derive `navis::Fields` on the input struct and read the field through it: `form.get(StoreProduct::note)`"
    )]
    #[must_use]
    pub fn text_named(&self, name: &str) -> Option<&str> {
        self.sent_text(name)
    }

    fn sent_text(&self, name: &str) -> Option<&str> {
        self.values.get(name).and_then(Value::as_str)
    }
}

/// A field [`Values::get`] reads, its value of type [`Value`](Self::Value): a column of the
/// model, `Product::category`, or a field of an input struct, `StoreProduct::note`, which
/// `#[derive(navis::Fields)]` names.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a field of a form of `{M}`",
    label = "not a field the form sends",
    note = "read a column of the model, `form.get(Product::category)`, or a field of the resource's input struct, `form.get(StoreProduct::note)`, with `#[derive(navis::Fields)]` on the struct"
)]
pub trait FieldValue<M> {
    /// What the field holds.
    type Value;

    /// Its name, as the form sends it.
    #[doc(hidden)]
    fn name(self) -> &'static str;
}

#[diagnostic::do_not_recommend]
impl<M, T> FieldValue<M> for Column<M, T> {
    type Value = T;

    fn name(self) -> &'static str {
        Column::name(&self)
    }
}

// The resource may save through two input structs, and `Values` is of the model only, so a field
// of another struct compiles; the form doesn't send it, and `get` gives `None`.
#[diagnostic::do_not_recommend]
impl<M, J, V> FieldValue<M> for InputField<J, V> {
    type Value = V;

    fn name(self) -> &'static str {
        InputField::name(self)
    }
}

/// A value a form sent, read as `T`: a text as it is, or a number, a flag or a list written in
/// it (a box ticked sends `1`); `None` when it is empty or isn't a `T`.
fn read_sent<T: DeserializeOwned>(sent: &Value) -> Option<T> {
    let Value::String(text) = sent else {
        return serde_json::from_value(sent.clone()).ok();
    };
    if text.is_empty() {
        return None;
    }
    let flag = match text.as_str() {
        "1" | "on" | "true" => Some(true),
        "0" | "off" | "false" => Some(false),
        _ => None,
    };
    serde_json::from_value(sent.clone())
        .or_else(|_| serde_json::from_str(text))
        .ok()
        .or_else(|| serde_json::from_value(Value::Bool(flag?)).ok())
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

/// A message an action leaves for the user, shown in the corner of the page it goes on to, its
/// title and its link's text translated by the panel's languages. A plain text is a notice of
/// [`Color::Success`]:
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

    /// A second line under it. Free text, which may be data, shown as it is written:
    /// `cx.text(..)` translates it.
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

/// An action's name in words: `mark-shipped` says "Mark shipped". A name written as words
/// already, as before names and labels were apart, says itself.
fn caption_of(name: &str) -> String {
    if !name
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return name.to_owned();
    }
    let words = name.replace(['-', '_'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => words,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::read_sent;

    #[derive(Debug, PartialEq, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Category {
        Rope,
        Hardware,
    }

    #[test]
    fn a_sent_value_is_read_as_its_fields_type() {
        let text = |text: &str| Value::String(text.to_owned());
        assert_eq!(read_sent::<String>(&text("12")), Some("12".to_owned()));
        assert_eq!(read_sent::<i64>(&text("12")), Some(12));
        assert_eq!(read_sent::<f64>(&text("1.5")), Some(1.5));
        assert_eq!(read_sent::<bool>(&text("1")), Some(true));
        assert_eq!(read_sent::<bool>(&text("0")), Some(false));
        assert_eq!(read_sent::<Category>(&text("rope")), Some(Category::Rope));
        assert_eq!(
            read_sent::<Option<Category>>(&text("hardware")),
            Some(Some(Category::Hardware))
        );
        assert_eq!(
            read_sent::<Vec<String>>(&json!(["a", "b"])),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(read_sent::<String>(&text("")), None);
        assert_eq!(read_sent::<i64>(&text("12a")), None);
        assert_eq!(read_sent::<Category>(&text("glue")), None);
    }
}
