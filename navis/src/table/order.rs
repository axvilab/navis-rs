//! The order users give the rows: the column that keeps it.

use super::*;
use laravel::model::UpdateBuilder;

use crate::value::WholeNumber;

/// The column that keeps the order of a table's rows.
pub(crate) struct RowOrder<M> {
    pub(crate) column: &'static str,
    /// Gives a record its position.
    pub(crate) place: Arc<dyn Place<M>>,
}

impl<M> Clone for RowOrder<M> {
    fn clone(&self) -> Self {
        Self {
            column: self.column,
            place: Arc::clone(&self.place),
        }
    }
}

/// Gives a record its position: sets the column that keeps the order to it on the record's update.
pub(crate) trait Place<M>: Send + Sync {
    fn place<'a>(&self, update: UpdateBuilder<'a, M>, position: i64) -> laravel::Result<UpdateBuilder<'a, M>>
    where
        M: Model;
}

/// The column of whole numbers `T` that keeps the order.
struct Placed<M, T>(Column<M, T>);

impl<M: Model, T> Place<M> for Placed<M, T>
where
    T: WholeNumber + serde::de::DeserializeOwned + IntoExpr + Clone + Send + Sync + 'static,
{
    fn place<'a>(&self, update: UpdateBuilder<'a, M>, position: i64) -> laravel::Result<UpdateBuilder<'a, M>> {
        let name = self.0.name();
        let value: T = serde_json::from_value(position.into())
            .map_err(|_| laravel::Error::msg(format!("Navis: `{name}` can't hold the position {position}")))?;
        Ok(update.set(self.0, value))
    }
}

impl<M: TableRow> TableSpec<M> {
    /// The table opened in the order of its rows, when users give them one.
    ///
    /// # Panics
    ///
    /// When it opens in another order, or never shows all of its rows together.
    pub(super) fn opened_by_row_order(mut self) -> Self {
        let Some(order) = &self.row_order else {
            return self;
        };
        let (model, opens) = (M::NAME, (order.column, Direction::Ascending));
        assert!(
            self.default_sort.is_none_or(|sort| sort == opens),
            "Navis: the table of `{model}` has `.reorderable_rows(..)` by `{}`, which is the order it opens in; leave out its `.default_sort(..)`",
            order.column
        );
        assert!(
            self.all_tab || self.tabs.is_empty(),
            "Navis: the table of `{model}` has `.reorderable_rows(..)`, which needs every row in one list; leave out its `.without_all_tab()`"
        );
        self.default_sort = Some(opens);
        self
    }
}

impl<M: Model, C: Cursor> Table<M, C> {
    /// Lets users put the rows in their own order, which this column of whole numbers keeps: the
    /// table opens sorted by it, and each row has a grip to drag it by, and buttons that move it
    /// up and down from the keyboard and without the script.
    ///
    /// ```ignore
    /// table.reorderable_rows(Task::position)
    /// ```
    ///
    /// Rows move only while the list shows all of them in that order: with no search, filter or
    /// tab set, not grouped and not sorted by another column. Who may move a record is who may
    /// `update` it, by the policy. A related list of a has-many orders the record's own rows, unless
    /// it is `.read_only()` or `.without_edit()`; a many-to-many's, a relation's through others, a
    /// card and a page's [`RecordList`](crate::block::RecordList) only show the order.
    ///
    /// The position isn't entered by anybody, so it doesn't go through the input struct: the panel
    /// works it out and sets it as `record.update()` does, with the model's hooks and events. Where
    /// there is no room for it between its new neighbours, as few of the rows beside it as it takes
    /// move by one, with one query and no hooks or events; their `updated_at` stays. Rows with no
    /// position come last, and those without one or with the same get their own with the first move.
    /// So the column can't be unique in the database.
    ///
    /// # Panics
    ///
    /// At start, when the table has a [`default_sort`](Self::default_sort) by another column, or
    /// tabs [without "All"](Self::without_all_tab).
    #[must_use]
    pub fn reorderable_rows<T>(self, column: Column<M, T>) -> Table<M, C::Settled>
    where
        T: WholeNumber + serde::de::DeserializeOwned + IntoExpr + Clone + Send + Sync + 'static,
    {
        let name = column.name();
        self.setting(|table| {
            table.row_order = Some(RowOrder {
                column: name,
                place: Arc::new(Placed(column)),
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use laravel::model::model;

    use super::*;

    #[model]
    pub struct Step {
        pub id: i64,
        pub name: String,
        pub position: Option<i32>,
    }

    fn table() -> Table<Step> {
        Table::generated(Vec::new()).reorderable_rows(Step::position)
    }

    #[test]
    fn the_table_opens_in_that_order() {
        let opens = Some(("position", Direction::Ascending));
        assert_eq!(table().finished().checked().default_sort, opens);
        let sorted = table().default_sort(Step::position, Direction::Ascending);
        assert_eq!(sorted.finished().checked().default_sort, opens);
    }

    #[test]
    #[should_panic(expected = "which is the order it opens in; leave out its `.default_sort(..)`")]
    fn another_order_stops_the_start() {
        let sorted = table().default_sort(Step::name, Direction::Ascending);
        let _ = sorted.finished().checked();
    }

    #[test]
    #[should_panic(expected = "which needs every row in one list; leave out its `.without_all_tab()`")]
    fn no_list_of_every_row_stops_the_start() {
        let tabs = table().tab("First", Step::id.lt(3)).without_all_tab();
        let _ = tabs.finished().checked();
    }
}
