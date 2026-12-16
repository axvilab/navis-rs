//! The rows of a has-many its parent's form writes, `rows(lines)` in the attribute: what a row
//! shows, and how a record stands in its boxes.

use std::fmt::Debug;

use laravel::model::Fill;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::*;
use crate::encrypted;
use crate::kind::Reading;
use crate::relation::{Rows, RowsParent};
use crate::table::list::is_secret;

/// A row's form: of the related model `N`, saved through the input struct `L` of one row.
///
/// ```ignore
/// form.field(Order::lines)
///     .row(|line: RowForm<OrderLine, StoreLine>| line.field(OrderLine::product).field(OrderLine::quantity))
/// ```
pub type RowForm<N, L> = Form<N, NoItem, Row<L>>;

/// What a row's form saves through: the input struct `L` of one row. Its fields are named by the
/// related model's columns, the belongs-tos its own resource lists, or the struct's fields.
pub struct Row<L>(PhantomData<fn() -> L>);

#[diagnostic::do_not_recommend]
impl<M: Model, L, T> FieldOf<M, Row<L>, ByColumn<T>> for Column<M, T> {
    type Cursor = OnField<T>;

    fn field(
        self,
        _relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, L, V> FieldOf<M, Row<L>, ByInputField<V>> for InputField<L, V> {
    type Cursor = OnField<V>;

    fn field(
        self,
        _relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, L, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> FieldOf<M, Row<L>, ByQuery<N>>
    for F
{
    type Cursor = OnBelongsToField<N>;

    fn field(
        self,
        relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::BelongsTo { foreign_key, .. } => Ok((foreign_key, Some(words(relation.name)))),
            _ => Err(format!(
                "names `{}` in a row, which isn't a belongs-to: rows don't hold rows",
                relation.name
            )),
        }
    }
}

impl<M: Model, C, I> Form<M, C, I> {
    /// What each row of the has-many named before it shows, one the resource names in `rows(..)`:
    ///
    /// ```ignore
    /// form.field(Order::lines)
    ///     .row(|line: RowForm<OrderLine, StoreLine>| line.field(OrderLine::product).field(OrderLine::quantity))
    /// ```
    ///
    /// A row shows the fields it names, in that order; without it, every field of its struct but
    /// the key. A field takes its `.label(..)` and `.placeholder(..)`, an amount its `.money(..)` or
    /// `.money_minor(..)`; a belongs-to the related model's resource lists is picked as in the form,
    /// and takes `.options(..)` and `.record_title(..)` too.
    ///
    /// # Panics
    ///
    /// At start, when the relation isn't in `rows(..)`, when the rows are read as another struct,
    /// when a field is of a kind or has an option that a row doesn't draw, and when the struct
    /// can't do without a field the row doesn't show.
    #[must_use]
    #[track_caller]
    pub fn row<L, E>(mut self, row: impl FnOnce(RowForm<C::Related, L>) -> Form<C::Related, E, Row<L>>) -> Self
    where
        I: ResourceForm,
        C: BelongsToCursor,
        C::Related: Model + Debug,
        L: Fill<C::Related> + DeserializeOwned + 'static,
        E: Complete,
    {
        let model = M::META.name;
        let name = self.spec.last().field.name;
        let Some(rows) = self.spec.rows(name) else {
            panic!("Navis: the form of `{model}` says what a row of `{name}` shows, but `{name}` isn't in `rows(..)`");
        };
        let input = std::any::type_name::<L>();
        assert!(
            input == rows.input,
            "Navis: the form of `{model}` reads a row of `{name}` as `{}`, but its input struct holds `{}`",
            short_name(input),
            short_name(rows.input)
        );
        let form = row(Form::at(generated_row::<C::Related>(&rows))).finished();
        let row = RowSpec::checked(form, name, &rows, &self.spec.rows_parent(name));
        self.spec.last().row = Some(Arc::new(row));
        self
    }
}

impl<M: Model> FormSpec<M> {
    /// The has-many `name` whose rows the form writes.
    fn rows(&self, name: &str) -> Option<Arc<Rows>> {
        let relations = self.relations.iter().flatten();
        relations
            .filter(|relation| relation.name == name)
            .find_map(|relation| relation.rows.clone())
    }

    /// The model as the records of its has-many `name` know it.
    fn rows_parent(&self, name: &str) -> RowsParent {
        let mut relations = self.relations.iter().flatten();
        RowsParent {
            name: M::META.name,
            model: TypeId::of::<M>(),
            by: relations.find_map(|relation| match relation.kind {
                RelationKind::Owned { by, .. } if relation.name == name => by,
                _ => None,
            }),
        }
    }

    /// Gives each has-many in `rows(..)` the form its rows have unless the resource's form says.
    ///
    /// # Panics
    ///
    /// When the input struct has no rows the panel can draw.
    pub(crate) fn with_rows(mut self) -> Self {
        for at in 0..self.fields.len() {
            let name = self.fields[at].field.name;
            if let Some(rows) = self.rows(name) {
                self.fields[at].row = Some((rows.form)(name, &rows, &self.rows_parent(name)));
            }
        }
        self
    }

    /// The has-manys whose rows the form writes, each with what a row shows.
    pub(crate) fn row_fields(&self) -> impl Iterator<Item = (&'static str, &Arc<dyn RowFields>)> {
        self.fields
            .iter()
            .filter_map(|spec| Some((spec.field.name, spec.row.as_ref()?)))
    }

    /// Stops at start when a field of rows has an option only a field of one value has.
    pub(super) fn check_rows(&self) {
        for spec in self.fields.iter().filter(|spec| spec.row.is_some()) {
            let option = spec.options.is_some() || spec.record_title.is_some();
            let button = spec.creatable.is_some() || spec.editable.is_some();
            assert!(
                !option && !button && spec.depends.is_none(),
                "Navis: the form of `{}` gives `{}` an option of a field that picks a record, but it holds rows; give it to a field of `.row(..)`",
                M::META.name,
                spec.field.name
            );
        }
    }
}

/// The form of a row of `N` with every field of its struct.
fn generated_row<N: Model>(rows: &Rows) -> FormSpec<N> {
    let relations = crate::resource::declared_by(TypeId::of::<N>());
    FormSpec::generated(rows.fields.clone(), Some(relations), vec![rows.input])
}

/// What a row of `list` shows when the resource's form doesn't say.
pub(crate) fn own_row<N: Model + Debug>(list: &'static str, rows: &Rows, parent: &RowsParent) -> Arc<dyn RowFields> {
    Arc::new(RowSpec::checked(generated_row::<N>(rows), list, rows, parent))
}

/// What a row shows, the types of its model and its struct forgotten: a `line` is a record of the
/// related model.
pub(crate) trait RowFields: Send + Sync {
    /// The row's field of its record's key.
    fn key(&self) -> &'static str;
    /// The fields a row shows, in its order.
    fn names(&self) -> &[&'static str];
    /// The fields a row shows as a box to tick.
    fn flags(&self) -> Vec<&'static str>;
    /// The columns of the rows, as the template draws them.
    fn columns(&self, names: &Names<'_>, zone: &TimeZone) -> Vec<ColumnView>;
    /// How the field `name`, the key of a belongs-to, picks its record.
    fn picker(&self, name: &str) -> Option<Picker>;
    /// What each box of the row holds for `line`, as the form sends it unchanged; `hide` stands
    /// for an encrypted value.
    fn boxes(
        &self,
        line: &(dyn Any + Send + Sync),
        hide: Option<&str>,
        names: &Names<'_>,
        zone: &TimeZone,
    ) -> Map<String, Value>;
    /// What each box of a new row holds at first, for the values `row` the resource's `create` gave.
    fn start(&self, row: &Map<String, Value>, names: &Names<'_>, zone: &TimeZone) -> Map<String, Value>;
    /// What was sent in the box of the field `name`, as the row's struct reads it.
    fn read(&self, name: &'static str, sent: &str, names: &Names<'_>, zone: &TimeZone) -> Reading;
    /// What the row's struct gets of `line` itself, without losses, whatever the row shows.
    fn own(&self, line: &(dyn Any + Send + Sync)) -> Map<String, Value>;
    /// What the struct of a new row gets for the lists it can't do without and the row doesn't show.
    fn empty(&self) -> Map<String, Value>;
    /// The fields of the row the session never keeps: those `line` holds encrypted, and those
    /// whose name says they hold a secret.
    fn secrets(&self, line: Option<&(dyn Any + Send + Sync)>) -> Vec<&'static str>;
}

/// A row's form, with what it shows.
struct RowSpec<N: Model> {
    form: FormSpec<N>,
    shown: Vec<&'static str>,
    key: &'static str,
}

impl<N: Model + Debug> RowSpec<N> {
    /// The row's `form`, for the rows of `list` of the model of `parent`.
    ///
    /// # Panics
    ///
    /// As [`Form::row`] says.
    #[track_caller]
    fn checked(form: FormSpec<N>, list: &str, rows: &Rows, parent: &RowsParent) -> Self {
        let what = format!("Navis: a row of `{list}` in the form of `{}`", parent.name);
        let input = short_name(rows.input);
        let parents: Vec<&str> = form
            .relations
            .iter()
            .flatten()
            .filter_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, .. }, Related::Model { model, .. })
                    if model == parent.model && parent.by.is_none_or(|by| relation.method == by) =>
                {
                    Some(*foreign_key)
                }
                _ => None,
            })
            .collect();
        let named: Vec<&FieldSpec> = in_named_order(&form.fields)
            .into_iter()
            .filter(|spec| spec.named.is_some())
            .collect();
        let kept = |name: &str| name == rows.key || rows.position == Some(name) || parents.contains(&name);
        for spec in &named {
            let name = spec.field.name;
            assert!(
                !kept(name),
                "{what} shows `{name}`, which the panel writes itself: the record's key, the place of the row or the record it belongs to"
            );
            assert!(
                drawable(spec),
                "{what} shows `{name}`, which has no control in a row: it edits a line of text, numbers, money, dates, times, a yes or no, an enum's value and a belongs-to"
            );
            if let Some(option) = not_in_a_row(spec) {
                panic!("{what} gives `{name}` {option}, which a row doesn't draw");
            }
        }
        assert!(
            form.blocks.is_empty() && form.sections.columns.is_none(),
            "{what} has blocks or columns of its own, which a row doesn't draw"
        );
        let shown: Vec<&'static str> = if named.is_empty() {
            let fields = form.fields.iter().filter(|spec| !kept(spec.field.name));
            fields
                .filter(|spec| drawable(spec))
                .map(|spec| spec.field.name)
                .collect()
        } else {
            named.iter().map(|spec| spec.field.name).collect()
        };
        assert!(!shown.is_empty(), "{what} shows nothing; name a field in `.row(..)`");
        for spec in &form.fields {
            let field = &spec.field;
            let alone = field.may_be_left_out() || empty_list(field).is_some();
            assert!(
                alone || shown.contains(&field.name),
                "{what} doesn't show `{}`, so a new row couldn't be saved: show it, or make `{input}::{}` an `Option`/`Sometimes`",
                field.name,
                field.name
            );
        }
        Self {
            shown,
            key: rows.key,
            form,
        }
    }

    fn fields(&self) -> impl Iterator<Item = &FieldSpec> {
        self.shown
            .iter()
            .filter_map(|name| self.form.fields.iter().find(|spec| spec.field.name == *name))
    }
}

/// The controls a row has room for, as the form's template names them.
const IN_A_ROW: [&str; 10] = [
    "checkbox",
    "select",
    "text",
    "number",
    "date",
    "time",
    "datetime-local",
    "email",
    "url",
    "tel",
];

/// Whether a row has a control for the field.
fn drawable(spec: &FieldSpec) -> bool {
    let of_morph = spec.kind_field.is_some() || spec.drawn_by.is_some();
    !of_morph && spec.fills().is_some_and(|kind| IN_A_ROW.contains(&kind.name()))
}

/// What a field's kind is told as it draws, fills or reads the field `name`.
pub(super) fn context<'a>(
    name: &'a str,
    names: &Names<'a>,
    formats: &'a Formats,
    zone: &'a TimeZone,
) -> FieldContext<'a> {
    FieldContext {
        name,
        lang: names.lang,
        i18n: names.i18n,
        formats,
        zone,
        now: laravel::time::Timestamp::now(),
    }
}

