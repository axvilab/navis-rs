//! The table as a whole: filters, row links, pages, sort, search and export.

use super::*;

impl<M: Model, C> Table<M, C> {
    /// Lets users narrow the rows by this column of the model, with what its type asks for: any
    /// of an enum's values, yes or no, a range of dates or of numbers, or words in a text. The
    /// filter takes its heading and its money from the table's column of the same name, if the
    /// table shows one.
    ///
    /// A relation the resource lists filters through the related resource, among the records
    /// the user sees there: a belongs-to by the records picked (`?customer=3,7`), a
    /// many-to-many by the records picked, keeping the rows linked to any of them
    /// (`?tags=1,4`), and a has-many or a relation through others by whether a row has any
    /// (`?orders=yes`). [`presence`](Self::presence) asks a many-to-many whether there are any
    /// too, [`records`](Self::records) has the others pick records, and
    /// [`at_least`](Self::at_least) asks any of them for a fewest number. Users who don't see the
    /// related resource don't get the filter.
    ///
    /// ```ignore
    /// table.filter(Product::status).filter(Product::released_on).filter(Product::price_cents)
    /// table.filter(Order::customer)
    /// table.filter(Post::tags)
    /// table.filter(Customer::orders)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column holds a kind of value no filter is made for, such as a list, the
    /// relation isn't one the resource lists, or the name is filtered by twice.
    #[must_use]
    #[track_caller]
    pub fn filter<X: FilterOf<M, K>, K>(self, column: X) -> Table<M, X::Cursor> {
        self.recast::<NoItem>().filter_in(column).recast()
    }

