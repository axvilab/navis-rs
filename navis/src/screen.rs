//! Blocks of your own on a resource's standard screens: its list, its create and edit pages and
//! a record's own page, in its header, above or below its content, or beside it.
//!
//! ```ignore
//! fn screens(screens: Screens<Order>) -> Screens<Order> {
//!     screens
//!         .list(|list| list
//!             .header(Button::link("Import", "/admin/orders/import"))
//!             .above_using(async |cx| Ok(vec![Stat::new("Today", today().await?).into()])))
//!         .record(|record| record.aside(Callout::new("Ships within two days")))
//! }
//! ```
//!
//! `.above(block)` shows the same block every time; `.above_using(async |cx| ..)` works its
//! blocks out on every visit, from the database or the record.
//! The captions of the blocks are translated as the screen is drawn, as on a page of your own.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

use crate::block::Block;
use crate::i18n::I18n;
use crate::look::Width;
use crate::page::IntoDate;

/// What blocks worked out on a visit know: the user, the record of an edit or a record page,
/// the language and the page's address.
pub struct ScreenContext<M> {
    user: Arc<dyn Any + Send + Sync>,
    record: Option<M>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
    zone: TimeZone,
}

impl<M> ScreenContext<M> {
    pub(crate) fn new(
        user: Arc<dyn Any + Send + Sync>,
        record: Option<M>,
        lang: String,
        query: Vec<(String, String)>,
        (i18n, zone): (Arc<I18n>, TimeZone),
    ) -> Self {
        Self {
            user,
            record,
            lang,
            query,
            i18n,
            zone,
        }
    }

    /// The signed-in user, as the panel's type of user: `cx.user::<User>()`; `None` for another
    /// type.
    pub fn user<U: 'static>(&self) -> Option<&U> {
        self.user.downcast_ref::<U>()
    }

    /// The record of an edit page or a record's own page; `None` on the list and the create page.
    pub const fn record(&self) -> Option<&M> {
        self.record.as_ref()
    }

    /// The language the page is shown in, such as `uk`.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// A value of the page's address.
    pub fn query(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `text` in the user's language, from the application's translations, for free text:
    /// the captions of the blocks are translated as the screen is drawn anyway.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(&self.lang, text, &[])
    }

    /// An amount of money as the user's language writes it: `$2,061.50`.
    pub fn money(&self, amount: f64, currency: crate::Currency) -> String {
        crate::format::Formats::new(&self.lang).money(amount, currency.code())
    }

    /// A number as the user's language writes it, with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        crate::format::Formats::new(&self.lang).number(value, decimals)
    }

    /// A date as the user's language writes it: `Jan 5, 2026`. A moment gives its day on the
    /// panel's time zone's clock: `cx.date(order.placed_at)`.
    pub fn date(&self, date: impl IntoDate) -> String {
        crate::format::Formats::new(&self.lang).date(date.into_date(&self.zone))
    }

    /// A moment as the user's language writes it, to the minute, on the panel's time zone's
    /// clock: `Jan 5, 2026, 4:09 PM`.
    pub fn date_time(&self, moment: Timestamp) -> String {
        crate::format::Formats::new(&self.lang).date_time(self.zone.to_datetime(moment), false)
    }
}

type Live<M> =
    Arc<dyn Fn(ScreenContext<M>) -> Pin<Box<dyn Future<Output = laravel::Result<Vec<Block>>> + Send>> + Send + Sync>;

/// A block of a place: the same every time, or worked out on each visit.
enum Fill<M> {
    Fixed(Box<Block>),
    Live(Live<M>),
}

impl<M> Clone for Fill<M> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(block) => Self::Fixed(block.clone()),
            Self::Live(live) => Self::Live(live.clone()),
        }
    }
}

/// The places of one screen where blocks of your own go.
#[must_use]
pub struct Places<M> {
    header: Vec<Fill<M>>,
    above: Vec<Fill<M>>,
    below: Vec<Fill<M>>,
    aside: Vec<Fill<M>>,
    aside_width: Width,
}

impl<M> Default for Places<M> {
    fn default() -> Self {
        Self {
            header: Vec::new(),
            above: Vec::new(),
            below: Vec::new(),
            aside: Vec::new(),
            aside_width: Width::Narrow,
        }
    }
}

