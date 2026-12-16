//! The application's own pages of the panel, built of [blocks](crate::block), with no HTML:
//!
//! ```ignore
//! use navis::block::{Grid, Section, Stat};
//! use navis::{Columns, Icon, MenuGroup, Page, PageContext};
//!
//! pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Receipt);
//!
//! #[navis::page(icon = Icon::ChartBar, group = SALES, allowed = can_see_reports)]
//! async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
//!     let orders = Order::query().count().await?;
//!     Ok(Page::new("Reports")
//!         .add(Grid::new(Columns::Three).add(Stat::new("Orders", orders))))
//! }
//!
//! fn can_see_reports(cx: &PageContext<User>) -> bool {
//!     cx.user().is_admin
//! }
//! ```
//!
//! The page is at `/admin/reports`, in the menu under its group, after the group's resources
//! unless its `sort` says otherwise, for the users `allowed` lets in; anyone else gets a 403. Its
//! address and its name in the menu come from the function's name unless `slug` and `label` say
//! otherwise.
//!
//! Captions are translated by the panel's languages as the page is drawn: its title and
//! description, and the headings, labels and descriptions of its blocks. Values and free text,
//! such as a `Text`'s content or a detail's value, are shown as they are written: `cx.text(..)`
//! translates them.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::axum::http::request::Parts;

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

use crate::Icon;
use crate::block::{Badge, Block};
use crate::i18n::I18n;
use crate::look::Width;
use crate::parent::{FoundOriginal, FoundParent};
use crate::resource::{AnyResource, Operation, Record};
use crate::state::{Extract, InPageForm, extract};
use crate::user::PanelUser;

/// What `cx.date(..)` writes as a day: a [`Date`] as it is, or a [`Timestamp`] as the day it
/// falls on in the panel's time zone.
pub trait IntoDate {
    /// The day, on `zone`'s clock for a moment.
    fn into_date(self, zone: &TimeZone) -> Date;
}

impl IntoDate for Date {
    fn into_date(self, _zone: &TimeZone) -> Date {
        self
    }
}

impl IntoDate for Timestamp {
    fn into_date(self, zone: &TimeZone) -> Date {
        zone.to_datetime(self).date()
    }
}

/// What a page knows about the request it answers. Every handler of the panel may take it: a
/// page, a page form's handler, a resource's handlers, an action's closure, the blocks of a
/// resource's screens and a badge in the menu; an `allowed` without a record takes it by
/// reference. `U` is the panel's type of user.
pub struct PageContext<U: PanelUser> {
    user: Arc<U>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
    zone: TimeZone,
}

impl<U: PanelUser> PageContext<U> {
    /// The signed-in user.
    pub fn user(&self) -> &U {
        &self.user
    }

    /// The language the page is shown in, such as `uk`.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// A value of the page's address: `?month=2026-12` gives `query("month")`.
    pub fn query(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `text` in the user's language, from the application's translations, as the panel
    /// translates its resources' words and the captions of pages: for free text, such as a
    /// `Text`'s content, and for a caption put together with a value.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(&self.lang, text, &[])
    }

    /// An amount of money as the user's language writes it, in the currency's own decimals,
    /// as a table's money columns show it: `cx.money(2061.5, Currency::USD)` is `$2,061.50`.
    pub fn money(&self, amount: f64, currency: crate::Currency) -> String {
        crate::format::Formats::new(&self.lang).money(amount, currency.code())
    }

    /// A number as the user's language writes it, with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        crate::format::Formats::new(&self.lang).number(value, decimals)
    }

    /// A date as the user's language writes it, as a table's date columns show it:
    /// `cx.date(date(2026, 1, 5))` is `Jan 5, 2026`. A moment gives its day on the panel's time
    /// zone's clock: `cx.date(order.placed_at)`.
    pub fn date(&self, date: impl IntoDate) -> String {
        crate::format::Formats::new(&self.lang).date(date.into_date(&self.zone))
    }

    /// A moment as the user's language writes it, to the minute, on the panel's time zone's
    /// clock, as a table's date-time columns show it: `Jan 5, 2026, 4:09 PM`.
    pub fn date_time(&self, moment: Timestamp) -> String {
        crate::format::Formats::new(&self.lang).date_time(self.zone.to_datetime(moment), false)
    }
}

