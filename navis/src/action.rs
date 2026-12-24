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
//!                 .allowed(|cx: &RecordContext<User, Product>| cx.record().status != Status::Archived)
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

use std::any::Any;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::{Ability, Authenticatable};
use laravel::axum::http::request::Parts;
use laravel::http::Request;
use laravel::model::{Column, Model};
use laravel::str::Str;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::block::InputField;
use crate::form::{Complete, FieldsCheck, Form, FormSpec, NoItem, Place};
use crate::icon::Icon;
use crate::page::{Doing, RecordContext};
use crate::refusal::{Answer, both, decided, is_plain};
use crate::table::Color;
use crate::user::{PanelUser, UserType};
use crate::window::Window;

mod handler;
pub mod kind;

pub use handler::{Asked, ByExtractors, ByInput, FormHandler, ManyHandler, RunHandler};
use kind::{
    BulkAction, BulkReady, FieldReady, Gated, NotRun, RowAction, RowReady, TakesGate, TakesPolicyForNew,
    TakesRowOptions, TakesRun, TakesRunForm, TakesRunMany, Ungated,
};

pub(crate) type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What an action's input became: the application's input struct, or what was wrong with it.
pub(crate) type Read = Arc<
    dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> + Send + Sync,
>;

/// A policy's answer about one record.
pub(crate) type Asks<M> = Arc<dyn for<'a> Fn(&'a Request, &'a M) -> Boxed<'a, laravel::Result<Answer>> + Send + Sync>;

/// A policy's answer without a record, about the form for a new one.
pub(crate) type AsksNew = Arc<dyn for<'a> Fn(&'a Request) -> Boxed<'a, laravel::Result<Answer>> + Send + Sync>;

