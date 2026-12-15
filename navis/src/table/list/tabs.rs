//! A list's tabs: the rows the open one keeps, how many each holds, and the links drawn.

use laravel::http::Request;

use super::*;
use crate::table::TabSpec;
use crate::table::tabs::ALL;

/// A tab as the list draws it: a link.
#[derive(Debug, Serialize)]
pub(crate) struct TabLink {
    pub slug: String,
    pub label: String,
    /// The list with this tab open, its search, filters, sort and page size kept.
    pub url: String,
    pub current: bool,
    /// How many records it holds under the search and the filters set, when the table counts.
    pub count: Option<String>,
}

impl<M: Model> Shape<'_, M> {
    /// The tab open in `state`; none for "All" and for a table without tabs.
    fn open_tab(&self, state: &ListState) -> Option<&TabSpec> {
        self.table.tab(state.tab.as_deref()?)
    }

    /// The rows of `query` that the tab open in `state` keeps.
    pub(crate) async fn in_tab(
        &self,
        query: Builder<M>,
        state: &ListState,
        request: &Request,
    ) -> laravel::Result<Builder<M>> {
        Ok(match self.open_tab(state) {
            Some(tab) => query.filter(tab.condition(request).await?),
            None => query,
        })
    }

    /// The list's tabs. `found` is what the search and the filters of `state` find, before any
    /// tab; `total` how many of them the open tab holds. The others are counted in one query.
    pub(crate) async fn tab_links(
        &self,
        found: &Builder<M>,
        total: Option<u64>,
        state: &ListState,
        request: &Request,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Vec<TabLink>> {
        let tabs = &self.table.tabs;
        if tabs.is_empty() {
            return Ok(Vec::new());
        }
        let entries: Vec<Option<&TabSpec>> = self
            .table
            .all_tab
            .then_some(None)
            .into_iter()
            .chain(tabs.iter().map(Some))
            .collect();
        let is_open = |entry: &Option<&TabSpec>| entry.map(|tab| tab.slug.as_str()) == state.tab.as_deref();
        let mut others = Vec::new();
        if total.is_some() {
            for entry in entries.iter().filter(|entry| !is_open(entry)) {
                others.push(match entry {
                    Some(tab) => found.clone().filter(tab.condition(request).await?),
                    None => found.clone(),
                });
            }
        }
        let mut others = counted(others).await?.into_iter();
        let formats = Formats::new(cx.lang);
        Ok(entries
            .iter()
            .map(|entry| {
                let current = is_open(entry);
                let count = if current { total } else { others.next() };
                TabLink {
                    slug: entry.map_or_else(|| "all".to_owned(), |tab| tab.slug.clone()),
                    label: cx.i18n.get(cx.lang, entry.map_or(ALL, |tab| &tab.label), &[]),
                    url: ListState {
                        tab: entry.map(|tab| tab.slug.clone()),
                        page: 1,
                        ..state.clone()
                    }
                    .url(cx.here),
                    current,
                    count: count.map(|count| formats.number(to_f64(count), 0)),
                }
            })
            .collect())
    }

    /// `error`, which reading the list failed with, naming the tab at fault when one is: the
    /// rows of `found` can be counted, but not those the tab keeps.
    pub(crate) async fn blame_tab(
        &self,
        error: laravel::Error,
        found: &Builder<M>,
        request: &Request,
    ) -> laravel::Error {
        if self.table.tabs.is_empty() || found.count().await.is_err() {
            return error;
        }
        for tab in &self.table.tabs {
            let Ok(condition) = tab.condition(request).await else {
                continue;
            };
            if found.clone().filter(condition).count().await.is_err() {
                return error.context(format!(
                    "Navis: the tab “{}” of the table of `{model}` has a condition the database can't read; it takes the columns of `{model}`",
                    tab.label,
                    model = M::META.name
                ));
            }
        }
        error
    }
}

/// How many rows each of `queries` has, in one query: the first counted, the others beside it as
/// subqueries.
async fn counted<M: Model>(queries: Vec<Builder<M>>) -> laravel::Result<Vec<u64>> {
    // Through a union of one, which keeps the query's own connection, as a plain subquery doesn't;
    // and over its keys, so a query of distinct rows counts them once.
    let mut counts = queries.into_iter().map(|query| {
        let keys = query.select_column(col(format!("{}.{}", M::META.table, M::META.key.name())));
        db::union_all([keys]).select([col("*").count()])
    });
    let Some(first) = counts.next() else {
        return Ok(Vec::new());
    };
    let others: Vec<_> = counts
        .enumerate()
        .map(|(at, count)| count.alias(format!("navis_tab_{at}")))
        .collect();
    let Some(row) = first.add_select(others).into_query().select_one().await? else {
        return Ok(Vec::new());
    };
    (0..row.len()).map(|at| row.try_get::<u64>(at)).collect()
}
