//! A table of the application's own rows among a page's blocks, as a resource's list draws its
//! records: DataTable.

use std::any::Any;
use std::sync::Arc;

use super::live::mistake;
use super::*;
use crate::table::{TableData, TableOf, ValueFilters};

/// The rows of a [`TableData`] on a page of blocks, as the panel draws a resource's list: its
/// search, filters, tabs, sorting, pages, column manager and download, each as its table says.
///
/// ```ignore
/// #[navis::page(icon = Icon::Activity, label = "Requests")]
/// pub async fn requests(_cx: PageContext<User>) -> navis::Result<Page> {
///     Ok(Page::new("Requests").add(DataTable::<Traces>::new()))
/// }
/// ```
///
/// It goes on a page of the application's own, and on a page of a resource or of one of its
/// records (`#[navis::page(resource = Sites)]`), such as a site's checks as a tab of the site.
/// The table's state is the page's address, in the words a resource's list uses: `search`,
/// `sort`, `page`, `per_page`, `tab`, `group` and its filters by their names, and its download is
/// the page's address and `/export`. So a page has one table of rows; its other blocks show with
/// it. Who may open the page may see the rows; a column or a filter with its own
/// [`allowed`](crate::Table::allowed) shows only to those it lets in.
///
/// When reading the rows fails, the table shows that it couldn't be loaded, and the error goes to
/// the log, as a live block's does.
#[derive(Debug)]
#[must_use]
pub struct DataTable<S>(pub(super) Block, PhantomData<fn() -> S>);

impl<S> Clone for DataTable<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<S> From<DataTable<S>> for Block {
    fn from(table: DataTable<S>) -> Self {
        table.0
    }
}

impl<S> DataTable<S>
where
    S: TableData + TableOf<Row = <S as TableData>::Row, Narrow = <S as TableData>::Narrow, Filters = ValueFilters>,
{
    /// The rows of the data `S`, which `#[navis::table_data]` makes a table of, read from
    /// `S::default()`.
    #[allow(clippy::new_without_default, reason = "a block is made by `new`, as the others are")]
    pub fn new() -> Self
    where
        S: Default,
    {
        let mut block = Block::new("data-table");
        block.data = Some(DataAsk {
            name: crate::table::data::name_of::<S>(),
            data: Arc::new(S::default()),
        });
        Self(block, PhantomData)
    }
}

/// What a table of rows asks of its data, the data's type forgotten: the name its table is kept
/// under, and the data that reads the rows.
#[derive(Clone)]
pub(crate) struct DataAsk {
    pub name: String,
    pub data: Arc<dyn Any + Send + Sync>,
}

impl std::fmt::Debug for DataAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataAsk")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// A table of rows of a page, waiting to be drawn.
pub(crate) struct DataBlock<'a> {
    pub data: DataAsk,
    block: &'a mut Block,
}

impl DataBlock<'_> {
    /// Shows that the table couldn't be read.
    pub(crate) fn failed(self) {
        *self.block = Block::new("live-failed");
    }
}

impl Block {
    /// The table of rows among `blocks` and the blocks inside them. A page has one: the table's
    /// state is the page's address, which another would read too. A second stops the page in a
    /// debug build; a release build leaves it out and logs it.
    pub(crate) fn data_table(blocks: &mut [Self]) -> Option<DataBlock<'_>> {
        let mut found = Vec::new();
        Self::collect_data(blocks, &mut found);
        let mut found = found.into_iter();
        let first = found.next()?;
        for other in found {
            mistake(&format!(
                "Navis: a page shows one `DataTable`, whose state is the page's address; `{}` is a second one",
                other.data.name
            ));
            *other.block = Self::new("group");
        }
        Some(first)
    }

    fn collect_data<'a>(blocks: &'a mut [Self], found: &mut Vec<DataBlock<'a>>) {
        for block in blocks {
            if let Some(data) = block.data.take() {
                found.push(DataBlock { data, block });
                continue;
            }
            Self::collect_data(&mut block.children, found);
        }
    }
}

/// Reached when a table of rows is drawn where it isn't worked out: anywhere but among the blocks
/// of a page of the application's own, of a resource or of a record, such as on a resource's
/// screen, on the dashboard, in a live block or in a page's header.
pub(super) fn misplaced<S: serde::Serializer>(_: &Option<DataAsk>, serializer: S) -> Result<S::Ok, S::Error> {
    mistake(
        "Navis: a `DataTable` goes among the blocks of a page of the application's own, of a resource or of a \
         record, not on a resource's screen, on the dashboard, in a live block, in a header, among a form's fields or \
         in the actions or the footer of another block",
    );
    serializer.serialize_none()
}