/// What an action does when it runs, on one record or on several, with what it asked: its
/// closure, its arguments extracted from the request's parts.
pub(crate) type RunOne<M> =
    Arc<dyn Fn(Parts, M, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;
pub(crate) type RunMany<M> =
    Arc<dyn Fn(Parts, Vec<M>, Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

pub(crate) type RunForm<M> =
    Arc<dyn Fn(Parts, Option<M>, Values<M>) -> Boxed<'static, laravel::Result<Done>> + Send + Sync>;

/// Whether the user of a request may run an action on a record, doing to it what the action is
/// allowed as.
pub(crate) type Allows<M> = Arc<dyn Fn(&Request, &M, Doing) -> laravel::Result<Answer> + Send + Sync>;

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
    conditional!();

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

    /// An action on one record, in the row's actions beside edit and delete: one given
    /// [`Action::run`], or [`Action::replicate`].
    #[must_use]
    pub fn row<A: RowAction<M>>(mut self, action: A) -> Self {
        self.row.push(action.finished().0);
        self
    }

    /// An action on the selected rows, in the bar that shows while rows are selected: one given
    /// [`Action::run_many`].
    #[must_use]
    pub fn bulk<A: BulkAction<M>>(mut self, action: A) -> Self {
        self.bulk.push(action.finished().0);
        self
    }

    /// The most records a bulk action runs on at once, 1000 by default: the selected rows, or
    /// every record the list matches, which the bar offers up to this many. A request with more is
    /// refused with a notice and runs on none. They are all read into memory, and a policy that
    /// asks the database asks it for each.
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
    /// Making a copy of the record: the policy's `create`, and `view` of the record copied, as
    /// [`Action::replicate`] and the address [`url::replicate`](crate::url::replicate) opens.
    Replicate,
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
    /// Opens the form for a new record filled from the record, but the columns named.
    Replicate(Vec<&'static str>),
    /// Goes to the address the record gives.
    Link(Link<M>),
}

/// Where a row action's [`link`](Action::link) leads for a record.
pub(crate) type Link<M> = Arc<dyn Fn(&M) -> String + Send + Sync>;

/// An action, whatever it asks: what the panel keeps of an [`Action`].
pub(crate) struct Spec<M: Model> {
    /// What the action is called in code and in its address: `restock`, `mark-shipped`.
    pub name: String,
    /// What its button says, translated like any text.
    pub label: String,
    pub icon: Option<Icon>,
    pub color: Color,
    pub confirm: Option<String>,
    /// What running it does, said under its question or its window's heading.
    pub explain: Option<String>,
    /// How the window of its form looks, when the action says.
    pub window: Option<Window>,
    /// Where its form opens.
    pub place: Place,
    /// The form of what the action asks, generated from its input struct.
    pub form: Option<FormSpec<M>>,
    pub read: Read,
    /// The same input struct's check for a Precognition request.
    pub check: Option<FieldsCheck>,
    pub allowed: Option<Allows<M>>,
    pub gate: Gate<M>,
    /// What allows a field's action in the form for a new record, besides the policy's `create`.
    pub gate_new: Option<AsksNew>,
    pub run: Run<M>,
    /// Where a row shows its button, when the action says.
    pub shown: Option<Shown>,
    /// Offered in the record's header too: [`Action::on_record`].
    pub on_record: bool,
    /// The types of user its closure's contexts, `allowed` and policy are written for, which
    /// the panel checks at start against its own.
    pub users: Vec<UserType>,
    /// What its closure takes besides the context, such as the parent of a related list.
    pub needs: Vec<crate::parent::Need>,
}

/// Where a row, and the record's header, show an action's button: [`Action::shown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Shown {
    /// A button of its own beside the menu.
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

/// An action's or a tab's part of its address: its name in lower case with dashes, `mark-shipped`. Letters
/// outside ASCII are left out; `Action::new` refuses a name of none of them.
pub(crate) fn slug_of(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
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

impl<M: Model> Spec<M> {
    /// The action's part of its address.
    pub(crate) fn slug(&self) -> String {
        slug_of(&self.name)
    }

    /// What the action does to a record, as it is allowed: deleting it for an action allowed as
    /// deleting is, else changing it.
    pub(crate) const fn doing(&self) -> Doing {
        if matches!(self.gate, Gate::Permission(Permission::Delete)) {
            Doing::Delete
        } else {
            Doing::Update
        }
    }

    /// Whether the user of `request` may run the action on `record`, as its `allowed` says.
    pub(crate) fn allows(&self, request: &Request, record: &M) -> laravel::Result<Answer> {
        self.allowed
            .as_ref()
            .map_or_else(|| Ok(Answer::allow()), |allowed| allowed(request, record, self.doing()))
    }

    /// The same action, asking what its closure takes last, `asked`: a form generated from the
    /// input struct.
    fn asking(mut self, asked: Option<Asked>) -> Self {
        if let Some(asked) = asked {
            self.form = Some(FormSpec::generated(asked.fields, None, vec![asked.name]));
            self.read = asked.read;
            self.check = Some(asked.check);
        }
        self
    }
}

/// The name of a row action of the resource `R`, for a button elsewhere that runs it
/// ([`Button::action`](crate::block::Button::action)), such as "Undo" in a notice. Define it
/// once, as a `const`, and name it in both places, so a misspelt name doesn't compile:
///
/// ```ignore
/// pub const UNARCHIVE: ActionName<Orders> = ActionName::new("unarchive");
///
/// actions.row(Action::new(UNARCHIVE).run(unarchive))
/// Button::action(UNARCHIVE, cx.record()).label("Undo")
/// ```
///
/// An action named in one place only needs none: `Action::new("refund")`.
pub struct ActionName<R> {
    name: &'static str,
    resource: PhantomData<fn() -> R>,
}

impl<R: crate::Resource> ActionName<R> {
    /// The name, as [`Action::new`] takes it: in Latin letters, digits and dashes.
    ///
    /// # Panics
    ///
    /// When the name has no Latin letter or digit; a `const` then doesn't compile.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        let bytes = name.as_bytes();
        let mut at = 0;
        while at < bytes.len() && !bytes[at].is_ascii_alphanumeric() {
            at += 1;
        }
        assert!(
            at < bytes.len(),
            "Navis: an action's name has no Latin letters, which its address is made of; name it in them, `ActionName::new(\"restock\")`"
        );
        Self {
            name,
            resource: PhantomData,
        }
    }

    /// The action's part of its address.
    pub(crate) fn slug(self) -> String {
        slug_of(self.name)
    }
}

impl<R> Clone for ActionName<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for ActionName<R> {}

impl<R> std::fmt::Debug for ActionName<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ActionName").field(&self.name).finish()
    }
}

impl<R> From<ActionName<R>> for String {
    fn from(name: ActionName<R>) -> Self {
        name.name.to_owned()
    }
}

