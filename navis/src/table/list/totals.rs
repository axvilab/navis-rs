//! The footers of a table's page: one query over every record the list finds, and their words.

use super::*;
use crate::table::footers::Total;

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
        // Over the rows' keys and values under names of ours, through a union of one, as the tabs
        // count: a query of distinct rows adds each up once.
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
        let Some(row) = db::union_all([rows]).select(asked).into_query().select_one().await? else {
            return Ok(None);
        };
        let mut at = 1;
        let mut totals = Totals {
            records: row.try_get(0)?,
            columns: HashMap::new(),
        };
        for column in footed {
            let read = column.footers.iter().map(|footer| footer.read(&row, &mut at));
            totals
                .columns
                .insert(column.name.to_string(), read.collect::<laravel::Result<_>>()?);
        }
        Ok(Some(totals))
    }
}

impl Totals {
    /// The footers of `column`, written as its values are.
    pub(super) fn of<M>(&self, column: &ColumnSpec<M>, cx: &CellContext<'_>) -> Vec<FooterView> {
        let totals = self.columns.get(column.name.as_ref()).into_iter().flatten();
        totals
            .map(|total| FooterView {
                label: cx.i18n.get(cx.lang, total.footer.label(), &[]),
                text: written(total, column, cx),
            })
            .collect()
    }
}

/// What `total` came to: a count as a number, the rest as a cell of `column` writes it.
fn written<M>(total: &Total, column: &ColumnSpec<M>, cx: &CellContext<'_>) -> String {
    let write = |value: &cell::CellValue| match total.footer {
        Footer::Count | Footer::Yes => cx.formats.number(value.as_number().unwrap_or_default(), 0),
        _ => cell::text(column.look(), value, cx),
    };
    let Some(from) = total.value.as_ref().map(write) else {
        return "—".to_owned();
    };
    match total.to.as_ref().map(write) {
        Some(to) if to != from => format!("{from} – {to}"),
        _ => from,
    }
}