    /// Where a click on a row leads, worked out from the row, and the first value of the
    /// record's card under another record ([`Relations::card`](crate::Relations::card)); `None`,
    /// or an empty text, for a row that leads where it would without it. Without it a row the
    /// user may change opens its form, as its edit button does.
    #[must_use]
    pub fn row_link<R: Into<Option<String>>>(
        mut self,
        address: impl Fn(&M) -> R + Send + Sync + 'static,
    ) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.row_url = Some(Arc::new(move |model| address(model).into()));
        self.recast()
    }

    /// Where a click on a row leads, worked out from the row.
    #[deprecated(since = "0.5.0", note = "use `.row_link(..)`")]
    #[must_use]
    pub fn row_url(self, address: impl Fn(&M) -> String + Send + Sync + 'static) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.row_link(address)
    }

    /// Lets users put the columns in their own order in the column manager.
    #[must_use]
    pub fn reorderable_columns(mut self) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.reorderable = true;
        self.recast()
    }

    /// Lays the column manager's list out in more than one column, for a table with many
    /// columns: `.column_manager_columns(Columns::Two)`. One column, in the table's order, by
    /// default; a long list scrolls inside the menu.
    #[must_use]
    pub fn column_manager_columns(mut self, columns: crate::form::Columns) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.manager_columns = columns;
        self.recast()
    }

    /// How many rows a page shows until the user picks another size; the panel's
    /// [`per_page`](crate::Panel::per_page), 25, by default. It is one of the
    /// [`page_sizes`](Self::page_sizes).
    #[must_use]
    pub fn per_page(mut self, rows: u64) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.per_page = Some(rows);
        self.recast()
    }

    /// The page sizes the user may pick: `.page_sizes([PageSize::Rows(20), PageSize::Rows(50),
    /// PageSize::All])`. The panel's [`page_sizes`](crate::Panel::page_sizes), 10, 25, 50 and
    /// 100, by default.
    #[must_use]
    pub fn page_sizes(mut self, sizes: impl IntoIterator<Item = PageSize>) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.page_sizes = Some(sizes.into_iter().collect());
        self.recast()
    }

    /// Whether the table shows its rows a page at a time: on by default. Off, it shows every
    /// row, up to a thousand, with no page size to pick: for a table that stays small.
    #[must_use]
    pub fn paginated(mut self, paginated: bool) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.paginated = paginated;
        self.recast()
    }

    /// Whether the pages have links to the first and the last page beside previous and next;
    /// the panel's [`extreme_page_links`](crate::Panel::extreme_page_links), off, by default.
    #[must_use]
    pub fn extreme_page_links(mut self, shown: bool) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.extreme_links = Some(shown);
        self.recast()
    }

    /// The order of the rows until the user sorts them. Newest first by default.
    #[must_use]
    pub fn default_sort<T>(mut self, column: Column<M, T>, direction: Direction) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.default_sort = Some((column.name(), direction));
        self.recast()
    }

    /// How long typing in the search box pauses before it searches, for this table; the
    /// panel's [`debounce`](crate::Panel::debounce) otherwise. `Duration::ZERO` searches on
    /// every key.
    ///
    /// ```ignore
    /// table.search_debounce(Duration::from_millis(800))
    /// ```
    #[must_use]
    pub fn search_debounce(mut self, pause: Duration) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.search_debounce = Some(pause);
        self.recast()
    }

    /// Where the rows' actions show besides edit: `RowActions::Menu`, `RowActions::Inline` or
    /// `RowActions::FirstInline(2)`. An action's own [`shown`](crate::Action::shown) wins; the
    /// panel's [`row_actions`](crate::Panel::row_actions) otherwise.
    #[must_use]
    pub fn row_actions(mut self, placement: RowActions) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.row_actions = Some(placement);
        self.recast()
    }

    /// How the rows' action buttons look: the icon alone (by default) or with its label.
    #[must_use]
    pub fn row_action_content(mut self, content: ButtonContent) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.action_content = Some(content);
        self.recast()
    }

    /// How the rows' action buttons look.
    #[deprecated(since = "0.4.0", note = "use `.row_action_content(..)`")]
    #[must_use]
    pub fn row_action_look(self, content: ButtonContent) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.row_action_content(content)
    }

    /// How many of the values a filter is set to its chip names before it counts the rest;
    /// the panel's [`chip_values`](crate::Panel::chip_values) otherwise, two by default.
    #[must_use]
    pub fn chip_values(mut self, count: usize) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.chip_values = Some(count.max(1));
        self.recast()
    }

    /// When the search box searches: as the user types (the default), only on Enter, or when
    /// the box loses the focus.
    ///
    /// ```ignore
    /// table.search_on(Trigger::Enter)
    /// ```
    #[must_use]
    pub fn search_on(mut self, on: Trigger) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.search_on = on;
        self.recast()
    }

    /// How long typing in the boxes of the filter named last pauses before it applies; the
    /// panel's [`debounce`](crate::Panel::debounce) otherwise. Filters of values to tick apply
    /// at once, and a range when the user is done with both its ends (Enter, its Apply button,
    /// or leaving its form), so neither takes a pause.
    ///
    /// ```ignore
    /// table.filter(Product::name).debounce(Duration::from_millis(300))
    /// ```
    ///
    /// # Panics
    ///
    /// When the table names no filter before it.
    #[must_use]
    pub fn debounce(mut self, pause: Duration) -> Self {
        let model = M::META.name;
        let filter = self
            .filters
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a debounce before naming a filter"));
        filter.debounce = Some(pause);
        self
    }

    /// Makes the filter just named of a many-to-many ask whether a row has any related record
    /// the user sees, or none (`?tags=yes`, `?tags=no`), in place of picking the records. A
    /// has-many's filter asks this already.
    ///
    /// ```ignore
    /// table.filter(Post::tags).presence()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn presence(mut self) -> Self {
        self.last_to_many_filter("asks whether there are any").kind = filter::FilterKind::Has;
        self
    }

    /// Makes the filter just named of a has-many or a relation through others keep the rows
    /// with any of the related records picked (`?lines=4,9`), among those the user sees, in
    /// place of asking whether there are any. A many-to-many's filter picks records already.
    ///
    /// ```ignore
    /// table.filter(Customer::lines).records()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn records(mut self) -> Self {
        self.last_to_many_filter("picks records").kind = filter::FilterKind::Records;
        self
    }

    /// Makes the filter just named of a has-many or many-to-many keep the rows with at least
    /// the number of related records the user types, of those the user sees
    /// (`?orders=3`): a box for a whole number.
    ///
    /// ```ignore
    /// table.filter(Customer::orders).at_least()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn at_least(mut self) -> Self {
        self.last_to_many_filter("counts").kind = filter::FilterKind::AtLeast;
        self
    }

    /// The filter just named, which `what` changes: one of a has-many or many-to-many.
    #[track_caller]
    fn last_to_many_filter(&mut self, what: &str) -> &mut filter::FilterSpec {
        let model = M::META.name;
        match self.filters.last_mut() {
            Some(spec) if matches!(spec.relation, Some(filter::FilterRelation::Many { .. })) => spec,
            Some(spec) => panic!(
                "Navis: the table of `{model}` {what} in its filter `{}`, which isn't a has-many or many-to-many",
                spec.name
            ),
            None => panic!("Navis: the table of `{model}` {what} in a filter before naming one"),
        }
    }

    /// Doesn't count the rows: the table shows "previous" and "next" without page numbers or a
    /// total, which saves a query that is slow on very large tables.
    #[must_use]
    pub fn without_count(mut self) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.counted = false;
        self.recast()
    }

    /// An "Export" button in the toolbar that downloads the table as it is shown, as CSV: its
    /// search, filters and sort, the columns the user shows in their order, every page. The
    /// file is written as it is sent, a few hundred rows at a time, so a large table never sits
    /// in memory. Headings are in the user's language, with a money column's currency
    /// (`Price (USD)`); values are raw, for a spreadsheet to compute with: numbers with a dot,
    /// money in whole units (`19.99`), dates and times ISO 8601, moments in UTC (`…Z`), yes or
    /// no as `true` and `false`, an enum's value as stored. RFC 4180: commas, quotes where
    /// needed, CRLF; UTF-8 with a byte order mark, which Excel needs to read anything but
    /// English, and other programs skip. A text that a spreadsheet would run as a formula
    /// (`=`, `+`, `-`, `@` first) starts with `'`. Whoever may see the table may export it.
    /// The resource's own table only: the same table as a related list under another record
    /// has no "Export" button.
    #[must_use]
    pub fn export_csv(mut self) -> Table<M, C::Settled>
    where
        C: Cursor,
    {
        self.export = true;
        self.recast()
    }
}

impl<M: Model> Table<M> {
    #[track_caller]
    fn filter_in<X: FilterOf<M, K>, K>(mut self, column: X) -> Self {
        let spec = match column.filter(&self.relations) {
            Ok(Filtered(spec)) => spec,
            Err(problem) => panic!("Navis: the table of `{}` {problem}", M::META.name),
        };
        let name = spec.name;
        assert!(
            self.filters.iter().all(|filter| filter.name != name),
            "Navis: the table of `{}` filters by `{name}` twice",
            M::META.name
        );
        self.filters.push(spec);
        self
    }
}