/// Something a user runs: on a record ([`Actions::row`]), on the selected records
/// ([`Actions::bulk`]), or from a form's field ([`Form::suffix_action`]). Which of them it is
/// is decided by its run, and is part of its type, `K` ([`kind`]): `.run(..)` makes a row
/// action, `.run_many(..)` a bulk action and `.run_form(..)` a field's action. An option of one
/// kind exists only on that kind, and a resource or a form takes only the kind it shows, so a
/// mix-up doesn't compile. `I` is what it asks: `()` for nothing, or [`WithInput<T>`] once its
/// closure takes the input struct `T` last; [`Replicate`] for [`Action::replicate`]. `G` is
/// whether it names what allows it yet ([`kind::Ungated`], [`kind::Gated`]).
#[must_use = "an action does nothing until a resource lists it"]
pub struct Action<M: Model, K = NotRun, I = (), G = Ungated> {
    spec: Spec<M>,
    kind: PhantomData<fn() -> K>,
    input: PhantomData<fn() -> I>,
    gate: PhantomData<fn() -> G>,
}

/// An action as a resource or a form keeps it, whatever its kind was.
#[doc(hidden)]
pub struct Finished<M: Model>(pub(crate) Spec<M>);

/// What an [`Action`] asks once its closure takes the application's input struct `T` last.
pub struct WithInput<T>(PhantomData<fn() -> T>);

/// What [`Action::replicate`] is: it asks nothing itself, the form for a new record does.
pub struct Replicate(());

fn nothing_asked<'a>(_: &'a Request) -> Boxed<'a, laravel::Result<Result<Box<dyn Any + Send>, InvalidInput>>> {
    Box::pin(async { Ok(Ok(Box::new(()) as Box<dyn Any + Send>)) })
}

impl<M: Model + Send + Sync + 'static> Action<M> {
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
    #[track_caller]
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(
            name.chars().any(|ch| ch.is_ascii_alphanumeric()),
            "Navis: the action `{name}` has no Latin letters in its name, which its address is made of; name it in Latin letters, `Action::new(\"restock\")`, and give its button any words with `.label(..)`"
        );
        Self::of(Spec {
            label: caption_of(&name),
            name,
            icon: None,
            color: Color::Neutral,
            confirm: None,
            explain: None,
            window: None,
            place: Place::Modal,
            form: None,
            read: Arc::new(nothing_asked),
            check: None,
            allowed: None,
            gate: Gate::Permission(Permission::Update),
            gate_new: None,
            run: Run::Missing,
            shown: None,
            on_record: false,
            users: Vec::new(),
            needs: Vec::new(),
        })
    }
}

impl<M: Model + Send + Sync + 'static> Action<M, RowReady, Replicate, Gated> {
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
        let mut spec = Action::<M>::new("replicate")
            .label("Duplicate")
            .icon(Icon::Copy)
            .into_spec();
        spec.gate = Gate::Permission(Permission::Replicate);
        spec.run = Run::Replicate(Vec::new());
        Self::of(spec)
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

impl<M: Model + Send + Sync + 'static, K, T: Send + 'static, G> Action<M, K, WithInput<T>, G> {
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
    /// other places in the two forms, `create_in`, `edit_in`, `open_in`, `window` (both are the
    /// action's own), `after_create`, `after_update`, `without_create_another` and the pickers'
    /// settings.
    pub fn form<C: Complete>(mut self, change: impl FnOnce(Form<M, NoItem, T>) -> Form<M, C, T>) -> Self {
        if let Some(form) = self.spec.form.take() {
            self.spec.form = Some(change(Form::at(form)).finished().checked());
        }
        self
    }

    /// How the window of the action's form looks: its width, its heading, what it says under it.
    /// After [`run`](Action::run), as [`form`](Action::form) is; an action that asks for nothing
    /// opens no window of its own, so it doesn't compile on one.
    ///
    /// ```ignore
    /// .window(Window::new().heading("Refund :title").width(Width::Wide).icon(Icon::Wallet))
    /// ```
    pub fn window(mut self, window: Window) -> Self {
        self.spec.window = Some(window);
        self
    }

    /// Where the action's form opens: a dialog, [`Place::Modal`], by default, a drawer, or a page
    /// of its own, which has an address and the browser's back button. Without the script it is
    /// a page whatever this says. A bulk action on so many records that their keys don't fit in
    /// an address opens in a dialog instead of on a page.
    pub fn open_in(mut self, place: Place) -> Self {
        self.spec.place = place;
        self
    }
}