/// What a page of one record knows: the page's context, and the record, read through its
/// resource's scope and allowed by its policy's `view`. Only a handler about one record of `M`
/// takes it: a record's page and its form's handler, a resource's `edit`, `update` and `destroy`,
/// a row action's closure and the blocks of a resource's edit page and record's page; anywhere
/// else it doesn't compile ([`state`](crate::state)). An `allowed` about one record, a record
/// page's or an action's, takes it by reference.
pub struct RecordContext<U: PanelUser, M> {
    page: PageContext<U>,
    record: M,
    doing: Doing,
}

impl<U: PanelUser, M> RecordContext<U, M> {
    /// The record the page is about.
    pub fn record(&self) -> &M {
        &self.record
    }

    /// What the request does to the record, as the policy names it: `View` on a record's page,
    /// in its form's handler and its blocks; `Update` in `edit`, `update`, the edit page's blocks
    /// and an action; `Delete` in `destroy` and an action allowed as deleting is
    /// (`.permission(Permission::Delete)`).
    /// Never `ViewAny` or `Create`, which are about no record.
    pub fn operation(&self) -> Operation<'_, M> {
        match self.doing {
            Doing::View => Operation::View(&self.record),
            Doing::Update => Operation::Update(&self.record),
            Doing::Delete => Operation::Delete(&self.record),
        }
    }

    /// The record itself, to change and save it: `cx.into_record().update()..`.
    pub fn into_record(self) -> M {
        self.record
    }
}

impl<U: PanelUser, M> std::ops::Deref for RecordContext<U, M> {
    type Target = PageContext<U>;

    fn deref(&self) -> &PageContext<U> {
        &self.page
    }
}

/// What a request does to the record of its [`RecordContext`]: the operations about one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    View,
    Update,
    Delete,
}

/// A page: its title, a line under it, buttons in its header and its blocks.
#[derive(Clone, Debug)]
#[must_use]
pub struct Page {
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) actions: Vec<Block>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) width: Option<Width>,
}

impl Page {
    conditional!();

    /// A page with this title, translated as it is drawn.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            actions: Vec::new(),
            blocks: Vec::new(),
            width: None,
        }
    }

    /// A line under the title.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Blocks in the page's header, at its end, such as buttons.
    pub fn actions(mut self, blocks: impl IntoIterator<Item = impl Into<Block>>) -> Self {
        self.actions.extend(blocks.into_iter().map(Into::into));
        self
    }

    /// A block of the page, under the ones before it.
    #[allow(clippy::should_implement_trait, reason = "adds a block, as the page builder reads")]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    /// How wide the page's content grows, in place of the panel's: `Narrow` is 64 rem,
    /// `Medium` 72, `Wide` 80, `Full` the whole window, or a [`Length`](crate::Length).
    pub fn width(mut self, width: impl Into<Width>) -> Self {
        self.width = Some(width.into());
        self
    }
}

/// A page's context before it is known whose user it carries: what the panel puts into the
/// request's extensions for a page's extractors to read.
#[doc(hidden)]
#[derive(Clone)]
pub struct ErasedPage {
    user: Arc<dyn Any + Send + Sync>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
    zone: TimeZone,
    /// The record of a record's page, taken by the first `RecordContext` that asks.
    record: Arc<Mutex<Option<Box<dyn Any + Send + Sync>>>>,
    /// What a row action does to its record, which its `RecordContext` says.
    doing: Doing,
}

impl ErasedPage {
    pub(crate) fn new(
        user: Arc<dyn Any + Send + Sync>,
        lang: String,
        query: Vec<(String, String)>,
        (i18n, zone): (Arc<I18n>, TimeZone),
    ) -> Self {
        Self {
            user,
            lang,
            query,
            i18n,
            zone,
            record: Arc::new(Mutex::new(None)),
            doing: Doing::View,
        }
    }

