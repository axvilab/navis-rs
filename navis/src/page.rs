//! The application's own pages of the panel, built of [blocks](crate::block), with no HTML:
//!
//! ```ignore
//! use navis::block::{Grid, Section, Stat};
//! use navis::{Columns, Icon, Page, PageContext};
//!
//! #[navis::page(icon = Icon::ChartBar, group = "Sales", allowed = can_see_reports)]
//! async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
//!     let orders = Order::query().count().await?;
//!     Ok(Page::new(cx.text("Reports"))
//!         .add(Grid::new(Columns::Three).add(Stat::new(cx.text("Orders"), orders))))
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

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

use crate::Icon;
use crate::block::{Badge, Block};
use crate::i18n::I18n;
use crate::look::Width;

/// What a page knows about the request it answers.
pub struct PageContext<U> {
    user: Arc<U>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
    zone: TimeZone,
}

impl<U> PageContext<U> {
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
    /// translates its resources' words.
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
    /// `cx.date(date(2026, 1, 5))` is `Jan 5, 2026`.
    pub fn date(&self, date: Date) -> String {
        crate::format::Formats::new(&self.lang).date(date)
    }

    /// A moment as the user's language writes it, to the minute, on the panel's time zone's
    /// clock, as a table's date-time columns show it: `Jan 5, 2026, 4:09 PM`.
    pub fn date_time(&self, moment: Timestamp) -> String {
        crate::format::Formats::new(&self.lang).date_time(self.zone.to_datetime(moment), false)
    }
}

/// What a page of one record knows: the page's context, and the record, read through its
/// resource's scope and allowed by its policy's `view`.
pub struct RecordContext<U, M> {
    page: PageContext<U>,
    record: M,
}

impl<U, M> RecordContext<U, M> {
    /// The record the page is about.
    pub fn record(&self) -> &M {
        &self.record
    }
}

impl<U, M> std::ops::Deref for RecordContext<U, M> {
    type Target = PageContext<U>;

    fn deref(&self) -> &PageContext<U> {
        &self.page
    }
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
    /// A page with this title.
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

/// A page's context before it is known whose user it carries.
#[doc(hidden)]
pub struct ErasedPage {
    user: Arc<dyn Any + Send + Sync>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
    zone: TimeZone,
    record: Option<Box<dyn Any + Send + Sync>>,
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
            record: None,
        }
    }

    /// The same context, about `record`.
    pub(crate) fn about(mut self, record: Box<dyn Any + Send + Sync>) -> Self {
        self.record = Some(record);
        self
    }

    /// The context of a page written for users of type `U`.
    ///
    /// # Errors
    ///
    /// When the panel's users are of another type, which the panel refuses at start.
    pub fn typed<U: Send + Sync + 'static>(self) -> laravel::Result<PageContext<U>> {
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

    /// The context of a page of one record of type `M`, written for users of type `U`.
    ///
    /// # Errors
    ///
    /// When the panel's users or the resource's records are of another type, which the panel
    /// refuses at start.
    pub fn typed_record<U: Send + Sync + 'static, M: Send + Sync + 'static>(
        mut self,
    ) -> laravel::Result<RecordContext<U, M>> {
        let record = self
            .record
            .take()
            .and_then(|record| record.downcast::<M>().ok())
            .ok_or_else(|| laravel::Error::msg("Navis: a record page got no record of its resource's model"))?;
        Ok(RecordContext {
            page: self.typed::<U>()?,
            record: *record,
        })
    }
}

/// How `#[navis::page]` builds a page from its context.
#[doc(hidden)]
pub type Render = fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Page>> + Send>>;

/// How `#[navis::page]` works out a page's badge in the menu.
#[doc(hidden)]
pub type BadgeOf = fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Option<Badge>>> + Send>>;

/// How `#[navis::page]` hands what the page's form sent to its `submit`.
#[doc(hidden)]
pub type Submit = for<'a> fn(
    ErasedPage,
    &'a laravel::http::Request,
) -> Pin<Box<dyn Future<Output = laravel::Result<crate::Done>> + Send + 'a>>;

/// What the page's form sent, checked by the input struct's rules, given to `run`: what a
/// page's `submit` is called with. A request whose input breaks the rules goes back to the page
/// with what is wrong under its fields.
///
/// # Errors
///
/// When the input breaks its rules, or `run` fails.
#[doc(hidden)]
pub async fn submit<C, T, F, Fut>(cx: C, request: &laravel::http::Request, run: F) -> laravel::Result<crate::Done>
where
    T: serde::de::DeserializeOwned + laravel::validation::ValidatesRequest + Send,
    F: FnOnce(C, T) -> Fut,
    Fut: Future<Output = laravel::Result<crate::Done>>,
{
    let input: T = request.validate::<T>().await?;
    run(cx, input).await
}

/// Who may open a page: the user, and the record on a record's page.
#[doc(hidden)]
pub type Allowed = fn(&dyn Any, Option<&dyn Any>) -> bool;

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
    /// The resource it belongs to, and on a record's page the model it takes.
    pub resource: Option<fn() -> TypeId>,
    pub record: Option<fn() -> TypeId>,
    /// What takes what the page's form sends.
    pub submit: Option<Submit>,
}

inventory::collect!(PageRegistration);

impl PageRegistration {
    /// Whether `user` may open the page, of `record` on a record's page.
    pub(crate) fn lets_in(&self, user: &dyn Any, record: Option<&dyn Any>) -> bool {
        self.allowed.is_none_or(|allowed| allowed(user, record))
    }
}

/// A resource's own pages, by its address and the page's: `(orders, import)`.
pub(crate) type ResourcePages = BTreeMap<(String, String), &'static PageRegistration>;

/// The addresses under a resource the panel takes itself.
const TAKEN: [&str; 6] = ["create", "export", "edit", "actions", "bulk", "fields"];

/// Every page the application wrote for a resource, checked against the resources the panel
/// has: `resources` are each resource's type, its model's type and its address.
///
/// # Panics
///
/// At start, when a page names a resource the panel doesn't have, takes a record of another
/// model than its resource's, shares an address with another page of the resource or with one
/// the panel takes itself (`create`, `export`, `edit`), or was written for another type of user.
pub(crate) fn of_resources<U: 'static>(resources: &[(TypeId, TypeId, String)]) -> ResourcePages {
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
        let Some((_, model, slug)) = resources.iter().find(|(id, _, _)| *id == resource()) else {
            panic!(
                "Navis: the page `{}` belongs to a resource the panel doesn't list; add it with `.resource::<..>()`",
                page.name
            );
        };
        if let Some(record) = page.record {
            assert!(
                record() == *model,
                "Navis: the record page `{}` takes a record of another model than its resource's",
                page.name
            );
        }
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
