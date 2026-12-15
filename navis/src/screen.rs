//! Blocks of your own on a resource's standard screens: its list, its create and edit pages and
//! a record's own page, in its header, above or below its content, or beside it.
//!
//! ```ignore
//! fn screens(screens: Screens<Order>) -> Screens<Order> {
//!     screens
//!         .list(|list| list
//!             .header(Button::link("Import", navis::url::page::<import>()))
//!             .above_using(async || Ok(vec![Stat::new("Today", today().await?).into()])))
//!         .record(|record| record.aside_using(async |cx: RecordContext<User, Order>| {
//!             Ok(vec![Callout::new(cx.record().number.clone()).into()])
//!         }))
//! }
//! ```
//!
//! `.above(block)` shows the same block every time; `.above_using(async |..| ..)` works its
//! blocks out on every visit, from the database or the record. Its closure is a handler, as a
//! page's: its arguments are extractors, such as `PageContext<User>` or `Inject<Stats>`, and on
//! the edit page and a record's page `RecordContext<User, Order>` holds the record; on the list
//! and the create page a `RecordContext` doesn't compile ([`state`](crate::state)).
//! The captions of the blocks are translated as the screen is drawn, as on a page of your own.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::axum::http::request::Parts;

use crate::block::Block;
use crate::look::Width;
use crate::state::{Extract, InCreateScreen, InEditScreen, InListScreen, InRecordScreen, extract};
use crate::user::UserType;

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Blocks worked out on a visit: the closure, its arguments extracted from the request's parts.
type Live = Arc<dyn Fn(Parts) -> Boxed<laravel::Result<Vec<Block>>> + Send + Sync>;

/// What a place's `*_using` takes: an async closure returning `navis::Result<Vec<Block>>` whose
/// arguments are extractors, extracted in the screen's state `S`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't work out a screen's blocks in `{S}`",
    label = "not blocks of this screen",
    note = "a screen's `*_using` takes an async closure returning `navis::Result<Vec<Block>>`, whose arguments are \
            extractors, such as `PageContext<User>` or `Inject<Stats>`; `RecordContext<User, Model>` gives the record \
            on the edit page and a record's page (`InEditScreen`, `InRecordScreen`) of the resource's own model, and \
            doesn't fit the list and the page that creates one, about no record; a screen answers the same wherever \
            it is opened from, so `Parent` doesn't fit either"
)]
pub trait BlocksHandler<S, Args>: Send + Sync + Sized + 'static {
    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// Extracts the arguments and works the blocks out.
    fn call(self: Arc<Self>, parts: Parts) -> Boxed<laravel::Result<Vec<Block>>>;
}

/// `BlocksHandler` for closures of so many extractors, as the framework's own `Handler` is
/// written for each number of arguments.
macro_rules! blocks_handler {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, S, $($kind,)*> BlocksHandler<S, ($($kind,)*)> for F
        where
            F: Fn($($kind),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Vec<Block>>> + Send + 'static,
            S: 'static,
            $($kind: Extract<S> + 'static,)*
        {
            fn users() -> Vec<UserType> {
                let users: &[Option<UserType>] = &[$(<$kind as Extract<S>>::user()),*];
                users.iter().flatten().copied().collect()
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of no arguments extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts) -> Boxed<laravel::Result<Vec<Block>>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, S>(&mut parts).await?;)*
                    (*self)($($name),*).await
                })
            }
        }
    };
}

blocks_handler!();
blocks_handler!(A1 a1);
blocks_handler!(A1 a1, A2 a2);
blocks_handler!(A1 a1, A2 a2, A3 a3);
blocks_handler!(A1 a1, A2 a2, A3 a3, A4 a4);
blocks_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
blocks_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
blocks_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
blocks_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// A block of a place: the same every time, or worked out on each visit.
enum Fill {
    Fixed(Box<Block>),
    Live(Live),
}

impl Fill {
    fn fixed(block: impl Into<Block>) -> Self {
        Self::Fixed(Box::new(block.into()))
    }
}

/// What a screen's places hold, whichever screen it is.
pub(crate) struct Placing {
    header: Vec<Fill>,
    above: Vec<Fill>,
    below: Vec<Fill>,
    aside: Vec<Fill>,
    aside_width: Width,
    /// The types of user the closures' contexts are written for, which the panel checks at start.
    users: Vec<UserType>,
}