    /// The same context, about `record`.
    pub(crate) fn about(mut self, record: Box<dyn Any + Send + Sync>) -> Self {
        self.record = Arc::new(Mutex::new(Some(record)));
        self
    }

    /// The same context in `parts`, about `record`: what an action's closure takes it from.
    pub(crate) fn put_record<M: Send + Sync + 'static>(parts: &mut Parts, record: M) -> laravel::Result<()> {
        let page = Self::of(parts)?;
        parts.extensions.insert(page.about(Box::new(record)));
        Ok(())
    }

    /// The context in `parts` as a row action's that does `doing` to its record.
    pub(crate) fn put_doing(parts: &mut Parts, doing: Doing) -> laravel::Result<()> {
        let page = Self::of(parts)?;
        parts.extensions.insert(Self { doing, ..page });
        Ok(())
    }

    /// The context of the visit `request` belongs to, as the panel remembered it on letting the
    /// user in: what the `allowed` of an action, a column or a field is asked with.
    pub(crate) fn current(request: &laravel::http::Request) -> laravel::Result<Self> {
        request
            .extension::<Arc<Visiting>>()
            .and_then(|visiting| visiting.0.lock().unwrap_or_else(PoisonError::into_inner).clone())
            .ok_or_else(|| laravel::Error::msg("Navis: an `allowed` is asked only in a request of the panel"))
    }

    /// `text` in the visit's language.
    pub(crate) fn text(&self, text: &str) -> String {
        self.i18n.get(&self.lang, text, &[])
    }

    /// Remembers this context as the one of the visit `request` belongs to.
    pub(crate) fn remember(self, request: &laravel::http::Request) {
        if let Some(visiting) = request.extension::<Arc<Visiting>>() {
            *visiting.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(self);
        }
    }

    /// The context the panel put into the request's extensions.
    pub(crate) fn of(parts: &Parts) -> laravel::Result<Self> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            laravel::Error::msg(
                "Navis: a `PageContext` or `RecordContext` is taken only by a page of the panel, `#[navis::page]`",
            )
        })
    }

    /// The context of a page written for users of type `U`.
    ///
    /// # Errors
    ///
    /// When the panel's users are of another type, which the panel refuses at start.
    pub fn typed<U: PanelUser>(self) -> laravel::Result<PageContext<U>> {
        let user = self
            .user
            .downcast::<U>()
            .map_err(|_| laravel::Error::msg("Navis: a page was written for another type of user"))?;
        Ok(PageContext {
            user,
            lang: self.lang,
            query: self.query,
            i18n: self.i18n,
            zone: self.zone,
        })
    }

    /// The context of a page of one record of type `M`, written for users of type `U`, that
    /// does `doing` to the record, or what the context says when `None`: a row action's.
    ///
    /// # Errors
    ///
    /// When the panel's users or the resource's records are of another type, which the panel
    /// refuses at start.
    pub(crate) fn typed_record<U: PanelUser, M: Send + Sync + 'static>(
        self,
        doing: Option<Doing>,
    ) -> laravel::Result<RecordContext<U, M>> {
        let doing = doing.unwrap_or(self.doing);
        let record = self.take_record()?;
        self.about_record(record, doing)
    }

    /// The record of a record's page, for the first that asks.
    ///
    /// # Errors
    ///
    /// When there is none, or it is of another type.
    pub(crate) fn take_record<M: 'static>(&self) -> laravel::Result<M> {
        self.record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .and_then(|record| record.downcast::<M>().ok())
            .map(|record| *record)
            .ok_or_else(|| laravel::Error::msg("Navis: a record page got no record of its resource's model"))
    }

    /// The context of a page about `record`, written for users of type `U`, that does `doing`
    /// to it: what an `allowed` about one record is asked with.
    ///
    /// # Errors
    ///
    /// When the panel's users are of another type, which the panel refuses at start.
    pub(crate) fn about_record<U: PanelUser, M>(self, record: M, doing: Doing) -> laravel::Result<RecordContext<U, M>> {
        Ok(RecordContext {
            page: self.typed::<U>()?,
            record,
            doing,
        })
    }
}

