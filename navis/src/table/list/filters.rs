//! A table's filters as the template draws them: their forms, chips and options.

use super::*;

/// A filter, as the toolbar draws it: a chip saying what it is set to, which opens its form.
#[derive(Debug, Serialize)]
pub(crate) struct FilterView {
    pub name: &'static str,
    pub label: String,
    /// `choice`, `boolean`, `range` or `text`; `select` for an enum of more values than fit
    /// as boxes to tick: a select of several, with a search box.
    pub kind: &'static str,
    /// The type of a range's boxes: `date` or `number`.
    pub input: &'static str,
    pub active: bool,
    /// What it is set to, in words: its first values, and how many more.
    pub summary: String,
    /// How many values the summary leaves out, as "+2".
    pub more: Option<String>,
    /// Every value it is set to, when the summary leaves some out.
    pub title: Option<String>,
    /// The values to tick: an enum's, or yes and no.
    pub options: Vec<FilterOption>,
    pub from: String,
    pub to: String,
    pub text: String,
    /// The rest of the table's state, which the filter's form sends along.
    pub keep: Vec<Keep>,
    /// The table without this filter.
    pub clear_url: String,
    /// When its form sends itself, as `hx-trigger`.
    pub trigger: String,
    /// What a range of money's boxes have before and after them: the currency's code.
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    /// A filter by records too many to list: where the select asks for those matching what is
    /// typed, and, without the script, the page to choose one on.
    pub pick: Option<FilterPick>,
    /// How many of the values picked its select of several shows as chips before it counts
    /// the rest, as the chip does.
    pub chip_values: usize,
    /// Where its form is fetched from when it opens, when the list came without the records it
    /// offers.
    pub load_url: Option<String>,
}

/// Where a filter by records finds the records to pick.
#[derive(Debug, Serialize)]
pub(crate) struct FilterPick {
    pub url: String,
    pub choose: String,
}

