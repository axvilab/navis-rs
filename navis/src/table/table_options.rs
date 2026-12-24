//! The table as a whole: filters, row links, pages, sort, search and export.

use laravel::time::civil::Date;

use super::filter::Starts;
use super::*;
use crate::value::{FilterRange, Holds, Ranged, StartsWithValue};

impl<M: TableOf, C> Table<M, C> {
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
    pub fn filter<X: FilterOf<M::Row, K>, K>(self, column: X) -> Table<M, X::Cursor>
    where
        M: CanFilter,
    {
        Table::at(self.spec.filter(column))
    }

    /// How long typing in the filter just named pauses before it applies; the panel's
    /// [`debounce`](crate::Panel::debounce) otherwise. It follows a filter with one box to type
    /// in: one of text, or one [`at_least`](Self::at_least) counts. Filters of values to tick
    /// apply at once, and a range when the user is done with both its ends (Enter, its Apply
    /// button, or leaving its form): neither has a pause to set, so it doesn't compile there.
    ///
    /// ```ignore
    /// table.filter(Product::name).debounce(Duration::from_millis(300))
    /// ```
    #[must_use]
    pub fn debounce(mut self, pause: Duration) -> Self
    where
        C: TypedFilterCursor,
    {
        self.spec.last_filter().debounce = Some(pause);
        self
    }

    /// Sets the filter just named to this value when the list opens, until the user changes it or
    /// clears it: one of an enum's values, yes or no, or a text's words. A filter of choices takes
    /// it again for more than one. The filter shows as any other that is set, so the user sees what
    /// narrows the list and removes it.
    ///
    /// ```ignore
    /// table.filter(Order::status).default_value(OrderStatus::Placed).default_value(OrderStatus::Paid)
    /// ```
    ///
    /// An address that sets anything of the table, its search, sort, page, tab or a filter, says all
    /// of it: the filter starts set only where the address says nothing. A related list starts with
    /// it too; a card and a page's [`RecordList`](crate::block::RecordList), which have no filters,
    /// don't.
    ///
    /// A filter of numbers or dates takes [`default_range`](Self::default_range), so this doesn't
    /// compile there, nor after a relation's filter.
    ///
    /// # Panics
    ///
    /// At start, when the filter can't be set to the value, or one of yes and no or of text is
    /// given two.
    #[must_use]
    pub fn default_value<V, K>(mut self, value: V) -> Self
    where
        C: FilterCursor,
        C::Value: Holds<V> + StartsWithValue<K>,
        V: serde::Serialize,
    {
        let value = value_text(value);
        match &mut self.spec.last_filter().starts {
            Some(Starts::Values(values)) => values.push(value),
            starts => *starts = Some(Starts::Values(vec![value])),
        }
        self
    }

