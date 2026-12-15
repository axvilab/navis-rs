//! A block with a handler of its own, which the page may fetch alone: Live.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use laravel::axum::http::request::Parts;

use super::*;
use crate::state::{Extract, InLive, extract};

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// The shortest pace a block is fetched again at.
const FASTEST: Duration = Duration::from_secs(1);

/// A block worked out by a handler of its own, so a slow one needn't hold the page up and a
/// figure keeps up with the shop:
///
/// ```ignore
/// Page::new("Today in the shop")
///     .add(Live::new(visitors).refresh(Duration::from_secs(30)))
///     .add(Live::new(sales).lazy())
/// ```
///
/// It is drawn with the page unless it is [`lazy`](Self::lazy). Fetching it runs the page's
/// function again and finds the block in what that built, so a block the user doesn't get on the
/// page can't be fetched either. A handler that fails leaves a short message in the block's
/// place, with "Try again"; the rest of the page stays.
#[derive(Clone, Debug)]
#[must_use]
pub struct Live(pub(super) Block);

impl Live {
    /// The block `handler` works out: an `async fn` whose arguments are extractors, such as
    /// `PageContext<User>` or `Inject<Stats>`, returning `navis::Result` of any block, or of a
    /// `Vec<Block>` for several, one under another. On a record's page it may take the page's
    /// `RecordContext`.
    pub fn new<F, Args>(handler: F) -> Self
    where
        F: LiveHandler<Args>,
    {
        let mut block = Block::new("live");
        block.live = Some(LiveRun {
            key: handler_key(std::any::type_name::<F>()),
            takes_record: F::takes_record(),
            run: Arc::new(move |parts| handler.clone().call(parts)),
        });
        Self(block)
    }

    /// Fetched after the page, when the user scrolls to it: for a slow block, or one far down.
    /// Until then a placeholder keeps its room.
    pub fn lazy(mut self) -> Self {
        self.0.set("lazy", true);
        self
    }

    /// Fetched again this long after it last came, a second at the least, while the browser's
    /// tab is seen.
    pub fn refresh(mut self, every: Duration) -> Self {
        self.0.set("refresh", every.max(FASTEST).as_secs_f64());
        self
    }

    /// The room a [`lazy`](Self::lazy) block's placeholder keeps, so the page doesn't jump when
    /// the block comes: `Small`, as without it, is 8 rem, `Medium` 16, `Large` 24; or a
    /// [`Length`](crate::Length).
    pub fn placeholder_height(mut self, height: impl Into<Height>) -> Self {
        if let Some(height) = height.into().css(["8rem", "16rem", "24rem"]) {
            self.0.set("placeholder_height", height);
        }
        self
    }
}

/// What [`Live::new`] takes: an `async fn` whose arguments are extractors, returning
/// `navis::Result` of anything that turns into a [`Block`].
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't work out a live block",
    label = "not a live block's handler",
    note = "a live block's handler is an `async fn` returning `navis::Result` of a block, such as `navis::Result<Stat>` \
            or `navis::Result<Vec<Block>>`, whose arguments are extractors, such as `PageContext<User>`, \
            `Inject<Stats>` or `Query<Period>`; on a record's page `RecordContext<User, Model>` gives the page's record"
)]
pub trait LiveHandler<Args>: Clone + Send + Sync + 'static {
    /// Whether it takes the record of the page it is on.
    fn takes_record() -> bool;

    /// Extracts the arguments and works the block out.
    fn call(self, parts: Parts) -> Boxed<laravel::Result<Block>>;
}

/// `LiveHandler` for functions of so many extractors, as the framework's own `Handler` is
/// written for each number of arguments.
macro_rules! live_handler {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, B, $($kind,)*> LiveHandler<($($kind,)*)> for F
        where
            F: FnOnce($($kind),*) -> Fut + Clone + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<B>> + Send + 'static,
            B: Into<Block>,
            $($kind: Extract<InLive> + 'static,)*
        {
            fn takes_record() -> bool {
                false $(|| <$kind as Extract<InLive>>::takes_record())*
            }

            #[allow(unused_mut, unused_variables, reason = "a handler of no arguments extracts nothing")]
            fn call(self, mut parts: Parts) -> Boxed<laravel::Result<Block>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InLive>(&mut parts).await?;)*
                    self($($name),*).await.map(Into::into)
                })
            }
        }
    };
}

live_handler!();
live_handler!(A1 a1);
live_handler!(A1 a1, A2 a2);
live_handler!(A1 a1, A2 a2, A3 a3);
live_handler!(A1 a1, A2 a2, A3 a3, A4 a4);
live_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
live_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
live_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
live_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// A live block's handler, its type forgotten.
#[derive(Clone)]
pub(super) struct LiveRun {
    /// Its name among the page's live blocks: its function's.
    key: String,
    takes_record: bool,
    run: Arc<dyn Fn(Parts) -> Boxed<laravel::Result<Block>> + Send + Sync>,
}

