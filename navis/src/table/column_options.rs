//! What a column shows and how: its heading, search and sort, kind of value, width, links, icons
//! and groups.

use super::*;
use crate::block::CodeLanguage;
use crate::cursor::TakesAllowed;
use crate::form::probe::ValueShape;
use crate::kind::{
    BadgeKind, CodeKind, DateKind, DateTimeKind, KeptKind, KindOf, NumberKind, SinceKind, SwatchKind, TimeKind,
};
use crate::page::PageContext;
use crate::user::PanelUser;
use crate::value::{Dated, FilePath, Holds, Numerical, Textual, Timed, WholeNumber};

impl<M: TableRow> TableSpec<M> {
    /// The badge's colour for the value written as `value`.
    fn colored(&mut self, value: String, color: Color) {
        self.last().colors.push((value, color));
    }

    /// The icon before the value written as `value`.
    fn icon_for(&mut self, value: String, icon: Icon) {
        self.last().icons.push((value, icon));
    }

    /// Stops at start when the column's values, of `kind`, are of a kind the search can't look
    /// in.
    #[track_caller]
    fn searchable(&mut self, kind: Option<ValueShape>) {
        let model = M::NAME;
        let column = self.last();
        if let Some(kind) = kind
            && kind.search().is_none()
        {
            let what = match kind {
                ValueShape::Number => "a number with a fraction",
                ValueShape::Boolean => "a yes or no",
                ValueShape::Date | ValueShape::DateTime | ValueShape::Moment => "a date",
                ValueShape::Time => "a time of day",
                _ => "a kind of value the search can't look in",
            };
            panic!(
                "Navis: the table of `{model}` searches `{}`, {what}; search text, whole numbers or an enum's values, and filter by the others: `.filter(..)`",
                column.name
            );
        }
        column.searchable = Some(true);
    }

    /// Stops at start when `width` isn't one a column can take.
    #[track_caller]
    fn width(&mut self, width: Width) {
        let model = M::NAME;
        let column = self.last();
        let fits = match width {
            Width::Fr(share) => share > 0,
            Width::Full => false,
            Width::Auto | Width::Narrow | Width::Medium | Width::Wide => true,
            _ => width.length().is_some(),
        };
        assert!(
            fits,
            "Navis: the table of `{model}` gives `{}` the width {width:?}; use a share of 1 or more, a named width, or a length",
            column.name
        );
        column.width = Some(width);
    }

    #[track_caller]
    fn min_width(&mut self, width: Width) {
        let model = M::NAME;
        let column = self.last();
        assert!(
            fixed(width),
            "Navis: the table of `{model}` gives `{}` the least width {width:?}; use a named width or a length in px or rem",
            column.name
        );
        column.min_width = Some(width);
    }

    #[track_caller]
    fn max_width(&mut self, width: Width) {
        let model = M::NAME;
        let column = self.last();
        assert!(
            fixed(width),
            "Navis: the table of `{model}` gives `{}` the most width {width:?}; use a named width or a length in px or rem",
            column.name
        );
        column.max_width = Some(width);
    }

    fn group(mut self, heading: String, columns: impl FnOnce(Self) -> Self) -> Self {
        let model = M::NAME;
        let from = self.named.len();
        let group = self.groups.len();
        self.groups.push(heading.clone());
        let mut table = columns(self);
        assert!(
            table.named.len() > from,
            "Navis: the group `{heading}` of the table of `{model}` names no column"
        );
        for column in &mut table.named[from..] {
            assert!(
                column.group.is_none(),
                "Navis: the table of `{model}` puts a group inside the group `{heading}`"
            );
            column.group = Some(group);
        }
        table
    }
}