/// The option of the field a row doesn't draw, as the application wrote it.
fn not_in_a_row(spec: &FieldSpec) -> Option<&'static str> {
    let asked = [
        (spec.helper.is_some(), "`.helper(..)`"),
        (spec.when.is_some(), "`.visible_when(..)`"),
        (spec.depends.is_some(), "options that depend on another field"),
        (spec.creatable.is_some(), "`.creatable(..)`"),
        (spec.editable.is_some(), "`.editable(..)`"),
        (spec.layout.is_some(), "its choices laid out"),
        (!spec.suggestions.is_empty(), "`.suggestions(..)`"),
        (spec.autofocus, "`.autofocus()`"),
        (spec.wide || spec.span.is_some(), "a width"),
        (spec.section.is_some() || spec.parts.any(), "a section"),
        (!spec.blocks.is_empty(), "a block"),
    ];
    asked.into_iter().find_map(|(asked, option)| asked.then_some(option))
}

impl<N: Model + Debug> RowFields for RowSpec<N> {
    fn key(&self) -> &'static str {
        self.key
    }

    fn names(&self) -> &[&'static str] {
        &self.shown
    }

    fn flags(&self) -> Vec<&'static str> {
        self.fields()
            .filter(|spec| spec.fills().is_some_and(|kind| kind.name() == "checkbox"))
            .map(|spec| spec.field.name)
            .collect()
    }

    fn columns(&self, names: &Names<'_>, zone: &TimeZone) -> Vec<ColumnView> {
        let views = self.fields().map(|spec| field_view(spec, None, names, zone));
        views.map(ColumnView::of).collect()
    }

    fn picker(&self, name: &str) -> Option<Picker> {
        self.form.picker(name, PickerDefaults::default(), None)
    }

    fn boxes(
        &self,
        line: &(dyn Any + Send + Sync),
        hide: Option<&str>,
        names: &Names<'_>,
        zone: &TimeZone,
    ) -> Map<String, Value> {
        let Some(line) = line.downcast_ref::<N>() else {
            return Map::new();
        };
        let hidden = hide.map(|hide| encrypted::each(line, &hide.into())).unwrap_or_default();
        let formats = Formats::new(names.lang);
        let cx = context("", names, &formats, zone);
        self.shown
            .iter()
            .map(|name| {
                let shown = hidden.get(*name).cloned();
                let shown = shown.unwrap_or_else(|| self.form.cell_value(line, name, &cx).into());
                ((*name).to_owned(), shown)
            })
            .collect()
    }

    fn start(&self, row: &Map<String, Value>, names: &Names<'_>, zone: &TimeZone) -> Map<String, Value> {
        let formats = Formats::new(names.lang);
        let filled = |spec: &FieldSpec| {
            let name = spec.field.name;
            let value = start_scalar(row.get(name)?, &spec.field.kind)?;
            let shown = spec.fills()?.fill(&value, &context(name, names, &formats, zone));
            Some((name.to_owned(), shown.into()))
        };
        self.fields().filter_map(filled).collect()
    }

    fn read(&self, name: &'static str, sent: &str, names: &Names<'_>, zone: &TimeZone) -> Reading {
        let kind = self
            .fields()
            .find(|spec| spec.field.name == name)
            .and_then(FieldSpec::fills);
        let formats = Formats::new(names.lang);
        match kind {
            Some(kind) => kind.read(sent, &context(name, names, &formats, zone)).0,
            None => Reading::Value(sent.to_owned()),
        }
    }

    fn own(&self, line: &(dyn Any + Send + Sync)) -> Map<String, Value> {
        line.downcast_ref::<N>()
            .map(|line| self.form.carried(line, |_| true).0)
            .unwrap_or_default()
    }

    fn empty(&self) -> Map<String, Value> {
        self.form
            .fields
            .iter()
            .filter_map(|spec| Some((spec.field.name.to_owned(), empty_list(&spec.field)?)))
            .collect()
    }

    fn secrets(&self, line: Option<&(dyn Any + Send + Sync)>) -> Vec<&'static str> {
        let held = line.and_then(|line| line.downcast_ref::<N>());
        let held = held.map(|line| encrypted::each(line, &Value::Null)).unwrap_or_default();
        let secret = |name: &&'static str| is_secret(name) || held.contains_key(*name);
        self.shown.iter().copied().filter(secret).collect()
    }
}