/// The context of the visit a request of the panel belongs to, once the user is let in.
#[derive(Default)]
pub(crate) struct Visiting(Mutex<Option<ErasedPage>>);

/// Gives the request a place for the visit's context.
#[laravel::http::middleware]
pub(crate) async fn remember_visit(
    mut request: laravel::http::Request,
    next: laravel::http::Next,
) -> laravel::http::Response {
    request.extensions_mut().insert(Arc::new(Visiting::default()));
    next.run(request).await
}

/// How `#[navis::page]` builds a page from the request's parts, the page's context in their
/// extensions.
#[doc(hidden)]
pub type Render = fn(Parts) -> Pin<Box<dyn Future<Output = laravel::Result<Page>> + Send>>;

/// How `#[navis::page]` works out a page's badge in the menu.
#[doc(hidden)]
pub type BadgeOf = fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Option<Badge>>> + Send>>;

/// A page form's check of its input alone, for a step's "Next".
pub(crate) type Check = for<'a> fn(
    &'a laravel::http::Request,
) -> Pin<
    Box<dyn Future<Output = laravel::Result<Option<laravel::validation::InvalidInput>>> + Send + 'a>,
>;

/// A page form's handler, its input type forgotten: what [`InputForm::run`](crate::InputForm::run)
/// keeps.
pub(crate) type Run = std::sync::Arc<
    dyn for<'a> Fn(
            Parts,
            &'a laravel::http::Request,
        ) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>
        + Send
        + Sync,
>;

/// The request's parts as the panel's route received them, kept in the request's extensions:
/// a resource's handlers are called with arguments extracted from them.
#[derive(Clone)]
pub(crate) struct KeptParts(pub(crate) Parts);

/// The context of a page for the signed-in user of `request`, as the panel would give it to a
/// page of its own; `None` for a guest or another type of user.
async fn context_of<U: PanelUser>(request: &laravel::http::Request) -> laravel::Result<Option<ErasedPage>> {
    let Some(user) = request.user::<U>().await? else {
        return Ok(None);
    };
    let state = laravel::container::resolve::<crate::panel::State>().await?;
    let lang = crate::shell::language(&state.0, request);
    let query = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    Ok(Some(ErasedPage::new(
        Arc::new(user),
        lang,
        query,
        (state.0.i18n.clone(), state.0.timezone.clone()),
    )))
}

/// The context a resource's `allowed` is asked with, for the signed-in user of `request`;
/// `None` for a guest.
///
/// # Errors
///
/// When the user can't be read, such as when the database is down.
#[doc(hidden)]
pub async fn page_context<U: PanelUser>(request: &laravel::http::Request) -> laravel::Result<Option<PageContext<U>>> {
    match context_of::<U>(request).await? {
        Some(cx) => cx.typed::<U>().map(Some),
        None => Ok(None),
    }
}

/// The request's parts for a resource's handler, with the page's context of its signed-in user
/// in their extensions, for its arguments to be extracted from as a page's are.
///
/// # Errors
///
/// A 403 for a guest; an error when the request didn't come through the panel's routes.
#[doc(hidden)]
pub async fn handler_parts<U: PanelUser>(request: &laravel::http::Request) -> laravel::Result<Parts> {
    let Some(KeptParts(parts)) = request.extension::<KeptParts>() else {
        return Err(laravel::Error::msg(
            "Navis: a resource's handler runs only from the panel's routes",
        ));
    };
    let mut parts = parts.clone();
    let Some(cx) = context_of::<U>(request).await? else {
        return Err(laravel::abort(403));
    };
    parts.extensions.insert(cx);
    // What the route read for a handler that takes it: the parent, the record copied.
    if let Some(parent) = request.extension::<FoundParent>() {
        parts.extensions.insert(parent.clone());
    }
    if let Some(copy) = request.extension::<FoundOriginal>() {
        parts.extensions.insert(copy.clone());
    }
    Ok(parts)
}

