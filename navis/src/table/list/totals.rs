//! The footers of a table's page and of its groups of rows: one query over every record the list
//! finds, and their words.

use laravel::db::Row;

use super::*;
use crate::table::footers::{self, Total};

/// How many records were added up, and what each column with footers came to, by its name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Totals {
    pub records: u64,
    pub columns: HashMap<String, Vec<Total>>,
}

/// A footer as the template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct FooterView {
    pub label: String,
    pub text: String,
    /// The other end of a range.
    pub to: Option<String>,
}

impl<M: Model> Shape<'_, M> {
    /// The columns with footers, of those the user gets.
    fn footed(&self) -> Vec<&ColumnSpec<M>> {
        let mut columns = self.columns();
        columns.retain(|column| !column.footers.is_empty());
        columns
    }

    /// What the footers come to over every row of `found`, with how many there are, in one query;
    /// `None` for a table without footers.
    pub(super) async fn totals(&self, found: &Builder<M>) -> laravel::Result<Option<Totals>> {
        let footed = self.footed();
        if footed.is_empty() {
            return Ok(None);
        }
        let row = added_up(found, &footed, None).into_query().select_one().await?;
        row.map(|row| Totals::read(&row, &footed)).transpose()
    }

    /// The same for each value of the model's column `field`, of this kind, among the rows of
    /// `found`: the value as text, none for an empty one. Nothing for a table that neither counts
    /// nor has footers.
    pub(super) async fn group_totals(
        &self,
        found: &Builder<M>,
        field: &str,
        kind: Kind,
    ) -> laravel::Result<Vec<(Option<String>, Totals)>> {
        let footed = self.footed();
        if footed.is_empty() && !self.table.counted {
            return Ok(Vec::new());
        }
        let rows = added_up(found, &footed, Some(field)).into_query().select().await?;
        rows.iter()
            .map(|row| {
                // The value comes last.
                let at = row.len().saturating_sub(1);
                let value = match kind {
                    Kind::Integer => footers::read(row, at, kind)?.map(|value| value.plain()),
                    Kind::Boolean => row.try_get::<Option<bool>>(at)?.map(|value| value.to_string()),
                    _ => row.try_get::<Option<String>>(at)?,
                };
                Ok((value, Totals::read(row, &footed)?))
            })
            .collect()
    }
}

/// The query that counts the rows of `found` and adds up the columns `footed`, for all of them or
/// for each value of the model's column `group`, which it then selects last.
///
/// Over the rows' keys and values under names of ours, through a union of one, as the tabs count: a
/// query of distinct rows adds each up once.
fn added_up<M: Model>(found: &Builder<M>, footed: &[&ColumnSpec<M>], group: Option<&str>) -> Builder {
    let own = |column: &str| col(format!("{}.{column}", M::META.table));
    let name = |at: usize| format!("navis_footer_{at}");
    let mut rows = found.clone().select_column(own(M::META.key.name()));
    let mut asked = vec![col("*").count().into()];
    for (at, column) in footed.iter().enumerate() {
        rows = rows.add_select([own(&column.name).alias(name(at))]);
        for footer in &column.footers {
            asked.extend(footer.selections(&name(at)));
        }
    }
    let Some(group) = group else {
        return db::union_all([rows]).select(asked);
    };
    asked.push(col("navis_group").into());
    rows = rows.add_select([own(group).alias("navis_group")]);
    db::union_all([rows]).select(asked).group_by([col("navis_group")])
}

impl Totals {
    /// Reads a row of [`added_up`].
    fn read<M>(row: &Row, footed: &[&ColumnSpec<M>]) -> laravel::Result<Self> {
        let mut at = 1;
        let mut columns = HashMap::new();
        for column in footed {
            let read = column.footers.iter().map(|footer| footer.read(row, &mut at));
            columns.insert(column.name.to_string(), read.collect::<laravel::Result<_>>()?);
        }
        Ok(Self {
            records: row.try_get(0)?,
            columns,
        })
    }

    /// The footers of `column`, written as its values are.
    pub(super) fn of<M>(&self, column: &ColumnSpec<M>, cx: &CellContext<'_>) -> Vec<FooterView> {
        let totals = self.columns.get(column.name.as_ref()).into_iter().flatten();
        totals.map(|total| written(total, column, cx)).collect()
    }
}

/// What `total` came to: a count as a number, the rest as a cell of `column` writes it; an empty one
/// as an empty cell.
fn written<M>(total: &Total, column: &ColumnSpec<M>, cx: &CellContext<'_>) -> FooterView {
    let write = |value: &cell::CellValue| match total.footer {
        Footer::Count | Footer::Yes => cx.formats.number(value.as_number().unwrap_or_default(), 0),
        _ => cell::text(column.look(), value, cx),
    };
    let text = total.value.as_ref().map_or_else(|| "—".to_owned(), write);
    FooterView {
        label: cx.i18n.get(cx.lang, total.footer.label(), &[]),
        to: total.to.as_ref().map(write).filter(|to| *to != text),
        text,
    }
}
