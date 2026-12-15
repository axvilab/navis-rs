//! To-many columns: the titles of related records, or a count or another aggregate of them.

use super::*;

/// A relation's query of `N` keeping the rows that meet a condition: the typed start of a
/// to-many column's sums, kept as `dyn Any` until [`Table::sum`] and its kin know `N`.
pub(super) type EagerOf<M, N> = Arc<dyn Fn(Condition) -> Eager<M, N> + Send + Sync>;

/// A column that shows the records a to-many relation (has-many, many-to-many, through) leads
/// to: their titles, or a count or another aggregate of them. Every value is read for the whole
/// page with the page's query, and each counts only the related records the user sees.
#[derive(Clone)]
pub(crate) struct ManyColumn<M> {
    /// The relation's name; the column is named by it and by what it shows: `orders_count`.
    pub relation: &'static str,
    pub related: TypeId,
    pub related_name: &'static str,
    /// The related records are the row's own (has-many), so a column of theirs points back.
    pub owned: bool,
    pub shows: Many,
    /// A click on "+3" shows every title in the cell, and another hides them again.
    pub expandable: bool,
    /// Loads at most `n` related records the condition keeps, and their count.
    pub titles: TitlesLoad<M>,
    pub count: Load<M>,
    pub exists: Load<M>,
    /// The aggregate of [`Many::Of`], once [`Table::sum`] or its kin typed it.
    pub of: Option<(Load<M>, FromJson)>,
    /// The number of related records the condition keeps, as a subquery to sort by.
    pub count_expr: Arc<dyn Fn(Condition) -> Expr + Send + Sync>,
    /// Whether a related record meets the condition, to search and sort by.
    pub exists_where: Arc<dyn Fn(Condition) -> Condition + Send + Sync>,
    pub(super) eager: Arc<dyn Any + Send + Sync>,
}

/// A to-many column's value in one row.
#[derive(Clone, Debug)]
pub(crate) enum ManyCell {
    /// A count, a sum and the like.
    Value(Value<'static>),
    /// The keys of the related records loaded, as JSON, and how many the row has.
    Titles { keys: Vec<serde_json::Value>, total: u64 },
}

impl ManyCell {
    /// A related record's key as text, as the records read for a page are found by.
    pub(crate) fn plain(key: &serde_json::Value) -> String {
        match key {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// A related record's key as a value of a query.
    pub(crate) fn value(key: &serde_json::Value) -> Value<'static> {
        match key {
            serde_json::Value::Number(number) if let Some(whole) = number.as_i64() => Value::BigInteger(Some(whole)),
            other => Value::Text(Some(Self::plain(other).into())),
        }
    }
}

/// What a to-many column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Many {
    /// The related records' titles, this many at most, then how many more: "Rust, Laravel +2".
    Titles(u8),
    Count,
    Exists,
    /// An aggregate of the related records' column.
    Of(Function, &'static str),
}

/// What an aggregate computes over a column of the related records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Function {
    Sum,
    Max,
    Min,
    Avg,
}

impl Function {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Max => "max",
            Self::Min => "min",
            Self::Avg => "avg",
        }
    }
}

impl Many {
    /// The key the framework writes the value under in a row's JSON, for the relation `name`.
    pub(crate) fn key(self, name: &str) -> String {
        match self {
            Self::Titles(_) => name.to_owned(),
            Self::Count => format!("{name}_count"),
            Self::Exists => format!("{name}_exists"),
            Self::Of(function, column) => format!("{name}_{}_{column}", function.as_str()),
        }
    }
}

/// The titles a to-many column shows by default.
const TITLES: u8 = 3;

/// Makes the column of a to-many relation's titles: what a record's page shows a relation by
/// when the table has no column of it.
pub(crate) type ManyMaker<M> = Arc<dyn Fn() -> ManyColumn<M> + Send + Sync>;