impl Default for Placing {
    fn default() -> Self {
        Self {
            header: Vec::new(),
            above: Vec::new(),
            below: Vec::new(),
            aside: Vec::new(),
            aside_width: Width::Narrow,
            users: Vec::new(),
        }
    }
}

/// The places of one screen where blocks of your own go. `S` is the screen's state, which says
/// what the closures of its `*_using` may take: [`InListScreen`], [`InCreateScreen`],
/// [`InEditScreen`] or [`InRecordScreen`].
#[must_use]
pub struct Places<S> {
    placing: Placing,
    screen: PhantomData<fn() -> S>,
}

impl<S> Places<S> {
    conditional!();

    /// A block in the header, after the screen's own buttons, the same every time.
    pub fn header(mut self, block: impl Into<Block>) -> Self {
        self.placing.header.push(Fill::fixed(block));
        self
    }

    /// A block above the screen's content, the same every time.
    pub fn above(mut self, block: impl Into<Block>) -> Self {
        self.placing.above.push(Fill::fixed(block));
        self
    }

    /// A block below the screen's content, the same every time.
    pub fn below(mut self, block: impl Into<Block>) -> Self {
        self.placing.below.push(Fill::fixed(block));
        self
    }

    /// A block beside the screen's content on a wide screen, under it on a phone, the same
    /// every time.
    pub fn aside(mut self, block: impl Into<Block>) -> Self {
        self.placing.aside.push(Fill::fixed(block));
        self
    }

    /// Blocks in the header, after the screen's own buttons, worked out on each visit by a
    /// handler: `async |cx: PageContext<User>| Ok(vec![..])`, with any extractors, or
    /// `RecordContext<User, Order>` on the edit page and a record's page.
    ///
    /// # Panics
    ///
    /// At start, when a context names another type of user than the panel's.
    pub fn header_using<F: BlocksHandler<S, Args>, Args>(mut self, blocks: F) -> Self {
        let fill = self.placing.live(blocks);
        self.placing.header.push(fill);
        self
    }

    /// Blocks above the screen's content, worked out on each visit by a handler, as
    /// [`header_using`](Self::header_using)'s.
    ///
    /// # Panics
    ///
    /// At start, when a context names another type of user than the panel's.
    pub fn above_using<F: BlocksHandler<S, Args>, Args>(mut self, blocks: F) -> Self {
        let fill = self.placing.live(blocks);
        self.placing.above.push(fill);
        self
    }

    /// Blocks below the screen's content, worked out on each visit by a handler, as
    /// [`header_using`](Self::header_using)'s.
    ///
    /// # Panics
    ///
    /// At start, when a context names another type of user than the panel's.
    pub fn below_using<F: BlocksHandler<S, Args>, Args>(mut self, blocks: F) -> Self {
        let fill = self.placing.live(blocks);
        self.placing.below.push(fill);
        self
    }

    /// Blocks beside the screen's content on a wide screen, under it on a phone, worked out on
    /// each visit by a handler, as [`header_using`](Self::header_using)'s.
    ///
    /// # Panics
    ///
    /// At start, when a context names another type of user than the panel's.
    pub fn aside_using<F: BlocksHandler<S, Args>, Args>(mut self, blocks: F) -> Self {
        let fill = self.placing.live(blocks);
        self.placing.aside.push(fill);
        self
    }

    /// How wide the column beside the content is: `Narrow` (20 rem) by default, `Medium` 28,
    /// `Wide` 36, or a [`Length`](crate::Length).
    pub fn aside_width(mut self, width: impl Into<Width>) -> Self {
        self.placing.aside_width = width.into();
        self
    }

    /// The screen `placing` holds, changed by `change`.
    fn changed(placing: &mut Placing, change: impl FnOnce(Self) -> Self) {
        let places = Self {
            placing: std::mem::take(placing),
            screen: PhantomData,
        };
        *placing = change(places).placing;
    }
}

