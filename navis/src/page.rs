//! The application's own pages of the panel, built of [blocks](crate::block), with no HTML:
//!
//! ```ignore
//! use navis::block::{Grid, Section, Stat};
//! use navis::{Columns, Icon, Page, PageContext};
//!
//! #[navis::page(icon = Icon::ChartBar, group = "Sales", allowed = can_see_reports)]
//! async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
//!     let orders = Order::query().count().await?;
//!     Ok(Page::new("Reports")
//!         .add(Grid::new(Columns::Three).add(Stat::new("Orders", orders))))
//! }
//!
//! fn can_see_reports(user: &User) -> bool {
//!     user.is_admin
//! }
//! ```
//!
//! The page is at `/admin/reports`, in the menu under its group, after the group's resources,
//! for the users `allowed` lets in; anyone else gets a 403. Its address and its name in the
//! menu come from the function's name unless `slug` and `label` say otherwise.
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
use crate::resource::Operation;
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
/// page, a page form's handler, a resource's handlers and an action's closure. `U` is the panel's
/// type of user.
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
/// and a row action's closure; anywhere else it doesn't compile ([`state`](crate::state)).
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

    /// What the request does to the record, as the policy names it: `View` on a record's page
    /// and in its form's handler; `Update` in `edit`, `update` and a row action; `Delete` in
    /// `destroy` and a row action allowed as deleting is (`.permission(Permission::Delete)`).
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
    /// user in: what an action's `allowed` is asked with.
    pub(crate) fn current(request: &laravel::http::Request) -> laravel::Result<Self> {
        request
            .extension::<Arc<Visiting>>()
            .and_then(|visiting| visiting.0.lock().unwrap_or_else(PoisonError::into_inner).clone())
            .ok_or_else(|| laravel::Error::msg("Navis: an action's `allowed` is asked only in a request of the panel"))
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
        let record = self
            .record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .and_then(|record| record.downcast::<M>().ok())
            .ok_or_else(|| laravel::Error::msg("Navis: a record page got no record of its resource's model"))?;
        Ok(RecordContext {
            page: self.typed::<U>()?,
            record: *record,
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

/// How `#[navis::page]` hands what the page's form sent to its `submit`, from the request's
/// parts, the page's context in their extensions, and the request with what was sent.
#[doc(hidden)]
pub type Submit = for<'a> fn(
    Parts,
    &'a laravel::http::Request,
) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>;

/// A page form's handler, its input type forgotten: what [`InputForm::run`](crate::InputForm::run)
/// keeps, called as a page's `submit` is.
pub(crate) type Run = std::sync::Arc<
    dyn for<'a> Fn(
            Parts,
            &'a laravel::http::Request,
        ) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>
        + Send
        + Sync,
>;

/// What `#[navis::page(submit = ..)]` calls, for the compiler to say the key is deprecated.
#[doc(hidden)]
#[deprecated(
    since = "0.4.0",
    note = "give the form its handler instead: `InputForm::new().run(save)`, and drop `submit = ..` from `#[navis::page]`"
)]
pub const fn submit_key() {}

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

/// What the page's form sent, checked by the input struct's rules, given to `run` after its
/// other arguments, extracted from `parts`: what a page's `submit` is called with. A request
/// whose input breaks the rules goes back to the page with what is wrong under its fields.
///
/// # Errors
///
/// When an extractor rejects the request, the input breaks its rules, or `run` fails.
#[doc(hidden)]
pub fn submit<'a, F, Args>(
    parts: Parts,
    request: &'a laravel::http::Request,
    run: F,
) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>
where
    F: SubmitHandler<Args>,
{
    run.call(parts, request)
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

/// Marks a page's `allowed` that takes the user alone, `fn(&User) -> bool`: the shape before
/// 0.4, kept working.
#[doc(hidden)]
pub struct ByUser;

/// Marks a page's `allowed` that takes the page's context, `fn(&PageContext<User>) -> bool`.
#[doc(hidden)]
pub struct ByContext;

/// What `allowed = ..` on a page names: `fn(cx: &PageContext<User>) -> bool`, as an action's and a
/// resource's `allowed` take the context too.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a page's `allowed` is `fn(cx: &PageContext<User>) -> bool`",
    label = "not a page's `allowed`"
)]
pub trait PageAllowed<U, By> {
    fn allows(&self, cx: &ErasedPage) -> bool;
}

impl<U: PanelUser, F: Fn(&U) -> bool> PageAllowed<U, ByUser> for F {
    fn allows(&self, cx: &ErasedPage) -> bool {
        cx.user.downcast_ref::<U>().is_some_and(self)
    }
}

impl<U: PanelUser, F: Fn(&PageContext<U>) -> bool> PageAllowed<U, ByContext> for F {
    fn allows(&self, cx: &ErasedPage) -> bool {
        cx.clone().typed::<U>().is_ok_and(|cx| self(&cx))
    }
}

/// What `allowed = ..` on a record's page names: `fn(cx: &RecordContext<User, Order>) -> bool`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a record page's `allowed` is `fn(cx: &RecordContext<User, Model>) -> bool`",
    label = "not a record page's `allowed`"
)]
pub trait RecordAllowed<U, M, By> {
    fn allows(&self, cx: &ErasedPage, record: &dyn Any) -> bool;
}