impl<M: Model> ManyColumn<M> {
    /// What makes the column of the relation `F`'s titles, for a record's page.
    pub(crate) fn maker<N: Model, F: Relation<M, Related = N> + Copy + Send + Sync + 'static>(
        name: &'static str,
        relation: F,
        related_name: &'static str,
    ) -> ManyMaker<M> {
        Arc::new(move || Self::of(name, relation, related_name, false))
    }

    /// The column of the relation `F` to `N`.
    pub(super) fn of<N: Model, F: Relation<M, Related = N>>(
        name: &'static str,
        relation: F,
        related_name: &'static str,
        owned: bool,
    ) -> Self {
        let eager: EagerOf<M, N> = Arc::new(move |condition| relation.query(move |query| query.filter(condition)));
        let titles = Arc::clone(&eager);
        let count = Arc::clone(&eager);
        let exists = Arc::clone(&eager);
        Self {
            relation: name,
            related: TypeId::of::<N>(),
            related_name,
            owned,
            shows: Many::Titles(TITLES),
            expandable: true,
            titles: Arc::new(move |query, condition, most| {
                let limited = relation.query({
                    let condition = condition.clone();
                    move |query| {
                        let query = query.filter(condition);
                        match most {
                            Some(most) => query.limit(most),
                            None => query,
                        }
                    }
                });
                query.with(limited).with_count(titles(condition))
            }),
            count: Arc::new(move |query, condition| query.with_count(count(condition))),
            exists: Arc::new(move |query, condition| query.with_exists(exists(condition))),
            of: None,
            count_expr: Arc::new(move |condition| relation.count_where(condition).into_expr()),
            exists_where: Arc::new(move |condition| relation.exists_where(condition)),
            eager: Arc::new(eager),
        }
    }

    /// What loads the column's values with the rows, given the condition on the related
    /// records. On a `page` a titles column loads the titles it shows and twenty more, which
    /// a click on "+3" shows (or the pointer, resting on it); a download loads them all.
    pub(crate) fn loader(&self, page: bool) -> Option<Load<M>> {
        match self.shows {
            Many::Titles(most) => {
                let titles = Arc::clone(&self.titles);
                let most = page.then_some(u64::from(most) + 20);
                Some(Arc::new(move |query, condition| titles(query, condition, most)))
            }
            Many::Count => Some(Arc::clone(&self.count)),
            Many::Exists => Some(Arc::clone(&self.exists)),
            Many::Of(..) => self.of.as_ref().map(|(load, _)| Arc::clone(load)),
        }
    }

    /// What reads the column's values from rows written as JSON.
    pub(crate) fn reader(&self) -> ManyReader {
        ManyReader {
            relation: self.relation,
            shows: self.shows,
            of: self.of.as_ref().map(|(_, read)| Arc::clone(read)),
        }
    }
}

/// Reads a to-many column's values from rows written as JSON.
#[derive(Clone)]
pub(crate) struct ManyReader {
    relation: &'static str,
    pub shows: Many,
    of: Option<FromJson>,
}

impl ManyReader {
    /// The column's value in a row written as JSON, `key` being the name of the related
    /// model's key in its JSON: the keys of the related records loaded and how many there are,
    /// for titles.
    pub(crate) fn read(&self, row: &serde_json::Value, key: &str) -> ManyCell {
        let name = self.relation;
        let found = row.get(self.shows.key(name)).unwrap_or(&serde_json::Value::Null);
        match self.shows {
            Many::Titles(_) => {
                // A relation of one record, such as a has-one-through, loads it alone or `null`.
                let one = std::slice::from_ref(found);
                let records = match found {
                    serde_json::Value::Array(records) => records.as_slice(),
                    serde_json::Value::Object(_) => one,
                    _ => &[],
                };
                let keys = records.iter().filter_map(|record| record.get(key)).cloned().collect();
                let total = row
                    .get(Many::Count.key(name))
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                ManyCell::Titles { keys, total }
            }
            Many::Count => ManyCell::Value(Value::BigInteger(found.as_i64())),
            Many::Exists => ManyCell::Value(Value::Boolean(found.as_bool())),
            Many::Of(..) => match &self.of {
                Some(read) => ManyCell::Value(read(found)),
                None => ManyCell::Value(Value::Text(None)),
            },
        }
    }
}