impl Placing {
    /// Blocks worked out by `blocks`, its contexts' types of user noted for the start's check.
    fn live<F: BlocksHandler<S, Args>, S, Args>(&mut self, blocks: F) -> Fill {
        self.users.extend(F::users());
        let blocks = Arc::new(blocks);
        Fill::Live(Arc::new(move |parts| blocks.clone().call(parts)))
    }

    /// Whether the screen has blocks of its own.
    pub(crate) fn is_empty(&self) -> bool {
        self.header.is_empty() && self.above.is_empty() && self.below.is_empty() && self.aside.is_empty()
    }

    /// The screen's blocks for one visit, each place's in order; each closure takes its
    /// arguments from parts of its own, `parts()`.
    pub(crate) async fn placed(&self, parts: impl Fn() -> Parts + Sync) -> laravel::Result<Placed> {
        Ok(Placed {
            header: fill(&self.header, &parts).await?,
            above: fill(&self.above, &parts).await?,
            below: fill(&self.below, &parts).await?,
            aside: fill(&self.aside, &parts).await?,
            aside_width: self
                .aside_width
                .css(["20rem", "28rem", "36rem", "100%"])
                .unwrap_or_else(|| "20rem".to_owned()),
        })
    }
}

/// The blocks of `fills`, those worked out each from parts of their own.
async fn fill(fills: &[Fill], parts: &(impl Fn() -> Parts + Sync)) -> laravel::Result<Vec<Block>> {
    let mut blocks = Vec::new();
    for fill in fills {
        match fill {
            Fill::Fixed(block) => blocks.push((**block).clone()),
            Fill::Live(live) => blocks.extend(live(parts()).await?),
        }
    }
    // A live block of a screen is drawn with it: fetching one alone would draw the whole screen.
    Block::draw_live(&mut blocks, &ScreenParts(parts), None).await;
    Ok(blocks)
}

/// The parts a screen's live blocks take their arguments from: each time with the screen's
/// record, when it has one.
struct ScreenParts<'a, F>(&'a F);

impl<F: Fn() -> Parts + Sync> crate::block::LiveParts for ScreenParts<'_, F> {
    async fn parts(&self, _takes_record: bool) -> laravel::Result<Parts> {
        Ok((self.0)())
    }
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
    list: Placing,
    create: Placing,
    edit: Placing,
    record: Placing,
    model: PhantomData<fn() -> M>,
}

impl<M> Default for Screens<M> {
    fn default() -> Self {
        Self {
            list: Placing::default(),
            create: Placing::default(),
            edit: Placing::default(),
            record: Placing::default(),
            model: PhantomData,
        }
    }
}

impl<M> Screens<M> {
    conditional!();

    /// The list: `.list(|list| list.above(..))`. Its blocks' closures take a `PageContext`.
    pub fn list(mut self, change: impl FnOnce(Places<InListScreen<M>>) -> Places<InListScreen<M>>) -> Self {
        Places::changed(&mut self.list, change);
        self
    }

    /// The page that creates a record. Its blocks' closures take a `PageContext`.
    pub fn create(mut self, change: impl FnOnce(Places<InCreateScreen<M>>) -> Places<InCreateScreen<M>>) -> Self {
        Places::changed(&mut self.create, change);
        self
    }

    /// The page that edits a record. Its blocks' closures may take the record's
    /// `RecordContext`.
    pub fn edit(mut self, change: impl FnOnce(Places<InEditScreen<M>>) -> Places<InEditScreen<M>>) -> Self {
        Places::changed(&mut self.edit, change);
        self
    }

    /// A record's own page. Its blocks' closures may take the record's `RecordContext`.
    pub fn record(mut self, change: impl FnOnce(Places<InRecordScreen<M>>) -> Places<InRecordScreen<M>>) -> Self {
        Places::changed(&mut self.record, change);
        self
    }

    pub(crate) const fn of(&self, which: Which) -> &Placing {
        match which {
            Which::List => &self.list,
            Which::Create => &self.create,
            Which::Edit => &self.edit,
            Which::Record => &self.record,
        }
    }

    /// The types of user the closures of every screen are written for.
    pub(crate) fn users(&self) -> impl Iterator<Item = UserType> + '_ {
        [&self.list, &self.create, &self.edit, &self.record]
            .into_iter()
            .flat_map(|placing| placing.users.iter().copied())
    }
}