impl std::fmt::Debug for LiveRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveRun")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// What the live blocks of one request take their arguments from: the request's parts, about a
/// record of the block's own when its handler takes one, which it says.
pub(crate) trait LiveParts: Sync {
    fn parts(&self, takes_record: bool) -> impl Future<Output = laravel::Result<Parts>> + Send;
}

/// Where a page's live blocks are fetched from.
pub(crate) struct Fetching {
    /// The page's address, up to the name of the block to fetch.
    pub part: String,
    /// The address that draws every block with the page, lazy ones too.
    pub everything: String,
    /// Whether this is that address.
    pub draws_everything: bool,
}

impl Block {
    /// Works out the live blocks among `blocks`, and names each, as a page's forms are, by its
    /// handler: a second one with the same handler is `visitors-2`. With `fetching`, a page's own
    /// blocks may be fetched alone, and a lazy one waits for that; without, as on a resource's
    /// screens, each is drawn in place. Says whether there are any.
    pub(crate) async fn draw_live(blocks: &mut [Self], source: &impl LiveParts, fetching: Option<&Fetching>) -> bool {
        let mut seen = HashMap::new();
        let mut live = Vec::new();
        Self::live_in(blocks, &mut live);
        let any = !live.is_empty();
        for block in live {
            let Some(run) = block.live.take() else { continue };
            let mut waits = false;
            if let Some(fetching) = fetching {
                let name = form_name(&run.key, &mut seen);
                block.set("url", format!("{}{name}", fetching.part));
                block.set("everything", fetching.everything.clone());
                block.set("name", name);
                waits = block.props.contains_key("lazy") && !fetching.draws_everything;
            }
            block.set("waits", waits);
            if !waits {
                block.children = vec![run.draw(source).await];
            }
        }
        any
    }

    /// What the live block named `name` among `blocks` shows now, as
    /// [`draw_live`](Self::draw_live) names them; `None` when there is none.
    pub(crate) async fn draw_part(blocks: &mut [Self], name: &str, source: &impl LiveParts) -> Option<Self> {
        let mut seen = HashMap::new();
        let mut live = Vec::new();
        Self::live_in(blocks, &mut live);
        let run = live
            .into_iter()
            .filter_map(|block| block.live.take())
            .find(|run| form_name(&run.key, &mut seen) == name)?;
        Some(run.draw(source).await)
    }

    /// The live blocks among `blocks` and the blocks inside them, in the page's order.
    fn live_in<'a>(blocks: &'a mut [Self], found: &mut Vec<&'a mut Self>) {
        for block in blocks {
            if block.live.is_some() {
                found.push(block);
            } else {
                Self::live_in(&mut block.children, found);
            }
        }
    }
}

impl LiveRun {
    /// The block its handler gives, or, when it fails, the message in its place. A live block
    /// inside it is drawn with it.
    // Boxed: a block in a block is drawn by this function again.
    fn draw<'a>(self, source: &'a impl LiveParts) -> Pin<Box<dyn Future<Output = Block> + Send + 'a>> {
        Box::pin(async move {
            let worked_out = match source.parts(self.takes_record).await {
                Ok(parts) => (self.run)(parts).await,
                Err(error) => Err(error),
            };
            match worked_out {
                Ok(mut block) => {
                    let drawn = std::slice::from_mut(&mut block);
                    without_forms(drawn, &self.key);
                    Block::draw_live(drawn, source, None).await;
                    block
                }
                Err(error) => {
                    laravel::report(error);
                    Block::new("live-failed")
                }
            }
        })
    }
}

/// Drops the forms among the blocks of the live block `key`: what a form sends is handled by
/// running the page's function again, which doesn't see it. A `Block` has no type left to refuse
/// it with: a debug build stops at the page that shows it, a release build leaves the form out
/// and logs it.
fn without_forms(blocks: &mut [Block], key: &str) {
    for block in blocks {
        if block.form.is_some() {
            mistake(&format!(
                "Navis: the live block `{key}` holds a form; a page's form goes on the page itself, beside the live block"
            ));
            *block = Block::new("group");
        }
        without_forms(&mut block.children, key);
    }
}

/// Reached when a live block is drawn where it isn't worked out: among a form's fields, or in a
/// section's actions or footer. It shows nothing there.
pub(super) fn misplaced<S: serde::Serializer>(_: &Option<LiveRun>, serializer: S) -> Result<S::Ok, S::Error> {
    mistake(
        "Navis: a `Live` block goes among the blocks of a page or of a resource's screen, not among a form's fields or \
         in the actions or the footer of another block",
    );
    serializer.serialize_none()
}

/// Says `message` about a page's code: a debug build stops there, a release build logs it.
pub(super) fn mistake(message: &str) {
    if cfg!(debug_assertions) {
        panic!("{message}");
    }
    tracing::warn!("{message}");
}