impl<M: Model + Send + Sync + 'static, K, I, G> Action<M, K, I, G> {
    conditional!();

    /// The same action in another state.
    const fn of(spec: Spec<M>) -> Self {
        Self {
            spec,
            kind: PhantomData,
            input: PhantomData,
            gate: PhantomData,
        }
    }

    /// Leads to an address of the record, a row action, for [`Actions::row`]: a click goes
    /// there, as a link does, where the action is allowed. The address is any `String` or a
    /// [`url`](crate::url) of the panel:
    ///
    /// ```ignore
    /// Action::new("copy")
    ///     .label("Duplicate")
    ///     .permission(Permission::Replicate)
    ///     .link(|post: &Post| url::replicate::<Posts>(post).except([Post::slug]))
    /// ```
    pub fn link<A: Into<String>>(self, link: impl Fn(&M) -> A + Send + Sync + 'static) -> Action<M, RowReady, (), G>
    where
        K: TakesRun,
    {
        let mut spec = self.spec;
        spec.run = Run::Link(Arc::new(move |record| link(record).into()));
        Action::of(spec)
    }

    /// Runs on one record: a row action, for [`Actions::row`]. Its closure is a handler, as a
    /// route's: it takes any extractors, in any order, such as `RecordContext<User, Product>`,
    /// which holds the record, the signed-in user and their language, or `Inject<Stock>`; and
    /// last, when the action asks something, the application's `#[laravel::input]` struct, whose
    /// form is generated from its fields like a resource's, with the same validation and errors.
    /// A field named like one of the model's columns starts with the record's value.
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
    /// At start, when the closure takes the model itself as an argument: the record comes in
    /// its `RecordContext`.
    #[track_caller]
    pub fn run<H, Args>(self, run: H) -> Action<M, RowReady, H::Asks, G>
    where
        K: TakesRun,
        H: RunHandler<M, Args>,
    {
        // A `#[model]` is an extractor of its own for any state, read from the address, and
        // Rust can't bound an argument by "isn't `M`", so a closure of the bare record compiles;
        // it would fail on every run, so it stops the application at start instead.
        assert!(
            !H::takes_the_model(),
            "Navis: the row action `{}` takes `{model}` as an argument of its own, which isn't the record it runs on; take `RecordContext<User, {model}>` and `cx.record()`",
            self.spec.label,
            model = M::META.name,
        );
        let mut spec = self.spec.asking(H::asks());
        spec.users.extend(H::users());
        spec.needs = H::needs();
        let run = Arc::new(run);
        spec.run = Run::One(Arc::new(move |parts, record, input| {
            Arc::clone(&run).call(parts, record, input)
        }));
        Action::of(spec)
    }

    /// Runs once on all the selected records the user may run it on: a bulk action, for
    /// [`Actions::bulk`]. Its closure takes any extractors, such as `PageContext<User>`, then the
    /// records, and last, when the action asks something, the input struct, as
    /// [`run`](Action::run)'s does.
    ///
    /// ```ignore
    /// Action::new("Export").run_many(async |cx: PageContext<User>, products: Vec<Product>| {
    ///     Ok(Done::notice(format!("{} products for {}", products.len(), cx.user().name)))
    /// })
    /// ```
    pub fn run_many<H, Args>(self, run: H) -> Action<M, BulkReady, H::Asks, G>
    where
        K: TakesRunMany,
        H: ManyHandler<M, Args>,
    {
        let mut spec = self.spec.asking(H::asks());
        spec.users.extend(H::users());
        spec.needs = H::needs();
        let run = Arc::new(run);
        spec.run = Run::Many(Arc::new(move |parts, records, input| {
            Arc::clone(&run).call(parts, records, input)
        }));
        Action::of(spec)
    }

    /// Runs from a form's field: a field's action, for [`Form::suffix_action`]. Its closure is a
    /// handler, as a route's: it takes any extractors, such as `PageContext<User>` or
    /// `Inject<Mailer>`, then the record being edited (none in the form for a new record) and
    /// what the form holds now. It returns what it [`Filled`] in: fields of the form,
    /// `Filled::set(Product::sku, sku)`, which the user then saves or not, or what is wrong with
    /// what the form holds.
    ///
    /// ```ignore
    /// Action::new("Generate a SKU").run_form(
    ///     async |cx: PageContext<User>, product: Option<Product>, form: Values<Product>| {
    ///         let prefix = form.text(Product::category).unwrap_or("SKU");
    ///         Ok(Filled::set(Product::sku, format!("{prefix}-{}", cx.user().id)))
    ///     },
    /// )
    /// ```
    pub fn run_form<H, Args>(mut self, run: H) -> Action<M, FieldReady, I, G>
    where
        K: TakesRunForm,
        H: FormHandler<M, Args>,
    {
        self.spec.users.extend(H::users());
        self.spec.needs = H::needs();
        let run = Arc::new(run);
        self.spec.run = Run::Form(Arc::new(move |parts, record, values| {
            Arc::clone(&run).call(parts, record, values)
        }));
        Action::of(self.spec)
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

    /// A row action's: where a row shows its button, whatever the table's
    /// [`row_actions`](crate::Table::row_actions) say: `.shown(Shown::Inline)` beside the menu,
    /// `.shown(Shown::Menu)` in the row's "⋯" menu. The record's header does the same with an
    /// action offered there by [`on_record`](Action::on_record). On a phone every button but
    /// edit goes in the menu.
    pub fn shown<Then>(mut self, shown: Shown) -> Action<M, Then, I, G>
    where
        K: TakesRowOptions<Then = Then>,
    {
        self.spec.shown = Some(shown);
        Action::of(self.spec)
    }

    /// A row action's: offers it on the record itself too, in the header of the record's view
    /// page and view dialog, of its edit page and edit dialog, and of the pages the application
    /// wrote for it, beside Delete, or in their "⋯" menu when the record has more than one
    /// action; [`shown`](Action::shown) puts it in either place instead. It runs on that record
    /// and comes back to the page it was run from.
    pub fn on_record<Then>(mut self) -> Action<M, Then, I, G>
    where
        K: TakesRowOptions<Then = Then>,
    {
        self.spec.on_record = true;
        Action::of(self.spec)
    }

    /// A field's action's: allows it in the form for a new record where this policy method,
    /// which takes only the user, allows it too, such as
    /// `.policy_for_new(ProductPolicy::create_sku)`. A field's action with its own
    /// [`policy`](Action::policy), which is about a record, is not offered in the form for a new
    /// record without one; any other is allowed there by the resource's policy's `create` alone.
    pub fn policy_for_new<U, Marker, Then>(
        mut self,
        ability: impl Ability<U, (), Marker> + 'static,
    ) -> Action<M, Then, I, G>
    where
        K: TakesPolicyForNew<Then = Then>,
        U: Authenticatable + 'static,
        Marker: 'static,
    {
        self.spec.users.push(UserType::of::<U>());
        self.spec.gate_new = Some(Arc::new(move |request: &Request| {
            Box::pin(decided(request, ability, ()))
        }));
        Action::of(self.spec)
    }

    /// The colour of its button: [`Color::Danger`] for what can't be undone.
    pub fn color(mut self, color: Color) -> Self {
        self.spec.color = color;
        self
    }

    /// Asks this question in the panel's dialog before running. `:title` is the record's title
    /// ("the new product" in the form for a new record, which has none yet) and `:count` the
    /// number of selected records (`"Refund :title?"`, `"Archive :count
    /// products?|..."` with the language's count forms); `:label` and `:plural` the resource's
    /// names. Without the script the question is a page of its own. An action with an input
    /// asks it above its form instead.
    ///
    /// # Panics
    ///
    /// At start, when the question names another placeholder, or one its kind doesn't fill:
    /// `:count` on a field's action, `:title` on a bulk action.
    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.spec.confirm = Some(question.into());
        self
    }

    /// What running it does, said under its question, or under its window's heading when it asks
    /// for something without one: `"The customer gets the money in three to five days."`. It is
    /// translated like any text and takes the question's placeholders. An action that runs at
    /// once, with neither a question nor a form, shows it nowhere.
    ///
    /// # Panics
    ///
    /// At start, when it names a placeholder its kind doesn't fill, as [`confirm`](Action::confirm).
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.spec.explain = Some(text.into());
        self
    }

    /// Allows the action only on the records this says yes to: it shows only for them, and the
    /// server refuses it otherwise with a 403. The same word and the same context as a record
    /// page's `allowed`: the record's `RecordContext`, by reference, whose `operation()` says
    /// `Delete` for an action allowed as deleting is and `Update` otherwise. A policy, if any,
    /// must allow it too, and so must an `allowed` given before. A field's action in the form for
    /// a new record has no record to ask about, so this isn't asked there: the policy's `create`
    /// is, and [`policy_for_new`](Action::policy_for_new) when the action names its own policy.
    ///
    /// ```ignore
    /// Action::new("Publish").allowed(|cx: &RecordContext<User, Post>| cx.record().author_id == cx.user().id)
    /// ```
    ///
    /// It answers `bool`, or the framework's `laravel::auth::Access`, as a policy method may:
    /// refused with `Access::deny("Nothing has been paid yet")` the button shows disabled and
    /// says why, where a plain `false` leaves it out.
    ///
    /// # Panics
    ///
    /// At start, when `U` isn't the panel's type of user.
    pub fn allowed<U: PanelUser, A: Into<laravel::auth::Access>>(
        mut self,
        allowed: impl Fn(&RecordContext<U, M>) -> A + Send + Sync + 'static,
    ) -> Self {
        self.spec.users.push(UserType::of::<U>());
        let before = self.spec.allowed.take();
        self.spec.allowed = Some(Arc::new(move |request: &Request, record: &M, doing: Doing| {
            let before = match &before {
                Some(before) => before(request, record, doing)?,
                None => Answer::allow(),
            };
            if is_plain(&before) {
                return Ok(before);
            }
            // The context holds its record: the row is lent to it as a copy.
            let cx = crate::page::ErasedPage::current(request)?.about_record::<U, M>(record.clone(), doing)?;
            Ok(both(before, allowed(&cx).into()))
        }));
        self
    }

    /// Allows the action where this policy method allows it for the record, such as
    /// `.policy(OrderPolicy::refund)`, a method of a `#[policy]` that takes the user and the
    /// record. Without it, or [`permission`](Action::permission), the resource's policy decides
    /// by [`Permission::Update`]. An action names one of the two, once.
    pub fn policy<U, Marker>(
        mut self,
        ability: impl for<'r> Ability<U, &'r M, Marker> + 'static,
    ) -> Action<M, K, I, Gated>
    where
        G: TakesGate,
        U: Authenticatable + 'static,
        Marker: 'static,
    {
        self.spec.users.push(UserType::of::<U>());
        self.spec.gate = Gate::Policy(Arc::new(move |request: &Request, record: &M| {
            Box::pin(decided(request, ability, record))
        }));
        Action::of(self.spec)
    }

    /// Allows the action where the resource's own policy allows this, such as deleting. An
    /// action names this or a [`policy`](Action::policy), once.
    pub fn permission(mut self, permission: Permission) -> Action<M, K, I, Gated>
    where
        G: TakesGate,
    {
        self.spec.gate = Gate::Permission(permission);
        Action::of(self.spec)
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
        self.values.get(column.name()).and_then(Value::as_str)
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

/// A message an action leaves for the user, shown in the corner of the page it goes on to, its
/// title and its link's text translated by the panel's languages. A plain text is a notice of
/// [`Color::Success`]:
///
/// ```ignore
/// Ok(Done::notice("Restocked"))
/// Ok(Done::notice(Notice::new("Archived").color(Color::Info).body("Archived products stay out of the shop.")))
/// ```
///
/// `S` is how it goes away: [`Plain`], by itself or when it is closed, or [`Following`] a batch
/// of queued jobs, from [`progress`](Notice::progress) on.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Notice<S = Plain> {
    pub(crate) title: String,
    pub(crate) color: Color,
    pub(crate) body: Option<String>,
    pub(crate) markdown: bool,
    pub(crate) icon: Option<crate::Icon>,
    pub(crate) closes_after: Option<std::time::Duration>,
    pub(crate) stays_open: bool,
    pub(crate) link: Option<(String, String)>,
    /// Its buttons, each as its block is drawn from.
    pub(crate) actions: Vec<Value>,
    pub(crate) size: Option<crate::Size>,
    pub(crate) batch: Option<Box<crate::progress::Follow>>,
    state: PhantomData<fn() -> S>,
}