/// The same parts, their page's context about `record`, for a `RecordContext` to take.
#[doc(hidden)]
pub fn with_record(parts: &mut Parts, record: Box<dyn Any + Send + Sync>) {
    if let Some(cx) = parts.extensions.remove::<ErasedPage>() {
        parts.extensions.insert(cx.about(record));
    }
}

/// A page form's handler: an `async fn` whose arguments are extractors, such as
/// `PageContext<User>` or `Inject<Mailer>`, and last the input struct its form sends, as a route
/// handler's are. [`InputForm::run`](crate::InputForm::run) takes one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't take what a page's form sends",
    label = "not a page form's handler",
    note = "a page form's handler is an `async fn` returning `navis::Result<Done>`, whose arguments are \
            extractors, such as `PageContext<User>` or `Inject<Mailer>`, and last the form's \
            `#[laravel::input]` struct; on a record's page `RecordContext<User, Model>` gives the page's record"
)]
pub trait SubmitHandler<Args>: Send + 'static {
    /// The input struct the form sends: the handler's last argument.
    type Input;

    /// Extracts the arguments, checks the input and runs the handler.
    fn call<'a>(
        self,
        parts: Parts,
        request: &'a laravel::http::Request,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>;

    /// Checks the input only, for a step's "Next": what is wrong, or `None`.
    #[doc(hidden)]
    fn check(
        request: &laravel::http::Request,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<Option<laravel::validation::InvalidInput>>> + Send + '_>>;
}

/// `SubmitHandler` for functions of so many extractors before the input, as the framework's
/// own `Handler` is written for each number of arguments.
macro_rules! submit_handler {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, T, $($kind,)*> SubmitHandler<($($kind,)* T,)> for F
        where
            F: FnOnce($($kind,)* T) -> Fut + Send + 'static,
            Fut: Future<Output = laravel::Result<crate::Done>> + Send + 'static,
            T: serde::de::DeserializeOwned + laravel::validation::ValidatesRequest + Send + 'static,
            $($kind: Extract<InPageForm> + 'static,)*
        {
            type Input = T;

            #[allow(unused_mut, unused_variables, reason = "a handler of the input alone extracts nothing")]
            fn call<'a>(
                self,
                mut parts: Parts,
                request: &'a laravel::http::Request,
            ) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InPageForm>(&mut parts).await?;)*
                    let input: T = request.validate::<T>().await?;
                    self($($name,)* input).await
                })
            }

            fn check(request: &laravel::http::Request) -> Pin<Box<dyn Future<Output = laravel::Result<Option<laravel::validation::InvalidInput>>> + Send + '_>> {
                Box::pin(crate::resource::check::<T>(request))
            }
        }
    };
}

submit_handler!();
submit_handler!(A1 a1);
submit_handler!(A1 a1, A2 a2);
submit_handler!(A1 a1, A2 a2, A3 a3);
submit_handler!(A1 a1, A2 a2, A3 a3, A4 a4);
submit_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
submit_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
submit_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
submit_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// Who may open a page: the user, and the record on a record's page.
#[doc(hidden)]
pub type Allowed = fn(&ErasedPage, Option<&dyn Any>) -> bool;

/// Asks a page's `allowed`, `fn(cx: &PageContext<User>) -> bool`; what `#[navis::page]` writes.
#[doc(hidden)]
pub fn page_allowed<U: PanelUser>(allowed: impl Fn(&PageContext<U>) -> bool, cx: &ErasedPage) -> bool {
    cx.clone().typed::<U>().is_ok_and(|cx| allowed(&cx))
}

/// Asks a record page's `allowed`, `fn(cx: &RecordContext<User, Order>) -> bool`, about
/// `record`; what `#[navis::page]` writes.
#[doc(hidden)]
pub fn record_allowed<U: PanelUser, M: Clone + 'static>(
    allowed: impl Fn(&RecordContext<U, M>) -> bool,
    cx: &ErasedPage,
    record: &dyn Any,
) -> bool {
    record
        .downcast_ref::<M>()
        .and_then(|record| cx.clone().about_record::<U, M>(record.clone(), Doing::View).ok())
        .is_some_and(|cx| allowed(&cx))
}

