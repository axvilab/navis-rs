//! A resource's records among a page's blocks, drawn as its table draws them: RecordList.

use std::any::Any;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::model::{Column, Model};

use super::live::mistake;
use super::*;
use crate::relation::RelationSpec;
use crate::resource::{Queries, Relating};
use crate::table::{ColumnOf, ColumnSpec, Direction, Named, PageSize};

/// The records of the resource `R` on a page of blocks, as its own table shows them: the same
/// columns, links and row actions, without the table's search, filters, pages and bulk actions.
///
/// ```ignore
/// Section::new("Latest orders")
///     .actions([Button::link("All orders", url::list::<Orders>())])
///     .add(
///         RecordList::<Orders>::new()
///             .query(|orders| orders.filter(Order::status.eq(OrderStatus::Placed)))
///             .columns((Order::number, Order::customer, Order::total_cents))
///             .default_sort(Order::placed_at, Direction::Descending)
///             .per_page(PageSize::Rows(5)),
///     )
/// ```
///
/// Only the records the user sees in the resource are shown, whatever [`query`](Self::query)
/// asks for. A user who may not see the resource gets nothing at all, and neither the section
/// around the list, when it holds nothing else.
#[derive(Debug)]
#[must_use]
pub struct RecordList<R>(pub(super) Block, PhantomData<fn() -> R>);

impl<R> Clone for RecordList<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<R> From<RecordList<R>> for Block {
    fn from(list: RecordList<R>) -> Self {
        list.0
    }
}

impl<R: Queries + Relating> RecordList<R> {
    /// The resource's records as its table shows them before the user changes anything: its
    /// columns, its order, as many as its first page holds.
    #[allow(clippy::new_without_default, reason = "a block is made by `new`, as the others are")]
    pub fn new() -> Self {
        let mut block = Block::new("records");
        block.records = Some(Records {
            slug: R::SLUG.unwrap_or_default(),
            query: None,
            columns: None,
            sort: None,
            per_page: None,
            footers: true,
        });
        Self(block, PhantomData)
    }

    /// Narrows the records: `.query(|orders| orders.filter(Order::is_paid.eq(false)))`. It is
    /// given all of the model's records, and of those it keeps, the list shows the ones in the
    /// resource's own `fn query`: it can't show a record the user doesn't see in the resource.
    pub fn query(self, narrow: impl FnOnce(Builder<R::Model>) -> Builder<R::Model>) -> Self {
        self.asking(|records| {
            let query = records
                .query
                .take()
                .and_then(|query| query.downcast_ref::<Builder<R::Model>>().cloned())
                .unwrap_or_else(R::query);
            records.query = Some(Arc::new(narrow(query)));
        })
    }

    /// Which of the table's columns are shown, in this order: `(Order::number, Order::customer)`,
    /// up to eight, each looking as the table says. A relation to many records names each column
    /// the table shows of it. All of the table's columns, as the user arranged them, without it.
    ///
    /// A column the table doesn't show stops the page in a debug build; a release build leaves it
    /// out and logs it.
    pub fn columns<K>(self, columns: impl ListColumns<R::Model, K>) -> Self {
        let named = columns.named(&R::declared());
        self.asking(|records| {
            let mut picked = Vec::new();
            for column in named {
                match column {
                    Ok(named) => picked.push(named.picked()),
                    Err(why) => mistake(&format!("Navis: a `RecordList` of `{}` {why}", records.slug)),
                }
            }
            records.columns = Some(picked);
        })
    }

    /// The order of the records; the table's own without it.
    pub fn default_sort<T>(self, column: Column<R::Model, T>, direction: Direction) -> Self {
        self.asking(|records| records.sort = Some((column.name(), direction)))
    }

    /// How many records are shown at most; as many as the table's first page holds without it.
    pub fn per_page(self, size: PageSize) -> Self {
        self.asking(|records| records.per_page = Some(size))
    }

    /// Without what the table's columns come to under them, such as
    /// [`footer_sum`](crate::Table::footer_sum): a list of the last five orders would show the sum
    /// of them all.
    pub fn without_footers(self) -> Self {
        self.asking(|records| records.footers = false)
    }

    fn asking(mut self, set: impl FnOnce(&mut Records)) -> Self {
        if let Some(records) = &mut self.0.records {
            set(records);
        }
        self
    }
}

/// What [`RecordList::columns`] takes: columns and relations of the model `M`, in a tuple.
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't name columns of `{M}`'s table",
    label = "not a tuple of columns of this resource's model",
    note = "name columns and relations of the resource's model in a tuple, one to eight of them: `.columns((Order::number, Order::customer))`; one alone keeps its comma: `.columns((Order::number,))`"
)]
pub trait ListColumns<M: Model, K> {
    /// Each column it names, or why it can't be one.
    #[doc(hidden)]
    fn named(self, relations: &[RelationSpec]) -> Vec<Result<Named<M>, String>>;
}