/// A field of a has-many's rows as an address names it: `lines.product_id`, or
/// `lines.2.product_id` in the third row of the form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowField<'a> {
    pub list: &'a str,
    pub at: Option<usize>,
    pub name: &'a str,
}

impl<'a> RowField<'a> {
    /// The field `address` names; none for a field of the form itself.
    pub(crate) fn of(address: &'a str) -> Option<Self> {
        let (list, rest) = address.split_once('.')?;
        let (at, name) = match rest.split_once('.') {
            Some((at, name)) => (Some(at.parse().ok()?), name),
            None => (None, rest),
        };
        Some(Self { list, at, name })
    }
}

/// The rows of each has-many a form writes, by its field; `None` for one to leave out.
pub(crate) type FormRows = Vec<(&'static str, Option<Value>)>;

/// What the template draws of the rows of a has-many, besides their values.
#[derive(Debug, Default, Serialize)]
pub(crate) struct RowsView {
    /// The row's field of its record's key.
    pub key: &'static str,
    /// The keys of the records the form shows: one that doesn't come back is deleted.
    pub shown: Vec<String>,
    /// What each row is, in their order.
    pub rows: Vec<RowView>,
    /// A column keeps the order of the rows, so they move.
    pub ordered: bool,
    /// Whether the user may add a row.
    pub adds: bool,
    /// The most rows the form takes.
    pub most: Option<usize>,
    /// How many empty rows the form shows without the script.
    pub spare: usize,
}

/// One row of a has-many, as the template draws it.
#[derive(Debug, Default, Serialize)]
pub(crate) struct RowView {
    /// The key of its record; none for a new row.
    pub key: Option<String>,
    /// The key of the record it is a copy of.
    pub copy: Option<String>,
    /// The user may not change the record: the row shows it.
    pub locked: bool,
    /// The user may delete the record, or it isn't saved yet.
    pub removable: bool,
}

#[cfg(test)]
mod tests {
    use super::{Form, FormSpec, RowField, RowForm};
    use crate::Currency;
    use crate::form::probe;
    use crate::relation::{Probe, RelationSpec, ToModel as _};
    use laravel::model::{BelongsTo, HasMany, model};
    use laravel::time::Timestamp;
    use laravel::validation::Sometimes;

    #[model]
    struct Order {
        pub id: i64,
        pub number: String,
        #[has_many]
        pub lines: HasMany<Line>,
    }

    #[model]
    struct Line {
        pub id: i64,
        pub order_id: i64,
        pub name: String,
        pub price: i64,
        pub place: i32,
        pub packed_at: Option<Timestamp>,
        pub secret: Option<String>,
        #[belongs_to]
        pub order: BelongsTo<Order>,
    }

    #[laravel::input(fills = Line)]
    struct StoreLine {
        #[fill(skip)]
        id: Option<i64>,
        name: String,
        price: i64,
        place: Sometimes<i32>,
        packed_at: Option<Timestamp>,
        secret: Option<String>,
    }

    #[laravel::input(fills = Line)]
    struct OtherLine {
        #[fill(skip)]
        id: Option<i64>,
        name: String,
    }

    #[laravel::input(fills = Order)]
    #[validate(anyone)]
    struct StoreOrder {
        number: String,
        #[fill(skip)]
        #[validate(max_items(7))]
        lines: Vec<StoreLine>,
    }

    fn lines() -> RelationSpec {
        (&&Probe::<Order, _>::new(Order::lines))
            .declare("lines")
            .rows(
                Order::lines,
                |order: &Order| &order.lines,
                |input: &mut StoreOrder| &mut input.lines,
                "id",
                |line| &line.id,
                |line| line.replicate(),
            )
            .position(Line::place)
            .spec()
    }

    /// The names a row shows in the form `change` makes of the generated one.
    fn shown<C: super::Complete>(change: impl FnOnce(Form<Order>) -> Form<Order, C>) -> Vec<&'static str> {
        let inputs = vec![std::any::type_name::<StoreOrder>()];
        let form = FormSpec::generated(probe::fields::<StoreOrder>(), Some(vec![lines()]), inputs).with_rows();
        let form = change(Form::at(form)).finished().checked();
        let (_, row) = form.row_fields().next().unwrap();
        row.names().to_vec()
    }

    #[test]
    fn an_address_names_a_field_of_a_row() {
        let read = |address| RowField::of(address).map(|field| (field.list, field.at, field.name));
        assert_eq!(read("lines.product_id"), Some(("lines", None, "product_id")));
        assert_eq!(read("lines.2.product_id"), Some(("lines", Some(2), "product_id")));
        assert_eq!(read("lines.x.product_id"), None);
        assert_eq!(read("product_id"), None);
    }

    type LineForm = RowForm<Line, StoreLine>;

    #[test]
    fn a_row_shows_what_it_names_or_all_it_can() {
        assert_eq!(lines().rows.unwrap().most, (Some(7), Some(7)));
        assert_eq!(shown(|form| form), ["name", "price", "packed_at", "secret"]);
        let named = |form: Form<Order>| {
            form.field(Order::lines).row(|line: LineForm| {
                line.field(Line::price)
                    .label("Price")
                    .money_minor(Currency::USD)
                    .field(Line::name)
            })
        };
        assert_eq!(shown(named), ["price", "name"]);
    }

    #[test]
    #[should_panic(expected = "shows `id`, which the panel writes itself")]
    fn a_row_does_not_show_its_key() {
        shown(|form| form.field(Order::lines).row(|line: LineForm| line.field(Line::id)));
    }

    #[test]
    #[should_panic(expected = "shows `place`, which the panel writes itself")]
    fn a_row_does_not_show_its_place() {
        shown(|form| form.field(Order::lines).row(|line: LineForm| line.field(Line::place)));
    }

    #[test]
    #[should_panic(expected = "shows `name`, which has no control in a row")]
    fn a_row_has_no_control_for_a_long_text() {
        shown(|form| {
            form.field(Order::lines)
                .row(|line: LineForm| line.field(Line::name).textarea())
        });
    }

    #[test]
    #[should_panic(expected = "gives `price` `.helper(..)`, which a row doesn't draw")]
    fn a_row_does_not_draw_a_helper() {
        shown(|form| {
            form.field(Order::lines)
                .row(|line: LineForm| line.field(Line::price).helper("In dollars"))
        });
    }

    #[test]
    #[should_panic(
        expected = "Navis: a row of `lines` in the form of `Order` doesn't show `price`, so a new row couldn't be saved: show it, or make `StoreLine::price` an `Option`/`Sometimes`"
    )]
    fn a_row_shows_what_its_struct_needs() {
        shown(|form| form.field(Order::lines).row(|line: LineForm| line.field(Line::name)));
    }

    #[test]
    #[should_panic(expected = "reads a row of `lines` as `OtherLine`, but its input struct holds `StoreLine`")]
    fn a_row_is_read_as_the_input_struct_holds_it() {
        shown(|form| {
            form.field(Order::lines)
                .row(|line: RowForm<Line, OtherLine>| line.field(Line::name))
        });
    }

    #[test]
    #[should_panic(expected = "gives `lines` an option of a field that picks a record, but it holds rows")]
    fn rows_take_no_option_of_a_picker() {
        shown(|form| form.field(Order::lines).options(|lines| lines));
    }
}
