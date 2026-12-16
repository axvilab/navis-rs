//! Every record a list matches, over all its pages, as the bar of the selected rows offers it.

use super::*;

/// The bar's offer of every record the list matches.
#[derive(Debug, Serialize)]
pub(crate) struct Matching {
    /// How many there are, which the request says back; none when they are more than an action
    /// takes at once.
    pub total: Option<u64>,
    /// "All 340 matching", or how many an action takes at most.
    pub label: String,
}

impl Matching {
    /// The offer beside `page`, when the list goes on past it and counts its records; `limit` is
    /// the most an action takes.
    pub(crate) fn of<M>(page: &Page<M>, limit: usize, cx: &ViewContext<'_>) -> Option<Self> {
        let total = page.total.filter(|total| *total > page.rows.len() as u64)?;
        let limit = u64::try_from(limit).unwrap_or(u64::MAX);
        let (text, count) = match total <= limit {
            true => ("All :count matching", total),
            false => ("At most :count at a time", limit),
        };
        let count = [("count", Formats::new(cx.lang).number(to_f64(count), 0))];
        Some(Self {
            total: (total <= limit).then_some(total),
            label: cx.i18n.get(cx.lang, text, &count),
        })
    }
}

/// The records a list matches, as an action takes them.
pub(crate) struct Matched {
    /// Their keys, each once, in the list's order.
    pub keys: Vec<String>,
    /// How many rows the list has, one past the limit at most.
    pub count: u64,
    /// They are more than an action takes at once, so `keys` aren't all of them.
    pub too_many: bool,
}

/// The records of `query`, the rows a list matches, in the order `state` asks for, up to `limit`.
pub(crate) async fn matched<M: Model>(
    query: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    sort: Option<Expr>,
    limit: usize,
) -> laravel::Result<Matched> {
    let most = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    // One more than fits tells whether they are too many.
    let rows = in_order(query, shape.order(state), sort).limit(most).get().await?;
    let mut seen = HashSet::new();
    Ok(Matched {
        count: rows.len() as u64,
        too_many: rows.len() > limit,
        // A relation may hold a record twice.
        keys: rows.iter().map(key_of).filter(|key| seen.insert(key.clone())).collect(),
    })
}