impl<M: TableOf, C> Table<M, C> {
    /// Shows the column's values as `kind` says, or filters the list as it says after a filter:
    /// one of [`navis::kind`](crate::kind)'s, or a plugin's. A kind names the types it shows or
    /// filters, so on a column of another type it doesn't compile:
    /// `.column(Product::margin).kind(Percent)`, `.filter(Product::stock).kind(LowStock { few: 5 })`.
    /// The column options below, such as [`money`](Self::money), are short for a built-in kind.
    #[must_use]
    pub fn kind<K>(self, kind: K) -> Self
    where
        C: ValueCursor,
        K: KindOf<C::Value, C::Item> + KindFor<M::Filters, C::Item, C::Value>,
    {
        let value = <K as KindFor<M::Filters, C::Item, C::Value>>::value();
        self.kept(kind, value)
    }

    /// The column or the filter just named, of the kind `kind`, which keeps as values what `value`
    /// says.
    fn kept<K>(mut self, kind: K, value: Option<crate::kind::ValueOf>) -> Self
    where
        C: ValueCursor,
        K: KindOf<C::Value, C::Item>,
    {
        match kind.kept().0 {
            KeptKind::Column(shows) => self.spec.last().kind = Some(shows),
            KeptKind::Filter(filters) => self.spec.filter_kind(filters.valued(value)),
        }
        self
    }

    /// Who gets the column or the filter just named, from the page's context, as everywhere in the
    /// panel. For anyone else the table doesn't have it: no cell, no entry in the column manager, no
    /// search in it, no sorting by it, not in the CSV nor on a record's page. A column's rule holds
    /// for a filter by the same column too, and for another resource's column that
    /// [shows](Self::show) this one or [adds it up](Self::sum). It is asked once a request; given
    /// again, both must agree.
    ///
    /// ```ignore
    /// table.column(Order::margin_cents).money_minor(Currency::USD)
    ///     .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    /// ```
    ///
    /// What the application works out itself (a title, a tooltip, a description, a computed column)
    /// shows what its closure says: name such a value there only with a rule of its own.
    ///
    /// # Panics
    ///
    /// At start, when `U` isn't the panel's type of user.
    #[must_use]
    pub fn allowed<U: PanelUser>(mut self, allowed: impl Fn(&PageContext<U>) -> bool + Send + Sync + 'static) -> Self
    where
        C: TakesAllowed,
    {
        let rules = if C::FILTER {
            &mut self.spec.last_filter().rules
        } else {
            &mut self.spec.last().rules
        };
        rules.add(allowed);
        self
    }

    /// The column's heading. Without it the heading is the column's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().label = Some(label.into());
        self
    }

    /// Lets the table's search look in this column: text, a whole number such as an id, an
    /// enum's values by the words they show in, or a relation's records. A computed column, a
    /// count or a sum isn't held where the search looks, so it takes no `searchable()`.
    ///
    /// # Panics
    ///
    /// At start, on a column of another kind of value, such as a date or a yes or no: filter by
    /// it instead. An enum carries no mark of its own in its type, so this is checked when the
    /// table is built.
    #[must_use]
    #[track_caller]
    pub fn searchable(mut self) -> Self
    where
        C: SearchableCursor,
        M: CanSearch,
    {
        self.spec.searchable(C::kind());
        self
    }

    /// Lets the table be sorted by this column. A computed column isn't held by the database, so
    /// it takes no `sortable()`.
    ///
    /// # Panics
    ///
    /// At start, on a relation's column that shows titles: name the related column to sort by
    /// with [`show`](Self::show), or sort a to-many relation by its [`count`](Self::count).
    #[must_use]
    pub fn sortable(mut self) -> Self
    where
        C: SortableCursor,
        M: CanSort,
    {
        self.spec.last().sortable = Some(true);
        self
    }