/// What a relation's filter offers on a page, read from the related resource: present only
/// when the user sees that resource.
#[derive(Debug, Default)]
pub(crate) struct RelationFilter {
    /// Every record a filter by records offers, when they are few; else `None`, and its select
    /// asks for them as the user types.
    pub all: Option<Vec<crate::resource::Offered>>,
    /// The records picked now, with their titles.
    pub picked: Vec<crate::resource::Offered>,
    pub pick: Option<FilterPick>,
    /// Whether the records it offers are left out, to be fetched when its form opens.
    pub later: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct FilterOption {
    pub value: String,
    pub label: String,
    pub checked: bool,
    /// The value's icon as SVG and its colour, from the table's column of the same name.
    pub icon: Option<String>,
    pub color: Option<&'static str>,
}

/// A chip's words for the values a filter is set to: the first `at_most`; how many more, as
/// "+2", apart, so it shows however long the first ones are; and every one of them when some are
/// left out.
fn chip_summary<T: AsRef<str>>(
    labels: &[T],
    at_most: usize,
    cx: &ViewContext<'_>,
) -> (String, Option<String>, Option<String>) {
    let all = labels.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    if labels.len() <= at_most {
        return (all, None, None);
    }
    let shown = labels[..at_most]
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<_>>()
        .join(", ");
    let more = (labels.len() - at_most).to_string();
    let more = cx.i18n.get(cx.lang, "+:count", &[("count", more)]);
    (shown, Some(more), Some(all))
}

pub(super) fn filter_view<M: Model>(
    shape: &Shape<'_, M>,
    filter: &FilterSpec,
    relation: Option<&RelationFilter>,
    state: &ListState,
    cx: &ViewContext<'_>,
    names: &crate::i18n::Names<'_>,
    formats: &Formats,
) -> FilterView {
    let chosen = shape
        .chosen(state)
        .into_iter()
        .find(|(spec, _)| spec.name == filter.name)
        .map(|(_, chosen)| chosen);
    let column = shape.column_of(filter);
    let words = |value: &str| cx.i18n.get(cx.lang, &crate::resource::words(value), &[]);
    let text = |key: &str| cx.i18n.get(cx.lang, key, &[]);
    let mut view = FilterView {
        name: filter.name,
        label: names.field(filter.name, column.and_then(|column| column.label.as_deref())),
        kind: "range",
        input: "number",
        active: chosen.is_some(),
        summary: String::new(),
        more: None,
        title: None,
        options: Vec::new(),
        from: String::new(),
        to: String::new(),
        text: String::new(),
        keep: keeps(state, filter.name),
        clear_url: ListState {
            filters: state
                .filters
                .iter()
                .filter(|(name, _)| name != filter.name)
                .cloned()
                .collect(),
            page: 1,
            ..state.clone()
        }
        .url(cx.here),
        trigger: String::new(),
        prefix: None,
        suffix: None,
        pick: None,
        chip_values: shape.table.chip_values.unwrap_or(cx.panel.chip_values),
        load_url: relation.filter(|relation| relation.later).map(|_| state.url(cx.here)),
    };
    match &filter.kind {
        FilterKind::Records => {
            let picked: &[String] = match &chosen {
                Some(Chosen::Records(keys)) => keys,
                _ => &[],
            };
            let found = relation.map(|relation| relation.picked.as_slice()).unwrap_or_default();
            let option = |record: &crate::resource::Offered| FilterOption {
                value: record.key.clone(),
                label: record.title.clone(),
                checked: picked.contains(&record.key),
                icon: None,
                color: None,
            };
            match relation.and_then(|relation| relation.all.as_ref()) {
                Some(all) => {
                    view.kind = if all.len() > crate::form::SEARCH_ABOVE {
                        "select"
                    } else {
                        "choice"
                    };
                    view.options = all.iter().map(option).collect();
                }
                // Too many to list: the select holds those picked and asks for the rest.
                None => {
                    view.kind = "select";
                    view.options = found.iter().map(option).collect();
                    view.pick = relation
                        .and_then(|relation| relation.pick.as_ref())
                        .map(|pick| FilterPick {
                            url: pick.url.clone(),
                            choose: pick.choose.clone(),
                        });
                }
            }
            // The titles in the order picked; a key the user doesn't see stays out of them.
            let labels: Vec<&str> = picked
                .iter()
                .filter_map(|key| found.iter().find(|record| &record.key == key))
                .map(|record| record.title.as_str())
                .collect();
            (view.summary, view.more, view.title) = chip_summary(&labels, view.chip_values, cx);
        }
        FilterKind::Has => {
            view.kind = "boolean";
            let flag = match chosen {
                Some(Chosen::Flag(flag)) => Some(flag),
                _ => None,
            };
            view.options = [
                ("", "Any", None),
                ("yes", "Some", Some(true)),
                ("no", "None", Some(false)),
            ]
            .into_iter()
            .map(|(value, label, means)| FilterOption {
                value: value.to_owned(),
                label: text(label),
                checked: flag == means,
                icon: None,
                color: None,
            })
            .collect();
            view.summary = flag
                .map(|flag| text(if flag { "Some" } else { "None" }))
                .unwrap_or_default();
        }
        FilterKind::Choice(values) => {
            view.kind = if values.len() > crate::form::SEARCH_ABOVE {
                "select"
            } else {
                "choice"
            };
            let ticked: &[&str] = match &chosen {
                Some(Chosen::Choices(ticked)) => ticked,
                _ => &[],
            };
            let marks = column.map(ColumnSpec::marks).unwrap_or_default();
            view.options = values
                .iter()
                .map(|value| FilterOption {
                    value: (*value).to_owned(),
                    label: words(value),
                    checked: ticked.contains(value),
                    icon: marks.icon(value),
                    color: marks.color(value),
                })
                .collect();
            let labels: Vec<String> = ticked.iter().map(|value| words(value)).collect();
            (view.summary, view.more, view.title) = chip_summary(&labels, view.chip_values, cx);
        }
        FilterKind::Boolean => {
            view.kind = "boolean";
            let flag = match chosen {
                Some(Chosen::Flag(flag)) => Some(flag),
                _ => None,
            };
            view.options = [("", "Any", None), ("yes", "Yes", Some(true)), ("no", "No", Some(false))]
                .into_iter()
                .map(|(value, label, means)| FilterOption {
                    value: value.to_owned(),
                    label: text(label),
                    checked: flag == means,
                    icon: None,
                    color: None,
                })
                .collect();
            view.summary = flag
                .map(|flag| text(if flag { "Yes" } else { "No" }))
                .unwrap_or_default();
        }
        FilterKind::AtLeast => {
            view.kind = "count";
            if let Some(Chosen::AtLeast(count)) = chosen {
                view.summary = cx.i18n.get(cx.lang, "At least :count", &[("count", count.to_string())]);
                view.text = count.to_string();
            }
        }
        FilterKind::Text => {
            view.kind = "text";
            if let Some(Chosen::Text(words)) = chosen {
                view.summary = format!("“{words}”");
                view.text = words;
            }
        }
        FilterKind::Date | FilterKind::Moment | FilterKind::Number { .. } => {
            let dates = !matches!(filter.kind, FilterKind::Number { .. });
            view.input = if dates { "date" } else { "number" };
            if let Some(Show::Money { currency, .. }) = column.map(|column| &column.show) {
                let (before, after) = formats.currency_affixes(currency.code());
                view.prefix = Some(before).filter(|text| !text.is_empty());
                view.suffix = Some(after).filter(|text| !text.is_empty());
            }
            if let Some(Chosen::Range { from, to }) = chosen {
                let money = column.and_then(|column| match &column.show {
                    Show::Money { currency, .. } => Some(currency.code()),
                    _ => None,
                });
                let shown = |end: &str| {
                    if dates {
                        end.parse().map_or_else(|_| end.to_owned(), |date| formats.date(date))
                    } else {
                        let number: f64 = end.replace(',', ".").parse().unwrap_or_default();
                        money.map_or_else(
                            || formats.number_between(number, 0, 2),
                            |currency| formats.money(number, currency),
                        )
                    }
                };
                view.summary = match (&from, &to) {
                    (Some(from), Some(to)) if from == to => shown(from),
                    (Some(from), Some(to)) => format!("{} – {}", shown(from), shown(to)),
                    (Some(from), None) => cx.i18n.get(cx.lang, "From :value", &[("value", shown(from))]),
                    (None, Some(to)) => cx.i18n.get(cx.lang, "Up to :value", &[("value", shown(to))]),
                    (None, None) => String::new(),
                };
                view.from = from.unwrap_or_default();
                view.to = to.unwrap_or_default();
            }
        }
    }
    // Values to tick apply at once; a single box to type in once typing pauses. A range's two
    // boxes apply together, when the user is done: Enter, its Apply button or, with the
    // script, leaving its form; so do the values picked in a select with search.
    view.trigger = if matches!(view.kind, "choice" | "boolean") {
        "change, submit".to_owned()
    } else if matches!(view.kind, "range" | "select") {
        "submit".to_owned()
    } else {
        format!(
            "{}, {}, submit",
            super::typing(filter.debounce.unwrap_or(cx.debounce)),
            super::COMMITTED
        )
    };
    view
}
