//! A table's filters as the template draws them: their forms, chips and options.

use super::*;
use crate::kind::{ControlShape, RangeOf};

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
    /// For a morph-to's filter: the models whose resources the user sees, by morph name, each as
    /// its resource is called.
    pub kinds: Vec<(&'static str, String)>,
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
    match &filter.shape {
        FilterShape::Kind(kind) => {
            let filters = cx.filter_context(formats);
            let chosen = match &chosen {
                Some(Chosen::Kind(chosen)) => Some(chosen.as_ref() as &dyn std::any::Any),
                _ => None,
            };
            let control = kind.control(chosen, &filters);
            let chip = chosen.map(|chosen| kind.chip(chosen, &filters)).unwrap_or_default();
            view.prefix = control.prefix;
            view.suffix = control.suffix;
            match control.shape {
                ControlShape::Choices { choices, ticked } => {
                    view.kind = if choices.len() > crate::form::SEARCH_ABOVE {
                        "select"
                    } else {
                        "choice"
                    };
                    let marks = column.map(ColumnSpec::marks).unwrap_or_default();
                    view.options = choices
                        .into_iter()
                        .map(|(value, label)| FilterOption {
                            checked: ticked.contains(&value),
                            icon: marks.icon(&value),
                            color: marks.color(&value),
                            value,
                            label,
                        })
                        .collect();
                    // As many ticked as fit, and how many more; the kind's words for them all.
                    let labels: Vec<&str> = view
                        .options
                        .iter()
                        .filter(|option| option.checked)
                        .map(|option| option.label.as_str())
                        .collect();
                    let (summary, more, _) = chip_summary(&labels, view.chip_values, cx);
                    if more.is_some() {
                        (view.summary, view.more, view.title) = (summary, more, Some(chip));
                    } else {
                        view.summary = chip;
                    }
                }
                ControlShape::YesNo(flag) => {
                    view.kind = "boolean";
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
                    view.summary = chip;
                }
                ControlShape::Range { of, from, to } => {
                    view.input = if of == RangeOf::Date { "date" } else { "number" };
                    view.from = from;
                    view.to = to;
                    view.summary = chip;
                }
                ControlShape::Text(typed) => {
                    view.kind = "text";
                    view.text = typed;
                    view.summary = chip;
                }
            }
        }
        FilterShape::Records => {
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
        FilterShape::Kinds => {
            let picked: &[String] = match &chosen {
                Some(Chosen::Kinds(kinds)) => kinds,
                _ => &[],
            };
            let kinds = relation.map(|relation| relation.kinds.as_slice()).unwrap_or_default();
            view.kind = match kinds.len() > crate::form::SEARCH_ABOVE {
                true => "select",
                false => "choice",
            };
            view.options = kinds
                .iter()
                .map(|(kind, label)| FilterOption {
                    value: (*kind).to_owned(),
                    label: label.clone(),
                    checked: picked.iter().any(|picked| picked == kind),
                    icon: None,
                    color: None,
                })
                .collect();
            let ticked = view.options.iter().filter(|option| option.checked);
            let labels: Vec<&str> = ticked.map(|option| option.label.as_str()).collect();
            (view.summary, view.more, view.title) = chip_summary(&labels, view.chip_values, cx);
        }
        FilterShape::Has => {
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
        FilterShape::AtLeast => {
            view.kind = "count";
            if let Some(Chosen::AtLeast(count)) = chosen {
                view.summary = cx.i18n.get(cx.lang, "At least :count", &[("count", count.to_string())]);
                view.text = count.to_string();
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