    /// Adds a button that copies the cell's value.
    #[must_use]
    pub fn copyable(mut self) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().copyable = true;
        self
    }

    /// Lets users change the value in the table, without opening the record's form: a yes or no
    /// with a switch, an enum's value in a select, text, a number and an amount of money in a box
    /// that opens on a click or Enter, is saved by Enter or by leaving it, and is put back by
    /// Escape.
    ///
    /// ```ignore
    /// .column(Product::is_featured).editable()
    /// .column(Product::status).badge().editable()
    /// .column(Product::price_cents).money_minor(Currency::USD).editable()
    /// ```
    ///
    /// A cell is saved as the record's form would be with that one change: for whoever may update
    /// the record, through the same input struct with all its rules and the resource's own
    /// `update`. Only that column is written, so someone else's change to another stays. When a rule
    /// of another field is broken, nothing is saved and the cell says which. Where the form doesn't
    /// send the field, as one that is disabled or not the user's, the cell is plain text.
    ///
    /// # Panics
    ///
    /// At start, when the resource has no form for a record, the form doesn't send the field, a
    /// cell has no control for it (dates, pickers, lists, long text and files stay in the form), or
    /// the form asks for something no record gives.
    #[must_use]
    pub fn editable(mut self) -> Self
    where
        C: OwnColumnCursor,
        M: Model,
    {
        self.spec.last().editable = true;
        self
    }

    /// Shows the value as a badge: an enum's in words, text and numbers as they are. Give its
    /// colours with [`color_for`](Self::color_for), or with [`color_by`](Self::color_by) from the
    /// row.
    #[must_use]
    pub fn badge(self) -> Self
    where
        C: ColumnCursor,
    {
        self.kept(BadgeKind, None)
    }

    /// The badge's colour for one value of the column's own type:
    /// `.color_for(Status::Active, Color::Success)`. A nullable column takes the value inside its
    /// `Option`. In an enum's column without a badge it colours the value's icon.
    ///
    /// # Panics
    ///
    /// When the value doesn't serialize to text or a number.
    #[must_use]
    pub fn color_for<V>(mut self, value: V, color: Color) -> Self
    where
        C: ColumnCursor,
        C::Value: Holds<V>,
        V: serde::Serialize,
    {
        self.spec.colored(value_text(value), color);
        self
    }

    /// The badge's colour worked out from the row, where the value alone or a list of its values
    /// doesn't say it, such as an HTTP status:
    ///
    /// ```ignore
    /// .column(Visit::status)
    /// .badge()
    /// .color_by(|visit: &Visit| if visit.status < 400 { Color::Success } else { Color::Danger })
    /// ```
    ///
    /// Where the row gives a colour, it wins over [`color_for`](Self::color_for)'s; `None` leaves
    /// that one, or grey. In an enum's column without a badge it colours the value's icon.
    #[must_use]
    pub fn color_by<R: Into<Option<Color>>>(mut self, color: impl Fn(&M::Row) -> R + Send + Sync + 'static) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().color_by = Some(Arc::new(move |row| color(row).into()));
        self
    }

    /// Shows the value as money in `currency`, such as [`Currency::USD`].
    #[must_use]
    pub fn money(self, currency: Currency) -> Self
    where
        C: ColumnCursor,
        C::Value: Numerical,
    {
        self.kept(MoneyKind::new(currency), None)
    }

    /// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
    #[must_use]
    pub fn money_minor(self, currency: Currency) -> Self
    where
        C: ColumnCursor,
        C::Value: WholeNumber,
    {
        self.kept(MinorMoneyKind::new(currency), None)
    }

    /// Shows a number with thousands separators and `decimals` digits after the decimal point.
    #[must_use]
    pub fn numeric(self, decimals: u8) -> Self
    where
        C: ColumnCursor,
        C::Value: Numerical,
    {
        self.kept(NumberKind::new(decimals), None)
    }

    /// Shows only the date of a date or a moment.
    #[must_use]
    pub fn date(self) -> Self
    where
        C: ColumnCursor,
        C::Value: Dated,
    {
        self.kept(DateKind, None)
    }

    /// Shows the date and the time.
    #[must_use]
    pub fn date_time(self) -> Self
    where
        C: ColumnCursor,
        C::Value: Dated + Timed,
    {
        self.kept(DateTimeKind, None)
    }

    /// Shows only the time of day.
    #[must_use]
    pub fn time(self) -> Self
    where
        C: ColumnCursor,
        C::Value: Timed,
    {
        self.kept(TimeKind, None)
    }

    /// Shows a time, or a date and time, to the second; to the minute by default.
    #[must_use]
    pub fn with_seconds(mut self) -> Self
    where
        C: ColumnCursor,
        C::Value: Timed,
    {
        self.spec.last().seconds = true;
        self
    }

    /// Shows how long ago the moment was: "3 hours ago".
    #[must_use]
    pub fn since(self) -> Self
    where
        C: ColumnCursor,
        C::Value: Dated,
    {
        self.kept(SinceKind, None)
    }

    /// Shows the stored picture the value names, small and of one size, the record's title as its
    /// text for a screen reader. A column of several shows the first and "+N". Its file is on the
    /// disk the form's file field of that name keeps files on, else on `public`, unless
    /// [`disk`](Self::disk) says; an `http` or `https` address shows as it is. An empty value, or
    /// a file that is gone, shows a quiet tile in its place.
    ///
    /// ```ignore
    /// table.column(Product::photo).image().round()
    /// ```
    #[must_use]
    pub fn image(self) -> Table<M, OnImage<C>>
    where
        C: ColumnCursor,
        C::Value: FilePath,
    {
        Table::at(self.kept(ImageKind::new(), None).spec)
    }

    /// Shows the [picture](Self::image) in a circle, such as a person's.
    #[must_use]
    pub fn round(mut self) -> Self
    where
        C: ImageCursor,
    {
        self.spec.last().change_image(ImageKind::round);
        self
    }

    /// The disk the [picture](Self::image)'s file is on, as the application's `filesystems`
    /// names it.
    #[must_use]
    pub fn disk(mut self, name: impl Into<String>) -> Self
    where
        C: ImageCursor,
    {
        self.spec.last().change_image(|image| image.disk(name));
        self
    }

    /// Shows a colour written as `#rgb` or `#rrggbb` as a dot of it, with the value where the
    /// pointer rests and for a screen reader. Any other text shows as it is.
    #[must_use]
    pub fn swatch(self) -> Self
    where
        C: ColumnCursor,
        C::Value: Textual,
    {
        self.kept(SwatchKind, None)
    }

    /// Shows text in a fixed-width font, in the colours of its language as the block
    /// [`Code`](crate::block::Code) has them: `.code(CodeLanguage::Sql)`.
    /// `CodeLanguage::Text` is the font alone, for a path or a class name.
    /// [`wrap`](Self::wrap) and [`limit`](Self::limit) hold as for other text.
    #[must_use]
    pub fn code(self, language: CodeLanguage) -> Self
    where
        C: ColumnCursor,
        C::Value: Textual,
    {
        self.kept(CodeKind::new(language), None)
    }

    /// Where the text sits in the cell.
    #[must_use]
    pub fn align(mut self, align: Align) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().align = Some(align);
        self
    }

    /// Shows the column only in a window at least as wide as `screen`, leaving room for the
    /// others on a narrower one: `.visible_from(Screen::Laptop)`.
    #[must_use]
    pub fn visible_from(mut self, screen: Screen) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().visible_from = Some(screen);
        self
    }

    /// How wide the column is: `.width(Width::Fr(2))`, `.width(Width::Medium)` (`Narrow` is
    /// 6 rem, `Medium` 12, `Wide` 20) or `.width(Width::exact(Length::px(160)))`. Without it a
    /// column of text shares the room to spare and the others keep to their values' width.
    ///
    /// # Panics
    ///
    /// At start, for `Width::Fr(0)`, `Width::Full`, or a length of nothing or past 100 percent.
    #[must_use]
    #[track_caller]
    pub fn width(mut self, width: impl Into<Width>) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.width(width.into());
        self
    }

    /// The narrowest the column gets: `.min_width(Width::Narrow)` or
    /// `.min_width(Length::rem(8.0))`.
    ///
    /// # Panics
    ///
    /// At start, for a share, `Auto`, `Full`, a percent, or a length of nothing.
    #[must_use]
    #[track_caller]
    pub fn min_width(mut self, width: impl Into<Width>) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.min_width(width.into());
        self
    }

    /// The widest the column gets: a longer value ends in an ellipsis, its whole text where the
    /// pointer rests. `.max_width(Width::Wide)` or `.max_width(Length::rem(20.0))`.
    ///
    /// # Panics
    ///
    /// At start, for a share, `Auto`, `Full`, a percent, or a length of nothing.
    #[must_use]
    #[track_caller]
    pub fn max_width(mut self, width: impl Into<Width>) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.max_width(width.into());
        self
    }

    /// A long value goes on over more lines rather than ending in an ellipsis.
    #[must_use]
    pub fn wrap(mut self) -> Self
    where
        C: ColumnCursor,
        C::Value: Textual,
    {
        self.spec.last().wrap = true;
        self
    }

    /// Shows at most `characters` characters of a long text.
    #[must_use]
    pub fn limit(mut self, characters: usize) -> Self
    where
        C: ColumnCursor,
        C::Value: Textual,
    {
        self.spec.last().limit = Some(characters);
        self
    }

    /// What an empty value shows as, translated as the panel's other texts are. A dash by
    /// default.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().placeholder = Some(text.into());
        self
    }

    /// A second, quieter line under the value, worked out from the row; `None`, or an empty
    /// text, shows none for that row: `.helper(|product: &Product| product.sku.clone())`.
    #[must_use]
    pub fn helper<R: Into<Option<String>>>(mut self, text: impl Fn(&M::Row) -> R + Send + Sync + 'static) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().description = Some(row_text(text));
        self
    }

    /// Makes the value a link to the address worked out from the row; `None`, or an empty
    /// text, leaves that row's value without one.
    #[must_use]
    pub fn link<R: Into<Option<String>>>(mut self, address: impl Fn(&M::Row) -> R + Send + Sync + 'static) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().url = Some(row_text(address));
        self
    }

    /// Opens the column's [link](Self::link) in a new tab.
    #[must_use]
    pub fn new_tab(mut self) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().new_tab = true;
        self
    }

    /// Text shown when the pointer rests on the value, worked out from the row; `None`, or an
    /// empty text, shows none for that row.
    #[must_use]
    pub fn tooltip<R: Into<Option<String>>>(mut self, text: impl Fn(&M::Row) -> R + Send + Sync + 'static) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().tooltip = Some(row_text(text));
        self
    }

    /// An icon before every value of the column.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().icon = Some(icon);
        self
    }

    /// The icon before one value of the column's own type, given as for
    /// [`color_for`](Self::color_for): `.icon_for(Status::Draft, Icon::Pencil)`. Other values
    /// show [`icon`](Self::icon), if any.
    ///
    /// # Panics
    ///
    /// When the value doesn't serialize to text or a number.
    #[must_use]
    pub fn icon_for<V>(mut self, value: V, icon: Icon) -> Self
    where
        C: ColumnCursor,
        C::Value: Holds<V>,
        V: serde::Serialize,
    {
        self.spec.icon_for(value_text(value), icon);
        self
    }

    /// Lets users hide the column in the column manager.
    #[must_use]
    pub fn toggleable(mut self) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().toggle = Toggle::Shown;
        self
    }

    /// Hides the column until a user shows it in the column manager: for details that only some
    /// people need.
    #[must_use]
    pub fn hidden_by_default(mut self) -> Self
    where
        C: ColumnCursor,
    {
        self.spec.last().toggle = Toggle::Hidden;
        self
    }

    /// Puts the columns `columns` names under one heading, which users may also hide and move
    /// as one in the column manager:
    ///
    /// ```ignore
    /// table
    ///     .column(Product::name)
    ///     .group("Stock", |group| group.column(Product::stock).column(Product::reserved))
    /// ```
    ///
    /// # Panics
    ///
    /// When a group is put inside another, or names no column.
    #[must_use]
    pub fn group<D: Complete>(
        self,
        heading: impl Into<String>,
        columns: impl FnOnce(Table<M>) -> Table<M, D>,
    ) -> Table<M, AfterSetting> {
        Table::at(self.spec.group(heading.into(), |spec| columns(Table::at(spec)).spec))
    }
}
