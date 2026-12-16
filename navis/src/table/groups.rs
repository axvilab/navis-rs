//! Groups of rows: what a table's rows may be gathered by, under a heading for each value.

use laravel::time::tz::TimeZone;
use serde::de::DeserializeOwned;

use super::cell::CellValue;
use super::*;
use crate::form::WithheldFields;
use crate::form::probe::{self, ValueShape};

/// What [`Table::group_rows_by`] takes: a column of the model, or a belongs-to the resource lists in
/// `relations(..)`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "rows of `{M}` can't be grouped by this",
    label = "needs a column of `{M}` or one of its belongs-to",
    note = "name a column of the model, `.group_rows_by(Order::status)`, or a belongs-to from `relations(..)`, `.group_rows_by(Order::customer)`; an encrypted column, a many-to-many and a relation's column have no one value to gather rows by"
)]
pub trait GroupOf<M: Model, K> {
    /// The group it names, or why it can't be one.
    fn group(self, relations: &[RelationSpec]) -> Result<Grouped, String>;
}

/// A group [`GroupOf`] names.
#[doc(hidden)]
pub struct Grouped(GroupSpec);

/// What a table's rows may be grouped by.
#[derive(Clone, Debug)]
pub(crate) struct GroupSpec {
    /// The column's or the belongs-to's name, which is also what the address calls it.
    pub name: &'static str,
    /// The model's column that holds the value.
    pub field: &'static str,
    /// The belongs-to, when it is one.
    pub relation: Option<RelationColumn>,
    pub by: GroupBy,
}

/// What one group has in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupBy {
    Value,
    /// The date the rows hold.
    Date,
    /// The day of the moment the rows hold, on the panel's clock.
    Day,
}

impl GroupSpec {
    /// What tells the group of a row holding `value`; none for an empty one.
    pub(crate) fn text(&self, value: Option<&CellValue>, zone: &TimeZone) -> Option<String> {
        let value = value?;
        match self.by {
            GroupBy::Value => Some(value.plain()),
            GroupBy::Date | GroupBy::Day => Some(value.as_date_time(zone)?.date().to_string()),
        }
    }
}

impl<M: Model, T: DeserializeOwned> GroupOf<M, ByColumn<T>> for Column<M, T> {
    fn group(self, _relations: &[RelationSpec]) -> Result<Grouped, String> {
        let name = self.name();
        let by = match probe::kind_of::<T>().0 {
            ValueShape::Text | ValueShape::Integer | ValueShape::Boolean | ValueShape::Choice(_) => GroupBy::Value,
            ValueShape::Date => GroupBy::Date,
            ValueShape::DateTime | ValueShape::Moment => GroupBy::Day,
            _ => {
                return Err(format!(
                    "groups its rows by `{name}`, whose values hardly ever repeat or aren't one value; group by an enum, yes or no, text, a whole number or a date"
                ));
            }
        };
        Ok(Grouped(GroupSpec {
            name,
            field: name,
            relation: None,
            by,
        }))
    }
}

impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> GroupOf<M, ByQuery<N>> for F {
    fn group(self, relations: &[RelationSpec]) -> Result<Grouped, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let RelationKind::BelongsTo { foreign_key, owner } = relation.kind else {
            return Err(format!(
                "groups its rows by `{}`, which leads to many records; only a belongs-to gathers rows by the one they share",
                relation.name
            ));
        };
        Ok(Grouped(GroupSpec {
            name: relation.name,
            field: foreign_key,
            relation: Some(RelationColumn {
                foreign_key,
                owner: owner.map(|owner| owner.name),
                related: TypeId::of::<N>(),
                related_name: N::META.name,
                show: None,
            }),
            by: GroupBy::Value,
        }))
    }
}

