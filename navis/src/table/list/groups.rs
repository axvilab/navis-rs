//! A page's groups of rows: their order in the query, where each starts, and its heading.

use super::*;
use crate::table::{GroupBy, GroupSpec};

/// A group's first row on the page, and what the whole group comes to.
#[derive(Clone, Debug)]
pub(crate) struct GroupStart {
    /// The row's place on the page.
    pub at: usize,
    /// None for a group of days, and where the table neither counts nor adds up.
    pub totals: Option<Totals>,
}

/// The heading over a group's rows.
#[derive(Debug, Serialize)]
pub(crate) struct RowHeading {
    /// What the rows are grouped by.
    pub label: String,
    pub value: Cell,
    /// How many records the group holds, on every page.
    pub count: Option<String>,
    pub footers: Vec<HeadingFooters>,
}

/// What a column comes to within a group.
#[derive(Debug, Serialize)]
pub(crate) struct HeadingFooters {
    pub column: String,
    pub label: String,
    pub hidden: bool,
    pub visible_from: Option<&'static str>,
    pub footers: Vec<FooterView>,
}

/// The toolbar's menu of what the rows may be grouped by.
#[derive(Debug, Serialize)]
pub(crate) struct Grouping {
    /// What they are grouped by now.
    pub current: Option<String>,
    pub choices: Vec<GroupChoice>,
}

#[derive(Debug, Serialize)]
pub(crate) struct GroupChoice {
    pub label: String,
    pub url: String,
    pub current: bool,
}

impl<'a, M: Model> Shape<'a, M> {
    /// What the table's rows may be grouped by, for its user.
    pub(crate) fn groups(&self) -> impl Iterator<Item = &'a GroupSpec> + '_ {
        self.table.row_groups.iter().filter(|group| {
            let left_out = self
                .left_out
                .is_some_and(|name| name == group.field || name == group.name);
            !left_out && !self.withheld.has_group(group)
        })
    }