/// What `#[navis::page]` writes down about a page.
#[doc(hidden)]
pub struct PageRegistration {
    pub name: &'static str,
    /// Its address under the panel's, or its resource's; empty for the dashboard.
    pub slug: &'static str,
    /// Whether it is the page at the panel's own address.
    pub dashboard: bool,
    pub label: &'static str,
    pub icon: Option<Icon>,
    pub group: Option<crate::MenuGroup>,
    pub sort: i32,
    pub under: Option<crate::MenuParent>,
    pub user: fn() -> TypeId,
    /// Who may open it: the user, and the record on a record's page.
    pub allowed: Option<Allowed>,
    pub render: Render,
    pub badge: Option<BadgeOf>,
    /// The resource it belongs to, and on a record's page the model it takes, its resource's.
    pub resource: Option<fn() -> TypeId>,
    pub record: Option<fn() -> TypeId>,
}

/// A page of the application's own, which `#[navis::page]` adds by itself.
#[doc(hidden)]
pub struct OwnPage(pub &'static PageRegistration);

inventory::collect!(OwnPage);

/// A page written with `#[navis::page]`, for a panel of users of type `U`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page of a panel whose users are `{U}`",
    label = "not a page of this panel",
    note = "a page is an `async fn` marked `#[navis::page]` that takes a `PageContext` of the panel's own type of user; one that takes an `AnyRecord` too is added to a plugin's `Extension` with `.record_page::<{Self}>(..)`"
)]
pub trait PanelPage<U> {
    #[doc(hidden)]
    const REGISTRATION: &'static PageRegistration;
}