/// A [`Notice`] that tells something and goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plain(());

/// A [`Notice`] that follows a batch of queued jobs: see [`Notice::progress`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Following(());

impl Notice {
    /// A notice with this text, good news by default.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            title: text.into(),
            color: Color::Success,
            body: None,
            markdown: false,
            icon: None,
            closes_after: None,
            stays_open: false,
            link: None,
            actions: Vec::new(),
            size: None,
            batch: None,
            state: PhantomData,
        }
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

    /// Follows this batch of the framework's queue: the notice stays, with a bar and how many of
    /// the batch's jobs have run, comes back on the next page, and turns into the news of how
    /// the batch ended:
    ///
    /// ```ignore
    /// let batch = queue::batch(letters).allow_failures().await?;
    /// Ok(Done::notice(Notice::new("Sending the newsletter").progress(batch).then("The newsletter is sent")))
    /// ```
    ///
    /// Only the user it is shown to may ask about the batch. Its colour, icon, link and buttons
    /// are those of the good news at the end; when some of the jobs failed, or the batch was
    /// stopped, the notice says so instead, and stays until it is closed. The batch needs the
    /// tables of the framework's `queue::tables!()` migration and a running worker.
    pub fn progress(self, batch: laravel::queue::BatchId) -> Notice<Following> {
        Notice {
            batch: Some(Box::new(crate::progress::Follow::new(batch))),
            ..self.in_state()
        }
    }

    /// Keeps it for `user`, in the list of the panel's [bell](crate::Panel::bell), until they have read
    /// it. Works from anywhere: a form's handler, a queued job, a command.
    ///
    /// ```ignore
    /// let notice = Notice::new("New order").body(&order.number).link("Open", url::record::<Orders>(&order));
    /// for manager in &managers {
    ///     notice.keep_for(manager).await?;
    /// }
    /// ```
    ///
    /// The notice's title leads where its link does. A notice that was read is kept for 30 days, one
    /// that wasn't for 90. The table is made by [`notices_table!`](crate::notices_table).
    ///
    /// # Errors
    ///
    /// When the database can't be written to, such as when the table isn't there.
    pub async fn keep_for<U: crate::PanelUser>(&self, user: &U) -> laravel::Result<()> {
        crate::bell::keep(user, &self.written()).await
    }
}

