//! Rows held in memory, searched, filtered, sorted, added up and paged by the panel: [`AllRows`].

use std::cmp::Ordering;
use std::sync::atomic::Ordering as Atomic;

use laravel::db::Value;
use laravel::time::tz::TimeZone;

use super::cell::{self, CellValue, Kind};
use super::{Direction, GroupBy, Rows, TableAsk, TableData, TableFooter, TableRow};
use crate::kind::FilterValue;

/// Every row of a [`TableData`] at once, as an API answers them or a file holds them: the panel
/// does the rest. [`rows`](Self::rows) answers a [`TableAsk`] as a resource's list answers the
/// same address: the same search, filters, order, footers, groups and pages.
///
/// ```ignore
/// #[navis::table_data]
/// impl TableData for Rates {
///     type Row = Rate;
///     type Narrow = ();
///
///     fn table(table: Table<Rates>) -> Table<Rates> {
///         table.column(Rate::zone).searchable().sortable().column(Rate::price_cents).sortable().footer_sum()
///     }
///
///     async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Rate>> {
///         Ok(AllRows::new(rates().await?).rows(&ask))
///     }
/// }
///
/// impl CanSearch for Rates {}
/// impl CanSort for Rates {}
/// impl CanTotal for Rates {}
/// ```
///
/// A row is found when one of the searched columns holds the search, whatever its case, or a
/// column of whole numbers equals it, or an enum's column shows it in words. Rows with no value
/// come last whichever way they are sorted, and rows of the same value go by their keys; with no
/// sort asked, the rows go by their keys, the largest first. A tab's rows are the application's
/// to pick, as it knows what its tab keeps: pass only those of [`TableAsk::tab`].
#[derive(Clone, Debug)]
pub struct AllRows<R> {
    rows: Vec<R>,
}

impl<R: TableRow> AllRows<R> {
    /// Every row there is.
    pub fn new(rows: impl IntoIterator<Item = R>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
        }
    }

    /// The page of rows `ask` asks for, with what it asks of them: those found, in order, with
    /// their footers, counted when the table counts.
    #[must_use]
    pub fn rows<S: TableData<Row = R>>(self, ask: &TableAsk<'_, S>) -> Rows<R> {
        let mut found = self.found(ask);
        let footers = footers(&found, ask);
        let total = found.len() as u64;
        ask.seen.sort.store(true, Atomic::Relaxed);
        ask.seen.group.store(true, Atomic::Relaxed);
        found.sort_by(|a, b| order(a, b, ask));
        let from = usize::try_from(ask.offset).unwrap_or(usize::MAX);
        let limit = usize::try_from(ask.limit).unwrap_or(usize::MAX);
        let page: Vec<R> = found.into_iter().skip(from).take(limit).collect();
        let rows = if ask.counts {
            Rows::counted(page, total)
        } else {
            let more = ask.offset.saturating_add(page.len() as u64) < total;
            Rows::more(page, more)
        };
        rows.with_footers(
            footers
                .iter()
                .map(|(column, footer, value)| (*column, *footer, value.clone())),
        )
    }

    /// How many rows `ask` finds: the number of a [tab](super::Table::tab).
    #[must_use]
    pub fn count<S: TableData<Row = R>>(self, ask: &TableAsk<'_, S>) -> u64 {
        self.found(ask).len() as u64
    }

    /// The rows the search and the filters of `ask` find.
    fn found<S: TableData<Row = R>>(self, ask: &TableAsk<'_, S>) -> Vec<R> {
        ask.seen.search.store(true, Atomic::Relaxed);
        if let Ok(mut read) = ask.seen.filters.lock() {
            read.extend(ask.filters.iter().map(|(column, _)| (*column).to_owned()));
        }
        let mut rows = self.rows;
        if let Some(term) = ask.search {
            rows.retain(|row| searched(row, term, &ask.searched));
        }
        rows.retain(|row| {
            ask.filters
                .iter()
                .all(|(column, value)| keeps(value, held(row, column).as_ref(), ask.zone))
        });
        rows
    }
}

/// What `row` holds in its column `column`; `None` when it is empty.
fn held<R: TableRow>(row: &R, column: &str) -> Option<CellValue> {
    let field = R::columns().iter().find(|field| field.name == column)?;
    cell::read((field.value)(row)).1
}