    /// What the rows are grouped by in `state`.
    pub(crate) fn group(&self, state: &ListState) -> Option<&'a GroupSpec> {
        let name = state.group.as_deref()?;
        self.groups().find(|group| group.name == name)
    }

    /// The one column that still sorts the rows of `state`: those grouped by the day of a moment stay
    /// in the order of the moments.
    pub(super) fn sorted_only_by(&self, state: &ListState) -> Option<&'static str> {
        self.group(state)
            .filter(|group| group.by == GroupBy::Day)
            .map(|group| group.name)
    }

    /// `query` in the order of the groups `state` asks for, before any other; `sort` is what its
    /// sorted relation's column sorts by.
    pub(crate) fn by_group(&self, mut query: Builder<M>, state: &ListState, sort: Option<&Expr>) -> Builder<M> {
        let Some(group) = self.group(state) else {
            return query;
        };
        let (name, direction) = self.order(state);
        let sorted = name == group.name;
        // Sorted by a related record's value, the records go by that, and by their keys where two
        // have the same.
        if let Some(sort) = sort.filter(|_| sorted) {
            query = query
                .order_by(db::expr(sort.clone().is_null()).asc())
                .order_by(by(sort.clone(), direction));
        }
        let direction = match group.by {
            _ if sorted => direction,
            GroupBy::Value => Direction::Ascending,
            GroupBy::Date | GroupBy::Day => Direction::Descending,
        };
        let held = col(format!("{}.{}", M::META.table, group.field));
        query
            .order_by(db::expr(held.clone().is_null()).asc())
            .order_by(by(held, direction))
    }

    /// Where the groups of `rows`, a page of those `found`, start, each with what the whole of it
    /// comes to: one query for all of them.
    pub(super) async fn group_starts(
        &self,
        group: &GroupSpec,
        rows: &[M],
        found: &Builder<M>,
        zone: &TimeZone,
    ) -> laravel::Result<Vec<GroupStart>> {
        let Some(field) = M::META.columns.iter().find(|field| field.name == group.field) else {
            return Ok(Vec::new());
        };
        let mut kind = Kind::Text;
        let texts: Vec<Option<String>> = rows
            .iter()
            .map(|row| {
                let (of, value) = cell::read((field.value)(row));
                kind = of;
                group.text(value.as_ref(), zone)
            })
            .collect();
        let mut totals = Vec::new();
        if group.by == GroupBy::Value && !rows.is_empty() {
            let mut seen = HashSet::new();
            let mut values = Vec::new();
            for (row, text) in rows.iter().zip(&texts) {
                if text.is_some() && seen.insert(text) {
                    values.push((field.value)(row).into_owned());
                }
            }
            let held = || col(format!("{}.{}", M::META.table, group.field));
            let empty = texts.contains(&None).then(|| held().is_null());
            let of_page = found.clone().filter(db::any([Some(held().is_in(values)), empty]));
            totals = self.group_totals(&of_page, group.field, kind).await?;
        }
        // A database whose text compares without its case gathers "Rope" and "rope" in one group.
        let folded = |text: &Option<String>| text.as_ref().map(|text| text.trim_end().to_lowercase());
        let total_of = |text: &Option<String>| {
            let exact = totals.iter().position(|(value, _)| value == text);
            exact.or_else(|| totals.iter().position(|(value, _)| folded(value) == folded(text)))
        };
        let mut starts = Vec::new();
        let mut last = None;
        for (at, text) in texts.into_iter().enumerate() {
            let total = total_of(&text);
            // The group's place among the totals tells it, else the value itself.
            let this = Some((total, text.filter(|_| total.is_none())));
            if this != last {
                starts.push(GroupStart {
                    at,
                    totals: total.map(|at| totals[at].1.clone()),
                });
                last = this;
            }
        }
        Ok(starts)
    }

    /// The menu of what the rows may be grouped by, in `state`, of the groups `offered` lets in.
    pub(crate) fn grouping(
        &self,
        state: &ListState,
        cx: &ViewContext<'_>,
        offered: impl Fn(&GroupSpec) -> bool,
    ) -> Option<Grouping> {
        let groups: Vec<&GroupSpec> = self.groups().filter(|group| offered(group)).collect();
        if groups.is_empty() {
            return None;
        }
        let choice = |label: String, group: Option<&GroupSpec>| GroupChoice {
            label,
            url: ListState {
                group: group.map(|group| group.name.to_owned()),
                page: 1,
                ..state.clone()
            }
            .url(cx.here),
            current: state.group.as_deref() == group.map(|group| group.name),
        };
        let none = choice(cx.i18n.get(cx.lang, "Not grouped", &[]), None);
        let choices: Vec<GroupChoice> = std::iter::once(none)
            .chain(
                groups
                    .iter()
                    .map(|group| choice(self.group_label(group, cx), Some(group))),
            )
            .collect();
        Some(Grouping {
            current: self.group(state).map(|group| self.group_label(group, cx)),
            choices,
        })
    }

    /// What a group gathers by, as the table's column of it is headed.
    fn group_label(&self, group: &GroupSpec, cx: &ViewContext<'_>) -> String {
        let column = self.table.group_column(group);
        cx.names()
            .field(group.name, column.as_ref().and_then(|column| column.label.as_deref()))
    }

    /// Puts the groups' headings over their first rows in `view`, the table drawn of `page`;
    /// `titles` are the related records' titles by key, when the rows are grouped by a belongs-to.
    pub(crate) fn head_groups(
        &self,
        view: &mut TableView,
        page: &Page<M>,
        titles: &HashMap<String, String>,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) where
        M: std::fmt::Debug,
    {
        let Some(group) = self.group(state) else {
            return;
        };
        let Some(column) = self.table.group_column(group) else {
            return;
        };
        let formats = Formats::new(cx.lang);
        let cells = CellContext {
            lang: cx.lang,
            i18n: cx.i18n,
            formats: &formats,
            icons: cx.icons,
            now: cx.now,
            zone: cx.zone,
            seconds: false,
        };
        let footed = self.columns();
        for start in &page.groups {
            let (Some(record), Some(row)) = (page.rows.get(start.at), view.rows.get_mut(start.at)) else {
                continue;
            };
            let mut value = cell::cell(&column, record, &cells).bare();
            if let Some(held) = cell::read(column.read.value(record)).1 {
                if group.by != GroupBy::Value
                    && let Some(moment) = held.as_date_time(cx.zone)
                {
                    value.kind = "text";
                    value.text = formats.date(moment.date());
                }
                if group.relation.is_some() {
                    value.kind = "text";
                    value.placeholder = false;
                    value.text = match titles.get(&held.plain()) {
                        Some(title) => title.clone(),
                        None => cx.i18n.get(cx.lang, "Hidden", &[]),
                    };
                }
            }
            let footers = match &start.totals {
                Some(totals) => view
                    .columns
                    .iter()
                    .filter_map(|header| {
                        let column = footed.iter().find(|column| column.name == header.name.as_str())?;
                        Some(HeadingFooters {
                            column: header.name.clone(),
                            label: header.label.clone(),
                            hidden: header.hidden,
                            visible_from: header.visible_from,
                            footers: totals.of(column, &cells),
                        })
                    })
                    .filter(|of_column| !of_column.footers.is_empty())
                    .collect(),
                None => Vec::new(),
            };
            row.heading = Some(RowHeading {
                label: self.group_label(group, cx),
                value,
                count: start
                    .totals
                    .as_ref()
                    .filter(|_| self.table.counted)
                    .map(|totals| formats.number(to_f64(totals.records), 0)),
                footers,
            });
        }
    }
}