    /// Sets the filter just named, of numbers or dates, to this range when the list opens, until
    /// the user changes it or clears it, as [`default_value`](Self::default_value) does. The range
    /// is worked out on each visit from the day it is on the panel's clock, so "the last 30 days"
    /// moves on.
    ///
    /// ```ignore
    /// table.filter(Order::placed_at).default_range(|today| today.saturating_sub(30.days())..=today)
    /// table.filter(Order::total_cents).default_range(|_| 10_000..)
    /// ```
    ///
    /// Both ends are in the range, as in the filter's boxes: `from..=to`, `from..` or `..=to`.
    /// Moments are asked for by their days; money kept in cents takes cents, as its column does.
    ///
    /// # Panics
    ///
    /// At start, when the filter's own [`kind`](Self::kind) isn't set by a range.
    #[must_use]
    pub fn default_range<R>(mut self, range: impl Fn(Date) -> R + Send + Sync + 'static) -> Self
    where
        C: FilterCursor,
        C::Value: Ranged,
        R: FilterRange<<C::Value as Ranged>::End>,
    {
        let range = move |today| {
            let (from, to) = range(today).ends();
            (from.map(|from| from.to_string()), to.map(|to| to.to_string()))
        };
        self.spec.last_filter().starts = Some(Starts::Range(Arc::new(range)));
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
    /// When the filter just named is a belongs-to's, which leads to one record at most.
    #[must_use]
    #[track_caller]
    pub fn presence(mut self) -> Self
    where
        C: RelationFilterCursor,
    {
        self.spec.last_to_many_filter("presence").shape = filter::FilterShape::Has;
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
    /// When the filter just named is a belongs-to's, which picks records already.
    #[must_use]
    #[track_caller]
    pub fn records(mut self) -> Self
    where
        C: RelationFilterCursor,
    {
        self.spec.last_to_many_filter("records").shape = filter::FilterShape::Records;
        self
    }

    /// Makes the filter just named of a has-many or many-to-many keep the rows with at least
    /// the number of related records the user types, of those the user sees
    /// (`?orders=3`): a box for a whole number, which [`debounce`](Self::debounce) may follow.
    ///
    /// ```ignore
    /// table.filter(Customer::orders).at_least().debounce(Duration::from_millis(300))
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named is a belongs-to's, which leads to one record at most.
    #[must_use]
    #[track_caller]
    pub fn at_least(mut self) -> Table<M, OnCountFilter>
    where
        C: RelationFilterCursor,
    {
        self.spec.last_to_many_filter("at_least").shape = filter::FilterShape::AtLeast;
        Table::at(self.spec)
    }
}

impl<M: TableOf, C: Cursor> Table<M, C> {
    /// Where a click on a row leads, worked out from the row, and the first value of the
    /// record's card under another record ([`Relations::card`](crate::Relations::card)); `None`,
    /// or an empty text, for a row that leads where it would without it. Without it a row the
    /// user may change opens its form, as its edit button does.
    #[must_use]
    pub fn row_link<R: Into<Option<String>>>(
        self,
        address: impl Fn(&M::Row) -> R + Send + Sync + 'static,
    ) -> Table<M, C::Settled> {
        self.setting(|table| table.row_url = Some(row_text(address)))
    }

    /// Lets users put the columns in their own order in the column manager.
    #[must_use]
    pub fn reorderable_columns(self) -> Table<M, C::Settled> {
        self.setting(|table| table.reorderable = true)
    }

    /// Lays the column manager's list out in more than one column, for a table with many
    /// columns: `.column_manager_columns(Columns::Two)`. One column, in the table's order, by
    /// default; a long list scrolls inside the menu.
    #[must_use]
    pub fn column_manager_columns(self, columns: crate::form::Columns) -> Table<M, C::Settled> {
        self.setting(|table| table.manager_columns = columns)
    }

    /// How many rows a page shows until the user picks another size; the panel's
    /// [`per_page`](crate::Panel::per_page), 25, by default. It is one of the
    /// [`page_sizes`](Self::page_sizes).
    #[must_use]
    pub fn per_page(self, size: PageSize) -> Table<M, C::Settled> {
        self.setting(|table| table.per_page = Some(size))
    }

    /// The page sizes the user may pick: `.page_sizes([PageSize::Rows(20), PageSize::Rows(50),
    /// PageSize::All])`. The panel's [`page_sizes`](crate::Panel::page_sizes), 10, 25, 50 and
    /// 100, by default.
    #[must_use]
    pub fn page_sizes(self, sizes: impl IntoIterator<Item = PageSize>) -> Table<M, C::Settled> {
        self.setting(|table| table.page_sizes = Some(sizes.into_iter().collect()))
    }

    /// Shows every row, up to a thousand, with no page size to pick, rather than a page at a
    /// time: for a table that stays small.
    #[must_use]
    pub fn without_pages(self) -> Table<M, C::Settled> {
        self.setting(|table| table.paginated = false)
    }

    /// Whether the pages have links to the first and the last page beside previous and next;
    /// the panel's [`extreme_page_links`](crate::Panel::extreme_page_links), off, by default.
    #[must_use]
    pub fn extreme_page_links(self, shown: bool) -> Table<M, C::Settled> {
        self.setting(|table| table.extreme_links = Some(shown))
    }

    /// The order of the rows until the user sorts them. Newest first by default.
    #[must_use]
    pub fn default_sort<T>(self, column: Column<M::Row, T>, direction: Direction) -> Table<M, C::Settled>
    where
        M: CanSort,
    {
        self.setting(|table| table.default_sort = Some((column.name(), direction)))
    }

    /// How long typing in the search box pauses before it searches, for this table; the
    /// panel's [`debounce`](crate::Panel::debounce) otherwise. `Duration::ZERO` searches on
    /// every key.
    ///
    /// ```ignore
    /// table.search_debounce(Duration::from_millis(800))
    /// ```
    #[must_use]
    pub fn search_debounce(self, pause: Duration) -> Table<M, C::Settled> {
        self.setting(|table| table.search_debounce = Some(pause))
    }

    /// Where the rows' actions show: `RowActions::Menu`, the default, `RowActions::Inline` or
    /// `RowActions::FirstInline(2)`. An action's own [`shown`](crate::Action::shown) wins; the
    /// panel's [`row_actions`](crate::Panel::row_actions) otherwise.
    #[must_use]
    pub fn row_actions(self, placement: RowActions) -> Table<M, C::Settled> {
        self.setting(|table| table.row_actions = Some(placement))
    }

    /// How the rows' action buttons look: the icon alone (by default) or with its label.
    #[must_use]
    pub fn row_action_content(self, content: ButtonContent) -> Table<M, C::Settled> {
        self.setting(|table| table.action_content = Some(content))
    }

    /// How many of the values a filter is set to its chip names before it counts the rest, `0`
    /// to only count them; the panel's [`chip_values`](crate::Panel::chip_values) otherwise,
    /// two by default.
    #[must_use]
    pub fn chip_values(self, count: usize) -> Table<M, C::Settled> {
        self.setting(|table| table.chip_values = Some(count))
    }

    /// When the search box searches: as the user types (the default), only on Enter, or when
    /// the box loses the focus.
    ///
    /// ```ignore
    /// table.search_on(Trigger::Enter)
    /// ```
    #[must_use]
    pub fn search_on(self, on: Trigger) -> Table<M, C::Settled> {
        self.setting(|table| table.search_on = on)
    }

    /// Whether the list opens as its user left it: with the tab, the search, the filters, the
    /// group, the sort and the page size they last had, on the first page; the panel's
    /// [`remember_lists`](crate::Panel::remember_lists), off, by default.
    ///
    /// ```ignore
    /// table.remember(true)
    /// ```
    ///
    /// It is kept in the user's session, apart for each resource, until they sign out. The list's
    /// plain address, as in the menu, then leads to the address of that state; an address that sets
    /// anything of the table wins. What the table no longer has, or the user no longer gets, is left
    /// out. A related list isn't remembered, and nothing is with the `cookie` session driver.
    #[must_use]
    pub fn remember(self, on: bool) -> Table<M, C::Settled> {
        self.setting(|table| table.remember = Some(on))
    }

    /// No views to save of this list, in a panel with [`saved_views`](crate::Panel::saved_views).
    #[must_use]
    pub fn without_saved_views(self) -> Table<M, C::Settled> {
        self.setting(|table| table.saved_views = false)
    }

    /// What the table says while it has no rows at all: a heading, and what to do about it. Both are
    /// translated. Under them a resource's list offers its "New" and "Import" buttons to whoever may
    /// use them.
    ///
    /// ```ignore
    /// table.empty_state("Your catalogue is empty", "Add the first product or import a price list.")
    /// ```
    #[must_use]
    pub fn empty_state(self, heading: impl Into<String>, description: impl Into<String>) -> Table<M, C::Settled> {
        self.setting(|table| table.empty_state = Some((heading.into(), description.into())))
    }

    /// Doesn't count the rows: the table shows "previous" and "next" without page numbers or a
    /// total, which saves a query that is slow on very large tables.
    #[must_use]
    pub fn without_count(self) -> Table<M, C::Settled> {
        self.setting(|table| table.counted = false)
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
    /// has no "Export" button in its toolbar.
    ///
    /// The bar of the selected rows has "Export" too, in a related list as well, for those rows or
    /// for every record the list matches; so every row has a box.
    #[must_use]
    pub fn export_csv(self) -> Table<M, C::Settled> {
        self.setting(|table| table.export = true)
    }
}

impl<M: Model, C: Cursor> Table<M, C> {
    /// An "Import" button in the toolbar, for whoever may create the resource's records: a CSV file
    /// is read, its columns are matched to the fields of the resource's form, and each row goes
    /// through the form's input struct, as a form typed by hand does.
    ///
    /// ```ignore
    /// table.export_csv().import_csv(Import::new())
    /// ```
    ///
    /// The file may be in UTF-8, UTF-16 or a Windows encoding, with commas, semicolons, tabs or
    /// vertical bars: both are guessed, and the user may change them. A field of files, of several
    /// values or of rows isn't filled from a file. Every row is checked by the form's rules before
    /// any is saved, and those that aren't saved come back as a file with why.
    ///
    /// [`Import::match_by`](crate::Import::match_by) has rows change the records there are.
    ///
    /// # Panics
    ///
    /// At start, when the resource has no form for a new record, or none for a record its rows
    /// change, or that form has no field of the column they are matched by.
    #[must_use]
    pub fn import_csv<S>(self, import: crate::import::Import<M, S>) -> Table<M, C::Settled> {
        self.setting(|table| table.import = Some(import.spec()))
    }
}

impl<M: TableRow> TableSpec<M> {
    #[track_caller]
    fn filter<X: FilterOf<M, K>, K>(mut self, column: X) -> Self {
        let spec = match column.filter(&self.relations) {
            Ok(Filtered(spec)) => spec,
            Err(problem) => panic!("Navis: the table of `{}` {problem}", M::NAME),
        };
        let name = spec.name;
        assert!(
            self.filters.iter().all(|filter| filter.name != name),
            "Navis: the table of `{}` filters by `{name}` twice",
            M::NAME
        );
        self.filters.push(spec);
        self
    }

    /// Gives the filter just named its kind.
    pub(super) fn filter_kind(&mut self, kind: crate::kind::Filters) {
        let filter = self.last_filter();
        filter.shape = filter::FilterShape::Kind(kind);
        filter.plain_number = false;
    }

    /// The filter just named; a cursor on a filter has one.
    pub(super) fn last_filter(&mut self) -> &mut filter::FilterSpec {
        let model = M::NAME;
        self.filters
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a filter option before naming a filter"))
    }

    /// The filter just named, of a relation, which `.{option}()` changes; stops at start when
    /// it is a belongs-to's. Its type can't say: a belongs-to's method returns a query of the
    /// related model, as a has-many's does.
    #[track_caller]
    fn last_to_many_filter(&mut self, option: &str) -> &mut filter::FilterSpec {
        let model = M::NAME;
        let spec = self.last_filter();
        assert!(
            matches!(spec.relation, Some(filter::FilterRelation::Many { .. })),
            "Navis: the table of `{model}` sets `.{option}()` on its filter `{}`, a belongs-to's, which picks the one record a row leads to; `.presence()`, `.records()` and `.at_least()` follow the filter of a has-many, a relation through others or a many-to-many",
            spec.name
        );
        spec
    }
}
