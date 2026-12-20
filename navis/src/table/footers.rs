//! What stands under a table's columns: a sum, an average, a range or a count over every record the
//! list finds, not only those of the page.

use laravel::db::{AssertSqlSafe, Row, Selection, col};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime};

use super::cell::{CellValue, Kind};
use super::*;
use crate::form::probe::ValueShape;
use crate::value::{Numerical, Spans};

/// One thing under a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Footer {
    Sum(Kind),
    Average,
    /// The smallest and the largest value.
    Range(Kind),
    /// How many records have a value.
    Count,
    /// How many say yes.
    Yes,
}

/// What a footer came to; a range with two ends, the others with one value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Total {
    pub footer: Footer,
    /// The value; none where no record has one.
    pub value: Option<CellValue>,
    /// The largest value of a range.
    pub to: Option<CellValue>,
}

impl Footer {
    /// Its words in English, which the panel translates.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Sum(_) => "Sum",
            Self::Average => "Average",
            Self::Range(_) => "Range",
            Self::Count => "Count",
            Self::Yes => "Yes",
        }
    }

    /// What the query of the footers selects for it, of the column it calls `column`: a name of
    /// ours, not the application's.
    pub(crate) fn selections(self, column: &str) -> Vec<Selection> {
        let value = || col(column);
        match self {
            Self::Sum(_) => vec![value().sum().into()],
            Self::Average => vec![value().avg().into()],
            Self::Range(_) => vec![value().min().into(), value().max().into()],
            Self::Count => vec![value().count().into()],
            // The query builder has no condition to count by.
            Self::Yes => {
                let yes = format!("nullif({column}, false)");
                vec![laravel::db::expr(laravel::db::raw!(AssertSqlSafe(yes))).count().into()]
            }
        }
    }

    /// Reads what [`selections`](Self::selections) selected from `row`, from the column `at` on,
    /// which it moves past them.
    pub(crate) fn read(self, row: &Row, at: &mut usize) -> laravel::Result<Total> {
        let mut next = |kind: Kind| {
            let value = read(row, *at, kind);
            *at += 1;
            value
        };
        let (value, to) = match self {
            // Nothing adds up to nothing, as a relation's `.sum(..)` does.
            Self::Sum(kind) => (next(kind)?.or(Some(CellValue::Integer(0))), None),
            Self::Average => (next(Kind::Number)?, None),
            Self::Range(kind) => (next(kind)?, next(kind)?),
            Self::Count | Self::Yes => (next(Kind::Integer)?, None),
        };
        Ok(Total {
            footer: self,
            value,
            to,
        })
    }
}

/// The value of this kind in the column `at` of `row`.
pub(crate) fn read(row: &Row, at: usize, kind: Kind) -> laravel::Result<Option<CellValue>> {
    Ok(match kind {
        Kind::Date => row.try_get::<Option<Date>>(at)?.map(CellValue::Date),
        Kind::DateTime => row.try_get::<Option<DateTime>>(at)?.map(CellValue::DateTime),
        Kind::Moment => row.try_get::<Option<Timestamp>>(at)?.map(CellValue::Moment),
        _ => {
            // PostgreSQL and MySQL add whole numbers up as decimals, which a decimal reads from
            // every database; it reads no float, which is one already.
            let Ok(exact) = row.try_get::<Option<Decimal>>(at) else {
                return Ok(row.try_get::<Option<f64>>(at)?.map(CellValue::Number));
            };
            exact.and_then(|exact| {
                let text = exact.to_string();
                match text.parse() {
                    Ok(whole) if kind == Kind::Integer => Some(CellValue::Integer(whole)),
                    _ => text.parse().ok().map(CellValue::Number),
                }
            })
        }
    })
}

impl<M: TableRow> TableSpec<M> {
    /// Stops at start when the column is a related record's: the cursor took a column the database
    /// holds, and a belongs-to's `.show(..)` names one of another table.
    #[track_caller]
    fn footer(&mut self, footer: Footer) {
        let model = M::NAME;
        let column = self.last();
        assert!(
            column.relation.is_none(),
            "Navis: the table of `{model}` has a footer under `{}`, a column of a related record, which many rows may share; a footer follows a column of `{model}`",
            column.name
        );
        if !column.footers.contains(&footer) {
            column.footers.push(footer);
        }
    }
}

/// How a footer's number is read: a whole number stays one.
const fn number(shape: &ValueShape) -> Kind {
    match shape {
        ValueShape::Integer => Kind::Integer,
        _ => Kind::Number,
    }
}

impl<M: TableOf, C> Table<M, C> {
    /// The column's sum under it, over every record the list finds, whatever the page: those of the
    /// open tab, the search, the filters and the resource's `fn query`, and in a related list those
    /// of its record. It shows as the column does, money as money; empty values are left out.
    ///
    /// ```ignore
    /// .column(Order::total_cents).money_minor(Currency::USD).footer_sum().footer_avg()
    /// .column(Order::placed_at).footer_range()
    /// ```
    ///
    /// All the footers of a table are read with its count, in one query. A
    /// [`RecordList`](crate::block::RecordList) shows them too. Who doesn't get the column
    /// ([`allowed`](Self::allowed)) doesn't get its footers.
    ///
    /// # Panics
    ///
    /// At start, under a column of a related record ([`show`](Self::show)).
    #[must_use]
    #[track_caller]
    pub fn footer_sum(mut self) -> Self
    where
        M: CanTotal,
        C: FooterCursor,
        C::Value: Numerical,
    {
        self.spec.footer(Footer::Sum(number(&C::kind())));
        self
    }

    /// The column's average under it, over every record the list finds that has a value, as
    /// [`footer_sum`](Self::footer_sum) adds them up.
    ///
    /// # Panics
    ///
    /// As [`footer_sum`](Self::footer_sum).
    #[must_use]
    #[track_caller]
    pub fn footer_avg(mut self) -> Self
    where
        M: CanTotal,
        C: FooterCursor,
        C::Value: Numerical,
    {
        self.spec.footer(Footer::Average);
        self
    }

    /// The column's smallest and largest value under it, of numbers or of dates, over every record
    /// the list finds, as [`footer_sum`](Self::footer_sum) adds them up.
    ///
    /// # Panics
    ///
    /// As [`footer_sum`](Self::footer_sum).
    #[must_use]
    #[track_caller]
    pub fn footer_range<K>(mut self) -> Self
    where
        M: CanTotal,
        C: FooterCursor,
        C::Value: Spans<K>,
    {
        let shape = C::kind();
        let kind = match shape {
            ValueShape::Date => Kind::Date,
            ValueShape::DateTime => Kind::DateTime,
            _ if <C::Value as Spans<K>>::DATES => Kind::Moment,
            _ => number(&shape),
        };
        self.spec.footer(Footer::Range(kind));
        self
    }

    /// How many of the records the list finds have a value in the column, under it; in a column of
    /// yes and no, how many say yes. It follows any column of the model.
    ///
    /// ```ignore
    /// .column(Order::is_paid).footer_count()
    /// ```
    ///
    /// # Panics
    ///
    /// As [`footer_sum`](Self::footer_sum).
    #[must_use]
    #[track_caller]
    pub fn footer_count(mut self) -> Self
    where
        M: CanTotal,
        C: FooterCursor,
    {
        self.spec.footer(match C::kind() {
            ValueShape::Boolean => Footer::Yes,
            _ => Footer::Count,
        });
        self
    }
}