macro_rules! list_columns {
    ($($column:ident $kind:ident $at:tt),+) => {
        #[diagnostic::do_not_recommend]
        impl<M: Model, $($column: ColumnOf<M, $kind>, $kind),+> ListColumns<M, ($($kind,)+)> for ($($column,)+) {
            fn named(self, relations: &[RelationSpec]) -> Vec<Result<Named<M>, String>> {
                vec![$(self.$at.named(relations)),+]
            }
        }
    };
}

list_columns!(C0 K0 0);
list_columns!(C0 K0 0, C1 K1 1);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2, C3 K3 3);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2, C3 K3 3, C4 K4 4);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2, C3 K3 3, C4 K4 4, C5 K5 5);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2, C3 K3 3, C4 K4 4, C5 K5 5, C6 K6 6);
list_columns!(C0 K0 0, C1 K1 1, C2 K2 2, C3 K3 3, C4 K4 4, C5 K5 5, C6 K6 6, C7 K7 7);

/// A column of the table a list picks.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Picked {
    /// The model's column of this name, or the belongs-to of this name or with this key.
    One(&'static str),
    /// Every column of the to-many relation of this name.
    Many(&'static str),
}

impl Picked {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::One(name) | Self::Many(name) => name,
        }
    }

    /// Whether it names the table's column `column`.
    pub(crate) fn is<M>(self, column: &ColumnSpec<M>) -> bool {
        match self {
            Self::One(name) => column.many.is_none() && column.shows(name),
            Self::Many(name) => column.many.as_ref().is_some_and(|many| many.relation == name),
        }
    }
}

/// What a list asks of its resource, the resource's type forgotten.
#[derive(Clone)]
pub(crate) struct Records {
    pub slug: &'static str,
    /// The model's records the list is narrowed to, a `Builder` of the resource's model.
    pub query: Option<Arc<dyn Any + Send + Sync>>,
    pub columns: Option<Vec<Picked>>,
    pub sort: Option<(&'static str, Direction)>,
    pub per_page: Option<PageSize>,
    /// Whether the columns keep their footers.
    pub footers: bool,
}

impl std::fmt::Debug for Records {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Records")
            .field("slug", &self.slug)
            .field("columns", &self.columns)
            .finish_non_exhaustive()
    }
}

/// A list of records of a page, waiting to be drawn, and the id it has there.
pub(crate) struct ListBlock<'a> {
    pub records: Records,
    pub id: String,
    block: &'a mut Block,
}

impl ListBlock<'_> {
    /// Puts in what the template draws the list with; nothing when the user may not see it.
    pub(crate) fn fill(self, list: Option<Value>) {
        match list {
            Some(Value::Object(list)) => self.block.props.extend(list),
            _ => self.block.kind = LEFT_OUT,
        }
    }
}

/// The kind of a list its user may not see, until [`Block::without_left_out`] takes it out.
const LEFT_OUT: &str = "left-out";

/// Numbers the lists of one page, so that each has ids of its own. Those of a live block are
/// counted by themselves, under its name: fetched alone they get the ids they had on the page.
#[derive(Default)]
pub(crate) struct ListIds(HashMap<String, usize>);

impl ListIds {
    /// The lists among `blocks` and the blocks inside them; `live` is the name of the live block
    /// they are in, empty outside one.
    pub(crate) fn lists_in<'a>(&mut self, blocks: &'a mut [Block], live: &str) -> Vec<ListBlock<'a>> {
        let mut found = Vec::new();
        self.collect(blocks, live, &mut found);
        found
    }

    fn collect<'a>(&mut self, blocks: &'a mut [Block], live: &str, found: &mut Vec<ListBlock<'a>>) {
        for block in blocks {
            if let Some(records) = block.records.take() {
                let count = self.0.entry(live.to_owned()).or_insert(0);
                *count += 1;
                let scope = if live.is_empty() {
                    String::new()
                } else {
                    format!("{live}-")
                };
                let id = format!("nv-records-{scope}{count}-{}", records.slug);
                found.push(ListBlock { records, id, block });
                continue;
            }
            let name = match block.props.get("name") {
                Some(Value::String(name)) if block.kind == "live" => Some(name.clone()),
                _ => None,
            };
            self.collect(&mut block.children, name.as_deref().unwrap_or(live), found);
        }
    }
}

impl Block {
    /// Takes out of `blocks` the lists their user may not see, with each block around one that
    /// held nothing else, such as a section, its heading and its buttons. Says whether it took
    /// any.
    pub(crate) fn without_left_out(blocks: &mut Vec<Self>) -> bool {
        let before = blocks.len();
        blocks.retain_mut(|block| {
            block.kind != LEFT_OUT && !(Self::without_left_out(&mut block.children) && block.children.is_empty())
        });
        blocks.len() < before
    }
}

/// Reached when a list is drawn where it isn't worked out: among a form's fields, whose form its
/// rows' buttons would be sent with, in a page's header, or in a section's actions or footer.
pub(super) fn misplaced<S: serde::Serializer>(_: &Option<Records>, serializer: S) -> Result<S::Ok, S::Error> {
    mistake(
        "Navis: a `RecordList` goes among the blocks of a page or of a resource's screen, not in a header, among a \
         form's fields or in the actions or the footer of another block",
    );
    serializer.serialize_none()
}