impl Notice<Following> {
    /// What its title says once every job has run well, in place of "1,200 done" under the
    /// title it has.
    pub fn then(mut self, text: impl Into<String>) -> Self {
        if let Some(follow) = &mut self.batch {
            follow.then = Some(text.into());
        }
        self
    }

    /// A "Stop" button in it, which asks first and then cancels the batch: its jobs that
    /// haven't started never run, and what is done stays done.
    pub fn cancellable(mut self) -> Self {
        if let Some(follow) = &mut self.batch {
            follow.cancellable = true;
        }
        self
    }
}

impl From<Notice<Following>> for Notice {
    fn from(notice: Notice<Following>) -> Self {
        notice.in_state()
    }
}

impl<S> Notice<S> {
    conditional!();

    fn in_state<T>(self) -> Notice<T> {
        Notice {
            title: self.title,
            color: self.color,
            body: self.body,
            markdown: self.markdown,
            icon: self.icon,
            closes_after: self.closes_after,
            stays_open: self.stays_open,
            link: self.link,
            actions: self.actions,
            size: self.size,
            batch: self.batch,
            state: PhantomData,
        }
    }

    /// Its colour: good news, [`Color::Success`], goes after a while, as do
    /// [`Color::Info`], [`Color::Primary`] and [`Color::Neutral`]; [`Color::Warning`] and
    /// [`Color::Danger`] stay until they are closed, and so does a notice with
    /// [`actions`](Self::actions).
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// A second line under it. Free text, which may be data, shown as it is written:
    /// `cx.text(..)` translates it.
    pub fn body(mut self, text: impl Into<String>) -> Self {
        self.body = Some(text.into());
        self.markdown = false;
        self
    }

