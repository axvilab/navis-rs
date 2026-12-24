//! Building a table: its columns, belongs-to and to-many columns, computed columns, and the checks
//! at start.

use super::*;
use crate::kind::Filters;

impl<M: TableOf> Table<M> {
    /// The table generated from the model, for the resource's `fn table` to change.
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self::at(TableSpec::generated(relations))
    }
}

impl<M: TableRow> TableSpec<M> {
    /// The table generated from the model: a column for each of its columns, the key of a
    /// listed belongs-to, or the type and key of a listed morph-to, showing the related record
    /// instead. `updated_at` starts hidden.
    fn generated(relations: Vec<RelationSpec>) -> Self {
        Self {
            generated: M::columns()
                .iter()
                .filter(|field| {
                    relations.iter().all(|relation| {
                        !matches!(relation.kind, RelationKind::MorphTo { type_column, .. } if type_column == field.name)
                    })
                })
                .map(|field| {
                    relations
                        .iter()
                        .find_map(|relation| match relation.kind {
                            RelationKind::BelongsTo { foreign_key, .. } if foreign_key == field.name => {
                                ColumnSpec::of_relation(relation, Read::Field(field.value, field.field))
                            }
                            RelationKind::MorphTo { id_column, .. } if id_column == field.name => {
                                ColumnSpec::of_morph(relation)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| {
                            let mut column = ColumnSpec::new(field.name, Read::Field(field.value, field.field));
                            // Rarely asked for, and wide: it leaves its room to the others.
                            if field.name == "updated_at" {
                                column.toggle = Toggle::Hidden;
                            }
                            column
                        })
                })
                .collect(),
            named: Vec::new(),
            per_page: None,
            page_sizes: None,
            paginated: true,
            extreme_links: None,
            default_sort: None,
            counted: true,
            remember: None,
            saved_views: true,
            empty_state: None,
            groups: Vec::new(),
            row_groups: Vec::new(),
            row_order: None,
            reorderable: false,
            manager_columns: crate::form::Columns::One,
            row_url: None,
            filters: Vec::new(),
            tabs: Vec::new(),
            all_tab: true,
            search_debounce: None,
            chip_values: None,
            search_on: Trigger::Typing,
            export: false,
            import: None,
            row_actions: None,
            action_content: None,
            relations,
        }
    }

    /// Whether the resource named its columns, so each of them shows whatever the model hides
    /// from JSON.
    pub(crate) fn is_named(&self) -> bool {
        !self.named.is_empty()
    }

    /// The columns to show.
    pub(crate) fn columns(&self) -> &[ColumnSpec<M>] {
        if self.named.is_empty() {
            &self.generated
        } else {
            &self.named
        }
    }

    /// The column `name` of the model as the table shows it: named, else generated.
    pub(crate) fn spec(&self, name: &str) -> Option<&ColumnSpec<M>> {
        self.named
            .iter()
            .chain(&self.generated)
            .find(|column| column.name == name && !column.leads_to_one())
    }

    /// The table a record's page reads its values with: a column for each of `names` (a
    /// column of the model, the key of a belongs-to, a many-to-many's name), the resource's own
    /// where it has one, else as the generated table has it, else a many-to-many's titles. A
    /// name no column can show is left out. A column's line under its value stays in the
    /// table: on the page every value is an entry of its own.
    pub(crate) fn for_record(mut self, names: &[&'static str]) -> Self {
        let mut taken = Vec::new();
        for name in names {
            let found = match self.named.iter().position(|column| column.shows(name)) {
                Some(at) => Some(self.named.remove(at)),
                None => self
                    .generated
                    .iter()
                    .position(|column| column.shows(name))
                    .map(|at| self.generated.remove(at)),
            };
            if let Some(mut column) = found.or_else(|| self.titles_of(name)) {
                column.description = None;
                taken.push(column);
            }
        }
        self.named = taken;
        self
    }

    /// The table without what its columns come to.
    pub(crate) fn without_footers(mut self) -> Self {
        for column in self.named.iter_mut().chain(&mut self.generated) {
            column.footers.clear();
        }
        self
    }

    /// The table as a list of records on a page shows it: without its search, sorting, filters,
    /// tabs, groups, download and count, with only the columns `picked`, when there are any, which then show
    /// whatever the user hid.
    pub(crate) fn for_list(
        mut self,
        picked: Vec<ColumnSpec<M>>,
        sort: Option<(&'static str, Direction)>,
        per_page: Option<PageSize>,
    ) -> Self {
        if !picked.is_empty() {
            self.named = picked;
            for column in &mut self.named {
                column.toggle = Toggle::Fixed;
            }
        }
        for column in self.named.iter_mut().chain(&mut self.generated) {
            column.searchable = Some(false);
            column.sortable = Some(false);
        }
        self.filters = Vec::new();
        self.tabs = Vec::new();
        self.row_groups = Vec::new();
        self.all_tab = true;
        self.export = false;
        self.import = None;
        self.counted = false;
        self.remember = Some(false);
        self.saved_views = false;
        self.default_sort = sort.or(self.default_sort);
        if per_page.is_some() {
            self.per_page = per_page;
            self.paginated = true;
        }
        self
    }

    /// The column of a record's page that shows `name`.
    pub(crate) fn record_column_mut(&mut self, name: &str) -> Option<&mut ColumnSpec<M>> {
        self.named.iter_mut().find(|column| column.shows(name))
    }

    /// Money as the form shows it, for the columns that set no look of their own.
    pub(crate) fn money_as(mut self, money: &[crate::form::Money]) -> Self {
        for column in &mut self.named {
            if column.kind.is_some() || column.leads_to_one() || column.many.is_some() {
                continue;
            }
            if let Some(money) = money.iter().find(|money| money.field == column.name) {
                column.kind = Some(if money.minor {
                    Shows::new::<_, i64>(MinorMoneyKind::new(money.currency))
                } else {
                    Shows::new::<_, f64>(MoneyKind::new(money.currency))
                });
            }
        }
        self
    }

    /// Each column of files reads them from the disk the form's file field of its name keeps
    /// them on.
    pub(crate) fn on_disks(mut self, shelves: &[crate::form::upload::Shelf]) -> Self {
        for column in self.generated.iter_mut().chain(&mut self.named) {
            if let Some(shelf) = shelves.iter().find(|shelf| shelf.field == column.name) {
                column.disk = Some(shelf.disk.clone());
            }
        }
        self
    }

    /// The column of the titles of the many-to-many `name`, when it is one.
    fn titles_of(&self, name: &'static str) -> Option<ColumnSpec<M>> {
        let relation = self.relations.iter().find(|relation| relation.name == name)?;
        let make = relation.titles.as_ref()?.downcast_ref::<ManyMaker<M>>()?;
        let mut column = ColumnSpec::new(name, Read::column(M::key_name())?);
        column.many = Some(make());
        Some(column)
    }

    /// Makes the panel's range of numbers of a filter whose column shows money a range of that
    /// money, typed in whole units.
    pub(crate) fn money_filters(&mut self) {
        for index in 0..self.filters.len() {
            let filter = &self.filters[index];
            if !filter.plain_number {
                continue;
            }
            let money = self
                .columns()
                .iter()
                .find(|column| column.name == filter.name)
                .and_then(ColumnSpec::money);
            let kind = match money {
                Some((currency, true)) => Filters::portable::<_, i64>(MinorMoneyKind::new(currency)),
                Some((currency, false)) => Filters::portable::<_, f64>(MoneyKind::new(currency)),
                None => continue,
            };
            self.filters[index].shape = filter::FilterShape::Kind(kind);
        }
    }

    /// Marks the columns that hold one of an enum's values, with the values: those the table
    /// filters by such values and those in `choices`, the form's fields of an enum.
    pub(crate) fn mark_choices(mut self, choices: &[(&str, Vec<&'static str>)]) -> Self {
        let enums: Vec<(&str, Vec<&'static str>)> = self
            .filters
            .iter()
            .filter_map(|filter| Some((filter.name, filter.values.clone()?)))
            .chain(choices.iter().cloned())
            .collect();
        for column in self.generated.iter_mut().chain(self.named.iter_mut()) {
            if column.is_computed() || column.leads_to_one() {
                continue;
            }
            column.choices = enums
                .iter()
                .find(|(name, _)| *name == column.name)
                .map(|(_, values)| values.clone());
        }
        self
    }

    #[track_caller]
    fn column<X: ColumnOf<M, K>, K>(mut self, column: X) -> Self {
        let named = match column.named(&self.relations) {
            Ok(Named(named)) => named,
            Err(problem) => panic!("Navis: the table of `{}` {problem}", M::NAME),
        };
        let name = match named {
            NamedKind::Plain(name) => name,
            NamedKind::Many(name, many) => {
                // `.count()` and its kin rename the column after this, so a name used twice is
                // found once the table is built: `checked`.
                let key = M::key_name();
                let Some(read) = Read::column(key) else {
                    panic!("Navis: `{}` has no column `{key}`", M::NAME);
                };
                let mut column = ColumnSpec::new(name, read);
                column.many = Some(*many);
                self.named.push(column);
                return self;
            }
        };
        assert!(
            self.named.iter().all(|named| named.name != name),
            "Navis: the table of `{}` names the column `{name}` twice",
            M::NAME
        );
        if let Some(relation) = self.relations.iter().find(|relation| relation.name == name) {
            let column = match relation.kind {
                RelationKind::BelongsTo { foreign_key, .. } => {
                    Read::column(foreign_key).and_then(|read| ColumnSpec::of_relation(relation, read))
                }
                _ => ColumnSpec::of_morph(relation),
            };
            let Some(column) = column else {
                panic!("Navis: `{}` has no column that holds the key of `{name}`", M::NAME);
            };
            self.named.push(column);
            return self;
        }
        let Some(read) = Read::column(name) else {
            panic!("Navis: `{}` has no column `{name}`", M::NAME);
        };
        self.named.push(ColumnSpec::new(name, read));
        self
    }
}

impl<M: Model> TableSpec<M> {
    #[track_caller]
    fn show<N: Model, T>(mut self, column: Column<N, T>) -> Self {
        let model = M::NAME;
        let last = self.last();
        // The cursor took only a relation to `N` whose method returns a query: a belongs-to,
        // or a to-many relation, which the types don't tell apart.
        let Some(relation) = last.relation.as_mut() else {
            panic!(
                "Navis: the table of `{model}` shows a column of `{}` in `{}`, a to-many relation, which shows titles, `.count()` or another aggregate; `.show(..)` names what a belongs-to shows",
                N::META.name,
                last.name
            );
        };
        relation.show = Some(column.name());
        self
    }

    /// The to-many column being described, for the option `what`.
    #[track_caller]
    fn many(&mut self, what: &str) -> &mut ManyColumn<M> {
        let model = M::NAME;
        let last = self.last();
        let name = last.name.clone();
        match last.many.as_mut() {
            Some(many) => many,
            // The cursor took only a relation's column; a belongs-to looks like a has-many in
            // its type.
            None => panic!(
                "Navis: the table of `{model}` {what} in `{name}`, a belongs-to, which shows one record: its title, or its column `.show(..)` names"
            ),
        }
    }

    /// The typed start of the to-many column being described, whose related model must be `N`.
    #[track_caller]
    fn eager_of<N: Model>(&mut self, what: &str) -> EagerOf<M, N> {
        let model = M::NAME;
        let name = self.last().name.clone();
        let many = self.many(what);
        match many.eager.downcast_ref::<EagerOf<M, N>>() {
            Some(eager) => Arc::clone(eager),
            None => panic!(
                "Navis: the table of `{model}` {what} of `{}` in `{name}`, which leads to `{}`",
                N::META.name,
                many.related_name
            ),
        }
    }

    #[track_caller]
    fn count(mut self) -> Self {
        self.many("counts").shows = Many::Count;
        self.renamed()
    }

    #[track_caller]
    fn exists(mut self) -> Self {
        self.many("asks whether records exist").shows = Many::Exists;
        self.renamed()
    }

    #[track_caller]
    fn sum<N: Model, T: Numeric + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Sum: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("adds up a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_sum(eager(condition), column));
        self.aggregate(Function::Sum, column.name(), load, from_json::<T::Sum>())
    }

    #[track_caller]
    fn max<N: Model, T: Ordered + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Value: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("picks the largest value of a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_max(eager(condition), column));
        self.aggregate(Function::Max, column.name(), load, from_json::<T::Value>())
    }

    #[track_caller]
    fn min<N: Model, T: Ordered + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Value: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("picks the smallest value of a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_min(eager(condition), column));
        self.aggregate(Function::Min, column.name(), load, from_json::<T::Value>())
    }

    #[track_caller]
    fn avg<N: Model, T: Numeric + 'static>(mut self, column: Column<N, T>) -> Self {
        let eager = self.eager_of::<N>("averages a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_avg(eager(condition), column));
        self.aggregate(Function::Avg, column.name(), load, from_json::<f64>())
    }

    #[track_caller]
    fn aggregate(mut self, function: Function, column: &'static str, load: Load<M>, read: FromJson) -> Self {
        let many = self.many("computes over a column");
        many.shows = Many::Of(function, column);
        many.of = Some((load, read));
        self.renamed()
    }

    /// Names the to-many column being described by its relation and what it shows, as the
    /// framework names the value: `orders_count`, `orders_sum_total_cents`.
    #[track_caller]
    fn renamed(mut self) -> Self {
        let column = self.last();
        let Some(many) = &column.many else {
            return self;
        };
        column.name = Cow::Owned(many.shows.key(many.relation));
        self
    }

    #[track_caller]
    fn at_most(mut self, titles: u8) -> Self {
        let model = M::NAME;
        let many = self.many("shows at most some titles");
        assert!(
            matches!(many.shows, Many::Titles(_)) && titles > 0,
            "Navis: the table of `{model}` shows at most {titles} titles where it shows no titles or none"
        );
        many.shows = Many::Titles(titles);
        self
    }

    #[track_caller]
    fn without_expanding(mut self) -> Self {
        self.many("expands its titles").expandable = false;
        self
    }
}

impl<M: TableRow> TableSpec<M> {
    /// The column being described: the last one named.
    pub(super) fn last(&mut self) -> &mut ColumnSpec<M> {
        let model = M::NAME;
        self.named
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a column option before naming a column"))
    }

    /// Stops at start when a relation's column is sorted by without a column of the related
    /// model to sort by.
    /// Stops at start when the table of the [`TableData`](crate::TableData) `data` has a filter
    /// whose kind can't say what it keeps as values.
    #[track_caller]
    pub(crate) fn data_checked(&self, data: &str) {
        for filter in &self.filters {
            let portable = match &filter.shape {
                filter::FilterShape::Kind(kind) => kind.is_portable(),
                _ => false,
            };
            assert!(
                portable,
                "Navis: the table of `{data}` filters by `{}` with a kind that only writes a query; a `TableData` filters with a `RowFilterKind`",
                filter.name
            );
        }
    }

    pub(crate) fn checked(self) -> Self {
        match (&self.page_sizes, self.per_page) {
            (Some(sizes), first) => pages_checked(M::NAME, "table", sizes, first),
            // Without sizes of its own the first joins the panel's.
            (None, Some(first)) => pages_checked(M::NAME, "table", &[first], None),
            (None, None) => {}
        }
        self.check_tabs();
        for filter in &self.filters {
            filter.check_starts(M::NAME);
        }
        for (at, column) in self.named.iter().enumerate() {
            assert!(
                self.named[..at].iter().all(|named| named.name != column.name),
                "Navis: the table of `{}` names the column `{}` twice",
                M::NAME,
                column.name
            );
            if let Some(relation) = &column.relation {
                assert!(
                    column.sortable != Some(true) || relation.show.is_some(),
                    "Navis: the table of `{}` sorts by `{}`, which shows a title; name the column of `{}` to sort by: `.show(..)`",
                    M::NAME,
                    column.name,
                    relation.related_name
                );
            }
            if let Some(many) = &column.many
                && column.sortable == Some(true)
            {
                let problem = match many.shows {
                    Many::Titles(_) => Some("which shows titles; sort by how many there are: `.count()`"),
                    Many::Of(..) if !many.owned => {
                        Some("a sum or another value of a many-to-many relation; sort it by `.count()`")
                    }
                    _ => None,
                };
                if let Some(problem) = problem {
                    panic!(
                        "Navis: the table of `{}` sorts by `{}`, {problem}",
                        M::NAME,
                        column.name
                    );
                }
            }
        }
        self.opened_by_row_order()
    }

    /// The to-many columns sorted by an aggregate of a column of the related records, which
    /// needs the related records' key column pointing back: the relations' names.
    pub(crate) fn sorted_aggregates(&self) -> Vec<&'static str> {
        self.named
            .iter()
            .filter(|column| column.sortable == Some(true))
            .filter_map(|column| column.many.as_ref())
            .filter(|many| matches!(many.shows, Many::Of(..)))
            .map(|many| many.relation)
            .collect()
    }

    #[track_caller]
    fn computed<V>(mut self, name: &'static str, value: impl Fn(&M) -> V + Send + Sync + 'static) -> Self
    where
        V: Into<Value<'static>>,
    {
        assert!(
            self.named.iter().all(|named| named.name != name)
                && self.generated.iter().all(|generated| generated.name != name),
            "Navis: the table of `{}` names the column `{name}` twice",
            M::NAME
        );
        let read: Arc<dyn Fn(&M) -> Value<'static> + Send + Sync> = Arc::new(move |model| value(model).into());
        self.named.push(ColumnSpec::new(name, Read::Computed(read)));
        self
    }
}

impl<M: TableOf, C> Table<M, C> {
    conditional!();

    /// Shows a column of the model, or the record a belongs-to leads to: its title, as its
    /// resource gives it, or the column [`show`](Self::show) names, linked to the record; or the
    /// records a has-many or many-to-many relation leads to: their titles, or
    /// [`count`](Self::count), [`sum`](Self::sum) and their kin. The methods that follow change
    /// this column.
    ///
    /// ```ignore
    /// table.column(Order::number).column(Order::customer)
    /// ```
    ///
    /// A morph-to shows what its record is and the record's title, "Post · Knots", each as that
    /// model's resource says: `.column(Comment::commentable)`.
    ///
    /// # Panics
    ///
    /// When the relation isn't one the resource lists, or isn't one a column shows. A column
    /// named twice stops the application at start.
    #[must_use]
    #[track_caller]
    pub fn column<X: ColumnOf<M::Row, K>, K>(self, column: X) -> Table<M, X::Cursor> {
        Table::at(self.spec.column(column))
    }
}

impl<M: Model, C> Table<M, C> {
    /// What a belongs-to's column shows of the related record: the related model's `column`
    /// instead of its title. Searching and sorting the column look at it. Its value shows as the
    /// options that follow say (money, a date, a badge), and else as the related resource's
    /// table shows that column: an enum in words with its icons and colours, a moment on the
    /// panel's clock.
    ///
    /// ```ignore
    /// table.column(Order::customer).show(Customer::email).searchable().sortable()
    /// table.column(Order::customer).show(Customer::balance_cents).money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// At start, after a has-many or a relation through others, which shows titles or an
    /// aggregate: its type doesn't tell it from a belongs-to's. After any other column, or with
    /// a column of another model, it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn show<N: Model, T>(self, column: Column<N, T>) -> Table<M, OnColumn<T>>
    where
        C: ShowsRecord<N>,
    {
        Table::at(self.spec.show(column))
    }

    /// How many related records a to-many column's row has, of those the user sees.
    ///
    /// ```ignore
    /// table.column(Customer::orders).count().sortable()
    /// ```
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn count(self) -> Table<M, OnAggregate<i64>>
    where
        C: RelationCursor,
    {
        Table::at(self.spec.count())
    }

    /// Whether a to-many column's row has any related record the user sees, as a boolean.
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn exists(self) -> Table<M, OnAggregate<bool>>
    where
        C: RelationCursor,
    {
        Table::at(self.spec.exists())
    }

    /// The total of the related records' `column` that the user sees: 0 without any.
    ///
    /// ```ignore
    /// table.column(Customer::orders).sum(Order::total_cents).money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's, or with a column of another model, it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn sum<N: Model, T: Numeric + 'static>(self, column: Column<N, T>) -> Table<M, OnAggregate<T::Sum>>
    where
        C: RelationTo<N>,
        T::Sum: Into<Value<'static>>,
    {
        Table::at(self.spec.sum(column))
    }

    /// The largest of the related records' `column` that the user sees: a number, text, a date
    /// or a moment; empty without any.
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's, or with a column of another model, it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn max<N: Model, T: Ordered + 'static>(self, column: Column<N, T>) -> Table<M, OnAggregate<Option<T::Value>>>
    where
        C: RelationTo<N>,
        T::Value: Into<Value<'static>>,
    {
        Table::at(self.spec.max(column))
    }

    /// The smallest of the related records' `column` that the user sees, as [`max`](Self::max)
    /// picks the largest.
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's, or with a column of another model, it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn min<N: Model, T: Ordered + 'static>(self, column: Column<N, T>) -> Table<M, OnAggregate<Option<T::Value>>>
    where
        C: RelationTo<N>,
        T::Value: Into<Value<'static>>,
    {
        Table::at(self.spec.min(column))
    }

    /// The average of the related records' `column` that the user sees; empty without any.
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's. After a
    /// column that isn't a relation's, or with a column of another model, it doesn't compile.
    #[must_use]
    #[track_caller]
    pub fn avg<N: Model, T: Numeric + 'static>(self, column: Column<N, T>) -> Table<M, OnAggregate<Option<f64>>>
    where
        C: RelationTo<N>,
    {
        Table::at(self.spec.avg(column))
    }

    /// How many of the related records' titles a to-many column shows before "+2": three by
    /// default. A click on "+2" shows the rest (see [`without_expanding`](Self::without_expanding)).
    ///
    /// ```ignore
    /// table.column(Post::tags).at_most(2)
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when `titles` is 0, or after a belongs-to.
    #[must_use]
    #[track_caller]
    pub fn at_most(self, titles: u8) -> Self
    where
        C: RelationCursor,
    {
        Table::at(self.spec.at_most(titles))
    }

    /// A to-many column's titles past the first few are named where the pointer rests, rather
    /// than shown in the cell by a click on "+2" (and hidden again by "Show less").
    ///
    /// ```ignore
    /// table.column(Post::tags).without_expanding()
    /// ```
    ///
    /// # Panics
    ///
    /// At start, after a belongs-to, whose type doesn't tell it from a has-many's.
    #[must_use]
    #[track_caller]
    pub fn without_expanding(self) -> Self
    where
        C: RelationCursor,
    {
        Table::at(self.spec.without_expanding())
    }
}

impl<M: TableOf, C> Table<M, C> {
    /// Shows a value worked out from the row rather than read from a column, such as a total
    /// or a name put together; text, a number, a flag, a date or an `Option` of one. The
    /// options that show values apply to it as to any column, but it can't be searched or
    /// sorted by: the database doesn't hold it.
    ///
    /// ```ignore
    /// table.computed("value", |product: &Product| product.price_cents * i64::from(product.stock))
    ///     .label("Stock value")
    ///     .money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// When the name is taken by another column of the table.
    #[must_use]
    #[track_caller]
    pub fn computed<V>(
        self,
        name: &'static str,
        value: impl Fn(&M::Row) -> V + Send + Sync + 'static,
    ) -> Table<M, OnComputed<V>>
    where
        V: Into<Value<'static>>,
    {
        Table::at(self.spec.computed(name, value))
    }
}
