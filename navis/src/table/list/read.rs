//! Who reads a table's rows: a page of them for the list, every row for a download.

use super::*;

/// Who reads the rows of a table of `Self::Row`, whatever holds them.
pub(crate) trait Reads {
    type Row: TableRow;

    /// The page of rows `state` asks for, and the links of the table's tabs over them.
    async fn page(
        &self,
        shape: &Shape<'_, Self::Row>,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<(Page<Self::Row>, Vec<TabLink>)>;

    /// Every row `state` finds, or only those of `keys`, in its order, a chunk at a time.
    async fn chunks(
        &self,
        shape: &Shape<'_, Self::Row>,
        state: &ListState,
        keys: Option<&[String]>,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<BoxStream<'static, laravel::Result<Vec<Self::Row>>>>;
}