    /// What is under it as Markdown, in place of [`body`](Self::body): bold, lists, links, code.
    ///
    /// ```ignore
    /// Notice::new("Products imported").markdown("**9,988** saved, **12** to fix:\n\n- 8 without a price\n- 4 with a taken SKU")
    /// ```
    ///
    /// The panel lets no script or style through, so it may hold what a user wrote.
    pub fn markdown(mut self, text: impl Into<String>) -> Self {
        self.body = Some(text.into());
        self.markdown = true;
        self
    }

    /// An icon of its own, in place of its colour's.
    pub const fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A link inside it, such as "Open the order".
    pub fn link(mut self, label: impl Into<String>, url: impl Into<String>) -> Self {
        self.link = Some((label.into(), url.into()));
        self
    }

    /// Buttons under its text: links, and buttons that run an action on a record, such as
    /// "Undo":
    ///
    /// ```ignore
    /// Notice::new("Archived").actions([Button::action(UNARCHIVE, cx.record()).label("Undo")])
    /// ```
    ///
    /// They are small, outlined and neutral unless a button says otherwise. The notice then
    /// stays until it is closed or the user goes on to another page, so there is time to press
    /// one; [`closes_after`](Self::closes_after) says otherwise.
    pub fn actions(mut self, buttons: impl IntoIterator<Item = crate::block::Button>) -> Self {
        self.actions = buttons.into_iter().map(crate::block::Button::in_notice).collect();
        self
    }

    /// How big it is: [`Size::Large`](crate::Size) for a notice that must be read.
    pub const fn size(mut self, size: crate::Size) -> Self {
        self.size = Some(size);
        self
    }

    /// Shows it to whoever this request is for: on the page it draws, or, when it goes back
    /// somewhere, on the next one. Works from anywhere in a request of the panel: a page, a
    /// form's handler, the blocks of a screen, or code they call.
    pub fn send(self) {
        let mut sent = sent();
        sent.push(self.stored());
        laravel::context::add_hidden(SENT_KEY, sent);
    }