/// The application's own pages, then those its plugins add.
pub(crate) fn every(added: &[&'static PageRegistration]) -> Vec<&'static PageRegistration> {
    inventory::iter::<OwnPage>
        .into_iter()
        .map(|page| page.0)
        .chain(added.iter().copied())
        .collect()
}

impl PageRegistration {
    /// `record` of `resource` as the page takes it: as it is, or an
    /// [`AnyRecord`](crate::AnyRecord) on a page for records of any resource.
    pub(crate) fn record_of(&self, resource: &dyn AnyResource, record: Record) -> Record {
        match self.any_record(resource, &record) {
            Some(any) => Box::new(any),
            None => record,
        }
    }

    fn any_record(&self, resource: &dyn AnyResource, record: &Record) -> Option<crate::AnyRecord> {
        let any = self
            .record
            .is_some_and(|takes| takes() == TypeId::of::<crate::AnyRecord>());
        any.then(|| resource.any_record(record.as_ref())).flatten()
    }

    /// Whether the user of `cx` may open the page of the panel.
    pub(crate) fn lets_in(&self, cx: &ErasedPage) -> bool {
        self.allowed.is_none_or(|allowed| allowed(cx, None))
    }

    /// Whether the user of `cx` may open the page of `resource`, on a record's page of `record`.
    pub(crate) fn lets_into(&self, cx: &ErasedPage, resource: &dyn AnyResource, record: Option<&Record>) -> bool {
        let Some(allowed) = self.allowed else {
            return true;
        };
        let Some(record) = record else {
            return allowed(cx, None);
        };
        match self.any_record(resource, record) {
            Some(any) => allowed(cx, Some(&any)),
            None => allowed(cx, Some(record.as_ref())),
        }
    }
}

/// A resource's own pages, by its address and the page's: `(orders, import)`.
pub(crate) type ResourcePages = BTreeMap<(String, String), &'static PageRegistration>;

/// Every page the application wrote for a resource, checked against the resources the panel
/// has: `resources` are each resource's type and its address. A record's page of another model
/// than its resource's doesn't compile, nor does an address the panel takes itself (`create`,
/// `export`, `edit`) or one in another format: `#[navis::page]` checks it.
///
/// # Panics
///
/// At start, when a page names a resource the panel doesn't have, shares an address with another
/// page of the resource, which the attribute can't see, or was written for another type of user.
pub(crate) fn of_resources<U: 'static>(
    every: &[&'static PageRegistration],
    resources: &[(TypeId, String)],
) -> ResourcePages {
    let mut pages = BTreeMap::new();
    for &page in every {
        let Some(resource) = page.resource else {
            continue;
        };
        assert!(
            (page.user)() == TypeId::of::<U>(),
            "Navis: the page `{}` takes a context of another type of user than the panel's",
            page.name
        );
        let Some((_, slug)) = resources.iter().find(|(id, _)| *id == resource()) else {
            panic!(
                "Navis: the page `{}` belongs to a resource the panel doesn't list; add it with `.resource::<..>()`",
                page.name
            );
        };
        let before = pages.insert((slug.clone(), page.slug.to_owned()), page);
        assert!(
            before.is_none(),
            "Navis: two pages of the resource `{slug}` have the address `{}`; give one of them another `slug`",
            page.slug
        );
    }
    pages
}

/// Every page the application wrote, by its address, checked against the panel's user type and
/// its resources' addresses. An address in another format, or one of the panel's own pages,
/// doesn't compile: `#[navis::page]` checks it.
///
/// # Panics
///
/// At start, when two pages, or a page and a resource, share an address, which the attribute
/// sees one at a time, or a page was written for another type of user.
pub(crate) fn all<U: 'static>(
    every: &[&'static PageRegistration],
    resources: &[String],
) -> BTreeMap<String, &'static PageRegistration> {
    let mut pages = BTreeMap::new();
    for &page in every {
        let slug = page.slug;
        if page.resource.is_some() || page.dashboard {
            continue;
        }
        assert!(
            (page.user)() == TypeId::of::<U>(),
            "Navis: the page `{}` takes a `PageContext` of another type of user than the panel's",
            page.name
        );
        assert!(
            !resources.iter().any(|resource| resource == slug),
            "Navis: the page `{}` and a resource both have the address `{slug}`; give the page another `slug`",
            page.name
        );
        let before = pages.insert(slug.to_owned(), page);
        assert!(
            before.is_none(),
            "Navis: two pages have the address `{slug}`; give one of them another `slug`"
        );
    }
    pages
}

/// The page the application wrote for the panel's own address, if it wrote one.
///
/// # Panics
///
/// At start, when two pages are the dashboard, which the attribute sees one at a time, or it was
/// written for another type of user.
pub(crate) fn dashboard<U: 'static>(every: &[&'static PageRegistration]) -> Option<&'static PageRegistration> {
    let mut pages = every.iter().copied().filter(|page| page.dashboard);
    let page = pages.next()?;
    if let Some(second) = pages.next() {
        panic!(
            "Navis: the pages `{}` and `{}` are both the dashboard; keep `#[navis::page(dashboard)]` on one of them",
            page.name, second.name
        );
    }
    assert!(
        (page.user)() == TypeId::of::<U>(),
        "Navis: the page `{}` takes a `PageContext` of another type of user than the panel's",
        page.name
    );
    Some(page)
}

/// The panel's profile page, as a page of blocks the panel draws as it draws the application's,
/// for users of type `U`: one per panel, made once at start.
pub(crate) fn profile<U: PanelUser>() -> &'static PageRegistration {
    Box::leak(Box::new(PageRegistration {
        name: "profile",
        slug: "profile",
        dashboard: false,
        label: "Profile",
        icon: None,
        group: None,
        sort: 0,
        under: None,
        user: TypeId::of::<U>,
        allowed: None,
        render: render_profile::<U>,
        badge: None,
        resource: None,
        record: None,
    }))
}

/// The profile page of the signed-in user, with the panel's form of their details.
fn render_profile<U: PanelUser>(parts: Parts) -> Pin<Box<dyn Future<Output = laravel::Result<Page>> + Send>> {
    Box::pin(async move {
        let cx = ErasedPage::of(&parts)?.typed::<U>()?;
        let state = laravel::container::resolve::<crate::panel::State>().await?;
        Ok(crate::auth::profile_page(state.0.profile_details.as_ref(), cx.user()))
    })
}