/// Whether `row` holds `term` in one of the columns `searched`: text holding it, whatever its
/// case, a whole number equal to it, or a value of an enum whose words hold it (`words`).
fn searched<R: TableRow>(row: &R, term: &str, searched: &[(&str, Option<Vec<&'static str>>)]) -> bool {
    let term_folded = term.to_lowercase();
    searched.iter().any(|(column, words)| {
        let Some(field) = R::columns().iter().find(|field| field.name == *column) else {
            return false;
        };
        let (kind, value) = cell::read((field.value)(row));
        let Some(value) = value else {
            return false;
        };
        if let Some(words) = words {
            let value = value.plain();
            return words.iter().any(|word| *word == value);
        }
        match kind {
            Kind::Text => value.plain().to_lowercase().contains(&term_folded),
            Kind::Integer => term
                .parse::<i64>()
                .is_ok_and(|number| value == CellValue::Integer(number.into())),
            _ => false,
        }
    })
}

/// Whether a row holding `value` is kept by the filter set to `kept`; an empty value never is. A
/// date and time without a zone is held up to a moment as the clock of `zone` shows that moment.
fn keeps(kept: &FilterValue<Value<'static>>, value: Option<&CellValue>, zone: &TimeZone) -> bool {
    let Some(value) = value else {
        return false;
    };
    let compared = |end: &Value<'static>| {
        let end = match (value, cell::read(end.clone()).1?) {
            (CellValue::DateTime(_), CellValue::Moment(moment)) => CellValue::DateTime(zone.to_datetime(moment)),
            (_, end) => end,
        };
        compare(value, &end)
    };
    match kept {
        FilterValue::OneOf(values) => values.iter().any(|one| compared(one) == Some(Ordering::Equal)),
        FilterValue::Is(flag) => *value == CellValue::Boolean(*flag),
        FilterValue::Between { from, to } => {
            let after = from
                .as_ref()
                .is_none_or(|from| compared(from).is_some_and(Ordering::is_ge));
            let before = to.as_ref().is_none_or(|to| compared(to).is_some_and(Ordering::is_le));
            after && before
        }
        FilterValue::Contains(text) => value.plain().to_lowercase().contains(&text.to_lowercase()),
    }
}

/// How `a` compares with `b`, as a database compares them: numbers by their value whether whole
/// or not, text by its characters' codes; `None` for values of kinds that don't compare.
fn compare(a: &CellValue, b: &CellValue) -> Option<Ordering> {
    match (a, b) {
        (CellValue::Integer(a), CellValue::Integer(b)) => Some(a.cmp(b)),
        (CellValue::Integer(_) | CellValue::Number(_), CellValue::Integer(_) | CellValue::Number(_)) => {
            a.as_number()?.partial_cmp(&b.as_number()?)
        }
        (CellValue::Text(a), CellValue::Text(b)) => Some(a.cmp(b)),
        (CellValue::Boolean(a), CellValue::Boolean(b)) => Some(a.cmp(b)),
        (CellValue::Date(a), CellValue::Date(b)) => Some(a.cmp(b)),
        (CellValue::Time(a), CellValue::Time(b)) => Some(a.cmp(b)),
        (CellValue::DateTime(a), CellValue::DateTime(b)) => Some(a.cmp(b)),
        (CellValue::Moment(a), CellValue::Moment(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

/// `a` and `b` by the values of `column`, empty ones last whichever the `direction`.
fn by<R: TableRow>(a: &R, b: &R, column: &str, direction: Direction) -> Ordering {
    match (held(a, column), held(b, column)) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => {
            let order = compare(&a, &b).unwrap_or(Ordering::Equal);
            if direction == Direction::Descending {
                order.reverse()
            } else {
                order
            }
        }
    }
}

/// The order of `a` and `b` that `ask` asks for: by their group first, when they are grouped,
/// then by the column sorted by, then by their keys; by their keys alone, the largest first, when
/// no sort is asked.
fn order<R: TableRow, S: TableData<Row = R>>(a: &R, b: &R, ask: &TableAsk<'_, S>) -> Ordering {
    let key = R::key_name();
    let (sorted, direction) = ask.sort.unwrap_or((key, Direction::Descending));
    let grouped = ask.group.map_or(Ordering::Equal, |group| {
        let direction = match group.by {
            _ if sorted == group.name => direction,
            GroupBy::Value => Direction::Ascending,
            GroupBy::Date | GroupBy::Day => Direction::Descending,
        };
        by(a, b, group.field, direction)
    });
    if sorted == key {
        return grouped.then_with(|| by(a, b, key, direction));
    }
    grouped
        .then_with(|| by(a, b, sorted, direction))
        .then_with(|| by(a, b, key, Direction::Ascending))
}

/// What the footers `ask` asks for come to over the rows `found`.
fn footers<'a, R: TableRow, S: TableData<Row = R>>(
    found: &[R],
    ask: &TableAsk<'a, S>,
) -> Vec<(&'a str, TableFooter, Value<'static>)> {
    ask.seen.footers.store(true, Atomic::Relaxed);
    ask.footers
        .iter()
        .map(|(column, footer)| {
            let values: Vec<CellValue> = found.iter().filter_map(|row| held(row, column)).collect();
            (*column, *footer, footer_value(*footer, &values))
        })
        .collect()
}

/// What `footer` comes to over `values`, the values a column holds, as a database's `sum`,
/// `avg`, `min`, `max` and `count` work it out: a sum of nothing is a whole zero.
fn footer_value(footer: TableFooter, values: &[CellValue]) -> Value<'static> {
    let count = |of: usize| Value::BigInteger(Some(i64::try_from(of).unwrap_or(i64::MAX)));
    let extreme = |wanted: Ordering| {
        let mut values = values.iter();
        let first = values.next()?;
        Some(values.fold(first, |kept, value| match compare(value, kept) {
            Some(order) if order == wanted => value,
            _ => kept,
        }))
    };
    match footer {
        TableFooter::Sum => {
            let whole: Option<i128> = values
                .iter()
                .map(|value| match value {
                    CellValue::Integer(number) => Some(*number),
                    _ => None,
                })
                .sum();
            match whole {
                // Past what a whole number holds, the sum stops at the end it went past.
                Some(whole) => {
                    let end = if whole < 0 { i64::MIN } else { i64::MAX };
                    Value::BigInteger(Some(i64::try_from(whole).unwrap_or(end)))
                }
                None => Value::Double(Some(values.iter().filter_map(CellValue::as_number).sum())),
            }
        }
        TableFooter::Average => {
            let numbers: Vec<f64> = values.iter().filter_map(CellValue::as_number).collect();
            #[allow(clippy::cast_precision_loss)]
            let average = (!numbers.is_empty()).then(|| numbers.iter().sum::<f64>() / numbers.len() as f64);
            Value::Double(average)
        }
        TableFooter::Smallest => extreme(Ordering::Less).map_or(Value::Double(None), value_of),
        TableFooter::Largest => extreme(Ordering::Greater).map_or(Value::Double(None), value_of),
        TableFooter::Count => count(values.len()),
        TableFooter::Yes => count(
            values
                .iter()
                .filter(|value| **value == CellValue::Boolean(true))
                .count(),
        ),
    }
}

/// `value` as a database value again, as the footers are given.
fn value_of(value: &CellValue) -> Value<'static> {
    match value {
        CellValue::Text(text) => Value::Text(Some(text.clone().into())),
        CellValue::Integer(number) => Value::BigInteger(i64::try_from(*number).ok()),
        CellValue::Number(number) => Value::Double(Some(*number)),
        CellValue::Boolean(flag) => Value::Boolean(Some(*flag)),
        CellValue::Date(date) => Value::Date(Some(*date)),
        CellValue::Time(time) => Value::Time(Some(*time)),
        CellValue::DateTime(moment) => Value::DateTime(Some(*moment)),
        CellValue::Moment(moment) => Value::Timestamp(Some(*moment)),
        CellValue::Json(json) => Value::Text(Some(json.to_string().into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_past_a_whole_number_stops_at_the_end_it_went_past() {
        let low = [CellValue::Integer(i128::from(i64::MIN)), CellValue::Integer(-1)];
        let high = [CellValue::Integer(i128::from(i64::MAX)), CellValue::Integer(1)];
        assert_eq!(footer_value(TableFooter::Sum, &low), Value::BigInteger(Some(i64::MIN)));
        assert_eq!(footer_value(TableFooter::Sum, &high), Value::BigInteger(Some(i64::MAX)));
    }
}