impl<U: PanelUser, M: 'static, F: Fn(&U, &M) -> bool> RecordAllowed<U, M, ByUser> for F {
    fn allows(&self, cx: &ErasedPage, record: &dyn Any) -> bool {
        match (cx.user.downcast_ref::<U>(), record.downcast_ref::<M>()) {
            (Some(user), Some(record)) => self(user, record),
            _ => false,
        }
    }
}

impl<U: PanelUser, M: Clone + 'static, F: Fn(&RecordContext<U, M>) -> bool> RecordAllowed<U, M, ByContext> for F {
    fn allows(&self, cx: &ErasedPage, record: &dyn Any) -> bool {
        let (Ok(page), Some(record)) = (cx.clone().typed::<U>(), record.downcast_ref::<M>()) else {
            return false;
        };
        self(&RecordContext {
            page,
            record: record.clone(),
            doing: Doing::View,
        })
    }
}

/// Asks a page's `allowed`; what `#[navis::page]` writes.
#[doc(hidden)]
pub fn page_allowed<U, By>(allowed: &impl PageAllowed<U, By>, cx: &ErasedPage) -> bool {
    allowed.allows(cx)
}

/// Asks a record page's `allowed`; what `#[navis::page]` writes.
#[doc(hidden)]
pub fn record_allowed<U, M, By>(allowed: &impl RecordAllowed<U, M, By>, cx: &ErasedPage, record: &dyn Any) -> bool {
    allowed.allows(cx, record)
}

/// What `#[navis::page]` writes down about a page.
#[doc(hidden)]
pub struct PageRegistration {
    pub name: &'static str,
    pub slug: &'static str,
    pub label: &'static str,
    pub icon: Option<Icon>,
    pub group: Option<&'static str>,
    pub sort: i32,
    pub user: fn() -> TypeId,
    /// Who may open it: the user, and the record on a record's page.
    pub allowed: Option<Allowed>,
    pub render: Render,
    pub badge: Option<BadgeOf>,
    /// The resource it belongs to, and on a record's page the model it takes, its resource's.
    pub resource: Option<fn() -> TypeId>,
    pub record: Option<fn() -> TypeId>,
    /// What takes what the page's form sends.
    pub submit: Option<Submit>,
}

inventory::collect!(PageRegistration);

impl PageRegistration {
    /// Whether `user` may open the page, of `record` on a record's page.
    pub(crate) fn lets_in(&self, cx: &ErasedPage, record: Option<&dyn Any>) -> bool {
        self.allowed.is_none_or(|allowed| allowed(cx, record))
    }
}

/// A resource's own pages, by its address and the page's: `(orders, import)`.
pub(crate) type ResourcePages = BTreeMap<(String, String), &'static PageRegistration>;

/// The addresses under a resource the panel takes itself.
const TAKEN: [&str; 6] = ["create", "export", "edit", "actions", "bulk", "fields"];

/// Every page the application wrote for a resource, checked against the resources the panel
/// has: `resources` are each resource's type and its address. A record's page of another model
/// than its resource's doesn't compile.
///
/// # Panics
///
/// At start, when a page names a resource the panel doesn't have, shares an address with another
/// page of the resource or with one the panel takes itself (`create`, `export`, `edit`), or was
/// written for another type of user.
pub(crate) fn of_resources<U: 'static>(resources: &[(TypeId, String)]) -> ResourcePages {
    let mut pages = BTreeMap::new();
    for page in inventory::iter::<PageRegistration> {
        let Some(resource) = page.resource else {
            continue;
        };
        assert!(
            (page.user)() == TypeId::of::<U>(),
            "Navis: the page `{}` takes a context of another type of user than the panel's",
            page.name
        );
        assert!(
            !page.slug.is_empty()
                && page
                    .slug
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_'),
            "Navis: the page `{}` has the address `{}`; a `slug` is lower-case letters, digits, `-` and `_`",
            page.name,
            page.slug
        );
        let Some((_, slug)) = resources.iter().find(|(id, _)| *id == resource()) else {
            panic!(
                "Navis: the page `{}` belongs to a resource the panel doesn't list; add it with `.resource::<..>()`",
                page.name
            );
        };
        assert!(
            !TAKEN.contains(&page.slug),
            "Navis: the page `{}` has the address `{}`, which the panel takes itself; give it another `slug`",
            page.name,
            page.slug
        );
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
/// its resources' addresses.
///
/// # Panics
///
/// At start, when two pages, or a page and a resource, share an address, a page's address isn't
/// lower-case letters, digits, `-` and `_`, or a page was written for another type of user.
pub(crate) fn all<U: 'static>(resources: &[String]) -> BTreeMap<String, &'static PageRegistration> {
    let mut pages = BTreeMap::new();
    for page in inventory::iter::<PageRegistration> {
        let slug = page.slug;
        if page.resource.is_some() {
            continue;
        }
        assert!(
            !slug.is_empty()
                && slug
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_'),
            "Navis: the page `{}` has the address `{slug}`; a `slug` is lower-case letters, digits, `-` and `_`",
            page.name
        );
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