/// The places' methods, one pair for each place: the block itself, and blocks worked out on
/// each visit.
macro_rules! places {
    ($($place:ident, $using:ident, $what:literal;)*) => {$(
        #[doc = concat!("A block ", $what, ", the same every time.")]
        pub fn $place(mut self, block: impl Into<Block>) -> Self {
            self.$place.push(Fill::Fixed(Box::new(block.into())));
            self
        }

        #[doc = concat!("Blocks ", $what, ", worked out on each visit: `async |cx| Ok(vec![..])`.")]
        pub fn $using<F, Fut>(mut self, blocks: F) -> Self
        where
            F: Fn(ScreenContext<M>) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Vec<Block>>> + Send + 'static,
        {
            self.$place.push(Fill::Live(Arc::new(move |cx| Box::pin(blocks(cx)))));
            self
        }
    )*};
}

impl<M> Places<M> {
    places! {
        header, header_using, "in the header, after the screen's own buttons";
        above, above_using, "above the screen's content";
        below, below_using, "below the screen's content";
        aside, aside_using, "beside the screen's content on a wide screen, under it on a phone";
    }

    /// How wide the column beside the content is: `Narrow` (20 rem) by default, `Medium` 28,
    /// `Wide` 36, or a [`Length`](crate::Length).
    pub fn aside_width(mut self, width: impl Into<Width>) -> Self {
        self.aside_width = width.into();
        self
    }

    /// Whether the screen has blocks of its own.
    pub(crate) fn is_empty(&self) -> bool {
        self.header.is_empty() && self.above.is_empty() && self.below.is_empty() && self.aside.is_empty()
    }

    /// The screen's blocks for one visit, each place's in order.
    pub(crate) async fn placed(&self, cx: impl Fn() -> ScreenContext<M>) -> laravel::Result<Placed> {
        Ok(Placed {
            header: fill(&self.header, &cx).await?,
            above: fill(&self.above, &cx).await?,
            below: fill(&self.below, &cx).await?,
            aside: fill(&self.aside, &cx).await?,
            aside_width: self
                .aside_width
                .css(["20rem", "28rem", "36rem", "100%"])
                .unwrap_or_else(|| "20rem".to_owned()),
        })
    }
}

/// The blocks of `fills`, those worked out each with a context of their own.
async fn fill<M>(fills: &[Fill<M>], cx: &impl Fn() -> ScreenContext<M>) -> laravel::Result<Vec<Block>> {
    let mut blocks = Vec::new();
    for fill in fills {
        match fill {
            Fill::Fixed(block) => blocks.push((**block).clone()),
            Fill::Live(live) => blocks.extend(live(cx()).await?),
        }
    }
    Ok(blocks)
}

/// A screen's blocks for one visit, by place.
#[derive(Debug, Default, serde::Serialize)]
pub(crate) struct Placed {
    pub header: Vec<Block>,
    pub above: Vec<Block>,
    pub below: Vec<Block>,
    pub aside: Vec<Block>,
    pub aside_width: String,
}

/// Which of a resource's screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    List,
    Create,
    Edit,
    Record,
}

/// A resource's screens: [`Resource::screens`](crate::Resource::screens).
#[must_use]
pub struct Screens<M> {
    list: Places<M>,
    create: Places<M>,
    edit: Places<M>,
    record: Places<M>,
}

impl<M> Default for Screens<M> {
    fn default() -> Self {
        Self {
            list: Places::default(),
            create: Places::default(),
            edit: Places::default(),
            record: Places::default(),
        }
    }
}

impl<M> Screens<M> {
    /// The list: `.list(|list| list.above(..))`.
    pub fn list(mut self, change: impl FnOnce(Places<M>) -> Places<M>) -> Self {
        self.list = change(self.list);
        self
    }

    /// The page that creates a record.
    pub fn create(mut self, change: impl FnOnce(Places<M>) -> Places<M>) -> Self {
        self.create = change(self.create);
        self
    }

    /// The page that edits a record.
    pub fn edit(mut self, change: impl FnOnce(Places<M>) -> Places<M>) -> Self {
        self.edit = change(self.edit);
        self
    }

    /// A record's own page.
    pub fn record(mut self, change: impl FnOnce(Places<M>) -> Places<M>) -> Self {
        self.record = change(self.record);
        self
    }

    pub(crate) const fn of(&self, which: Which) -> &Places<M> {
        match which {
            Which::List => &self.list,
            Which::Create => &self.create,
            Which::Edit => &self.edit,
            Which::Record => &self.record,
        }
    }
}