    /// The notice as a session or a request keeps it, its texts not yet translated. One that
    /// follows a batch is remembered for the user's next pages too.
    pub(crate) fn stored(&self) -> crate::shell::Notice {
        let stored = self.written();
        if stored.batch.is_some() {
            crate::progress::remember(&stored);
        }
        stored
    }

    /// [`stored`](Self::stored), with nothing remembered.
    fn written(&self) -> crate::shell::Notice {
        crate::shell::Notice {
            title: self.title.clone(),
            body: self.body.clone(),
            markdown: self.markdown,
            color: self.color,
            icon: self.icon.and_then(|icon| icon.name().map(str::to_owned)),
            closes_after: self
                .closes_after
                .map(|after| u64::try_from(after.as_millis()).unwrap_or(u64::MAX)),
            stays_open: self.stays_open,
            link: self.link.clone(),
            actions: self.actions.clone(),
            size: self.size.map(|size| size.as_str().to_owned()),
            batch: self.batch.as_deref().cloned(),
        }
    }
}

/// Where a request keeps the notices sent during it.
pub(crate) const SENT_KEY: &str = "navis.notices";

/// The notices sent so far during this request.
pub(crate) fn sent() -> Vec<crate::shell::Notice> {
    laravel::context::get_hidden(SENT_KEY).unwrap_or_default()
}

/// The notices sent during this request, taken: each is shown once.
pub(crate) fn take_sent() -> Vec<crate::shell::Notice> {
    let sent = sent();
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

/// What an action did: a notice to show, or a page to go to. A field's action answers with
/// [`Filled`].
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

    /// A notice besides going on: `Done::redirect(url).and_notice("Created")`.
    pub fn and_notice(mut self, notice: impl Into<Notice>) -> Self {
        self.notice = Some(notice.into());
        self
    }
}

/// What a field's action ([`Action::run_form`]) did to the form: fields it filled in, which
/// the user then saves or not, or what is wrong with what the form holds, and a notice.
///
/// ```ignore
/// Ok(Filled::set(Product::sku, sku).and_set(Product::status, Status::Draft))
/// Ok(Filled::invalid(Product::category, "Choose a category first."))
/// ```
///
/// A [`Done`] converts into it, so a field's action may still answer with
/// `Done::notice(..)` or `Done::redirect(..)`.
#[derive(Debug, Default)]
#[must_use]
pub struct Filled(Done);

impl Filled {
    /// The form's field of this column holds `value` now, as if the user had typed it. Nothing
    /// is saved until the user saves the form. The value is the column's, as the record holds
    /// it: cents for a `.money_minor(..)` field, which shows them in whole units as it shows the
    /// record's.
    pub fn set<M, T: Serialize>(column: Column<M, T>, value: impl Into<T>) -> Self {
        Self::default().and_set(column, value)
    }

    /// Another field the action fills.
    pub fn and_set<M, T: Serialize>(mut self, column: Column<M, T>, value: impl Into<T>) -> Self {
        let value = serde_json::to_value(value.into()).unwrap_or(Value::Null);
        self.0.set.push((column.name(), value));
        self
    }

    /// The action can't run on what the form holds: the form comes back with `message` under
    /// the field of this column, as a broken rule does, and nothing else changes. The message
    /// is text or the id of one of the application's messages.
    ///
    /// ```ignore
    /// let Some(category) = form.text(Product::category) else {
    ///     return Ok(Filled::invalid(Product::category, "Choose a category first."));
    /// };
    /// ```
    pub fn invalid<M, T>(column: Column<M, T>, message: impl Into<String>) -> Self {
        Self::default().and_invalid(column, message)
    }

    /// Another field with something wrong.
    pub fn and_invalid<M, T>(mut self, column: Column<M, T>, message: impl Into<String>) -> Self {
        self.0.invalid.push((column.name(), message.into()));
        self
    }

    /// A notice and nothing filled in.
    pub fn notice(notice: impl Into<Notice>) -> Self {
        Self(Done::notice(notice))
    }

    /// A notice besides the fields filled in: `Filled::set(..).and_notice("Generated")`.
    pub fn and_notice(self, notice: impl Into<Notice>) -> Self {
        Self(self.0.and_notice(notice))
    }

    /// What the panel does with it.
    pub(crate) fn into_done(self) -> Done {
        self.0
    }
}

impl From<Done> for Filled {
    fn from(done: Done) -> Self {
        Self(done)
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
    name.replace(['-', '_'], " ").upper_first()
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