impl<M: Model> TableSpec<M> {
    /// The groups kept from a user who doesn't get what they gather by: a column of the table, a
    /// filter, or, where the table shows no such column, a field or a detail of the record, by the
    /// names in `fields` and `details`.
    pub(crate) fn withhold_groups(&self, withheld: &mut Withheld, fields: &WithheldFields, details: &[&'static str]) {
        let holds = |column: &&ColumnSpec<M>, group: &GroupSpec| {
            column.many.is_none() && (column.name == group.name || column.field() == group.field)
        };
        for group in &self.row_groups {
            let mut columns = self.named.iter().filter(|column| holds(column, group)).peekable();
            let kept = if columns.peek().is_some() {
                columns.any(|column| withheld.has_column(column))
            } else {
                let elsewhere = |name: &str| fields.has(name) || details.contains(&name);
                let mut filters = self.filters.iter().filter(|filter| filter.held() == group.field);
                filters.any(|filter| withheld.has_filter(filter)) || elsewhere(group.name) || elsewhere(group.field)
            };
            if kept {
                withheld.groups.push(group.name);
            }
        }
    }

    /// The column that shows what `group` gathers by: the table's own, else the model's.
    pub(crate) fn group_column(&self, group: &GroupSpec) -> Option<ColumnSpec<M>> {
        let mut own = self.named.iter().chain(&self.generated);
        if let Some(column) = own.find(|column| column.name == group.name && column.many.is_none()) {
            return Some(column.clone());
        }
        let field = M::META.columns.iter().find(|field| field.name == group.field)?;
        Some(ColumnSpec::new(group.name, Read::Field(field.value, field.field)))
    }
}

impl<M: Model, C: Cursor> Table<M, C> {
    /// Lets users gather the rows by this column, under a heading for each value with how many
    /// records it holds and what its [footers](Self::footer_sum) come to. Called again it offers one
    /// more; the toolbar's menu has them all, with "Not grouped", which a list opens with. The
    /// choice is in the address: `?group=status`.
    ///
    /// ```ignore
    /// table.group_rows_by(Order::status).group_rows_by(Order::customer).group_rows_by(Order::placed_at)
    /// ```
    ///
    /// It takes an enum, yes or no, text, a whole number, a date or a moment, or a belongs-to, whose
    /// groups are its records. The rows are sorted by it first, then as the user sorts them. A group
    /// that goes on past the page has its heading again on the next one.
    ///
    /// Moments are gathered by their day on the panel's clock, the latest first, in the order of
    /// their time alone; groups of days have no count and no footers. Who doesn't get the column
    /// ([`allowed`](Self::allowed)) isn't offered the group. A card and a page's
    /// [`RecordList`](crate::block::RecordList) have no groups.
    ///
    /// # Panics
    ///
    /// At start, for a kind of value that isn't one of these, a relation to many records, one the
    /// resource doesn't list, or the same column twice.
    #[must_use]
    #[track_caller]
    pub fn group_rows_by<X: GroupOf<M, K>, K>(mut self, column: X) -> Table<M, C::Settled> {
        let model = M::META.name;
        let group = match column.group(&self.spec.relations) {
            Ok(Grouped(group)) => group,
            Err(problem) => panic!("Navis: the table of `{model}` {problem}"),
        };
        assert!(
            self.spec.row_groups.iter().all(|known| known.name != group.name),
            "Navis: the table of `{model}` groups its rows by `{}` twice",
            group.name
        );
        self.spec.row_groups.push(group);
        Table::at(self.spec)
    }
}

#[cfg(test)]
mod tests {
    use laravel::model::model;

    use super::*;

    #[model]
    pub struct Part {
        pub id: i64,
        pub name: String,
        pub group: String,
        pub weight: f64,
    }

    fn table() -> Table<Part> {
        Table::generated(Vec::new())
    }

    #[test]
    #[should_panic(expected = "groups its rows by `name` twice")]
    fn one_column_twice_stops_the_start() {
        let _ = table().group_rows_by(Part::name).group_rows_by(Part::name);
    }

    #[test]
    #[should_panic(expected = "groups its rows by `weight`, whose values hardly ever repeat")]
    fn a_number_with_a_fraction_stops_the_start() {
        let _ = table().group_rows_by(Part::weight);
    }

    #[test]
    #[should_panic(expected = "filters by `group`, a name the table's address keeps for itself")]
    fn a_filter_named_as_the_addresses_group_stops_the_start() {
        let _ = table().filter(Part::group);
    }

    #[test]
    fn a_column_of_that_name_may_gather_the_rows() {
        let table = table().group_rows_by(Part::group).finished();
        assert_eq!(table.row_groups[0].name, "group");
    }
}
