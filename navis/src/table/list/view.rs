//! A table's page as the template draws it: headers, rows, row actions, titles and pagination.

use super::*;

/// A column's heading.
#[derive(Debug, Serialize)]
pub(crate) struct Header {
    pub name: String,
    pub label: String,
    pub align: &'static str,
    /// The address that sorts by this column, or changes its direction, or stops sorting.
    pub sort_url: Option<String>,
    /// `asc` or `desc` when the table is sorted by this column.
    pub sorted: Option<&'static str>,
    /// The user hid the column; its cells are sent all the same, to show it again at once.
    pub hidden: bool,
    /// The narrowest window the column is shown in: `sm`, `md`, `lg`, `xl` or `2xl`.
    pub visible_from: Option<&'static str>,
    /// The heading's width, least and most width, as CSS.
    pub style: Option<String>,
    /// The cells' widest value, as CSS.
    pub cell_style: Option<String>,
    /// The column keeps to its values' width, leaving the room to spare to the text columns.
    pub shrink: bool,
    /// A long value goes on over more lines.
    pub wrap: bool,
    /// The column names the row: on a phone its value heads the row's card.
    pub heads: bool,
}

/// Whether a column shows words, which take the room a table has to spare.
fn shows_text<M>(column: &ColumnSpec<M>, kind: Option<Kind>) -> bool {
    if let Some(many) = &column.many {
        return matches!(many.shows, Many::Titles(_));
    }
    let plain = column.kind.is_none() || column.is_code();
    if column.leads_to_one() {
        return plain;
    }
    plain && column.choices.is_none() && matches!(kind, None | Some(Kind::Text | Kind::Other))
}

/// The CSS of the headings and cells of `columns` for their widths: a share of the room to
/// spare becomes a share of the table when any column names one; a column of text takes one
/// by default, and the others keep to their values.
fn widths<M>(
    columns: &[&ColumnSpec<M>],
    kind: impl Fn(&ColumnSpec<M>) -> Option<Kind>,
) -> Vec<(Option<String>, Option<String>, bool)> {
    let text: Vec<bool> = columns.iter().map(|column| shows_text(column, kind(column))).collect();
    let share = |at: usize| match columns[at].width {
        Some(Width::Fr(share)) => u32::from(share),
        None if text[at] => 1,
        _ => 0,
    };
    let any_share = columns.iter().any(|column| matches!(column.width, Some(Width::Fr(_))));
    let shares: u32 = (0..columns.len()).map(share).sum();
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let mut style = Vec::new();
            let width = match column.width {
                Some(width) => width.css(super::COLUMN_WIDTHS),
                None => None,
            };
            if let Some(width) = width {
                style.push(format!("--nv-col-width: {width}"));
            } else if any_share && share(at) > 0 {
                let percent = f64::from(share(at)) * 100.0 / f64::from(shares.max(1));
                style.push(format!("--nv-col-width: {percent:.2}%"));
            }
            if let Some(least) = column.min_width.and_then(|width| width.css(super::COLUMN_WIDTHS)) {
                style.push(format!("--nv-col-min: {least}"));
            }
            let cap = column
                .max_width
                .or(column.width.filter(|width| fixed_width(*width)))
                .and_then(|width| width.css(super::COLUMN_WIDTHS));
            if let Some(cap) = &cap {
                style.push(format!("--nv-col-max: {cap}"));
            }
            let shrink = column.width.is_none() && !text[at];
            let style = (!style.is_empty()).then(|| style.join("; "));
            // A date or a number cut short says something else, so it shows whole.
            let whole = shrink && kind(column).is_some_and(|kind| !matches!(kind, Kind::Text | Kind::Other));
            let cap = cap.or_else(|| whole.then(|| "none".to_owned()));
            (style, cap.map(|cap| format!("--nv-col-cap: {cap}")), shrink)
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub(crate) struct Row {
    pub key: String,
    /// The address of the record's form.
    pub edit_url: String,
    /// The address of the record's own page, when the user may open it.
    pub view_url: Option<String>,
    /// What the record is called.
    pub title: String,
    pub cells: Vec<Cell>,
    /// Whether the user may change this record.
    pub editable: bool,
    /// Why they may not, when the policy says: the edit button shows disabled, with it.
    pub edit_refused: Option<String>,
    /// The actions the user may run on this record, besides editing it: the resource's own and
    /// delete.
    pub actions: Vec<ActionButton>,
    /// Whether a bulk action may run on this record, or it may be downloaded, so it has a box to
    /// select it.
    pub selectable: bool,
    /// Why none may, when the refusal says: the box shows disabled, with it.
    pub select_refused: Option<String>,
    /// Where a click on the row leads, when not to its form.
    pub url: Option<String>,
    /// The heading of the group that starts with it.
    pub heading: Option<RowHeading>,
    /// What moves it among the others, where users give the rows their order.
    pub moves: Option<RowMove>,
}

/// What moves a row to another place in its list.
#[derive(Debug, Serialize)]
pub(crate) struct RowMove {
    /// Where the move is sent.
    pub url: String,
    /// Whether there is a row above and below it, on this page or another.
    pub up: bool,
    pub down: bool,
    /// Why the user may not move it, when the policy says: the buttons show disabled, with it.
    pub refused: Option<String>,
}

/// Where the rows of a list that may be moved are in it.
#[derive(Debug, Serialize)]
pub(crate) struct Moves {
    /// The place of the page's first row, counted from one.
    pub first: u64,
    /// How many rows the list has, when the table counts them.
    pub total: Option<u64>,
}

/// What the user may do with a row.
#[derive(Clone, Debug)]
pub(crate) struct RowRights {
    /// What the record is called.
    pub title: String,
    pub edit: bool,
    pub edit_refused: Option<String>,
    /// The record has its own page the user may open.
    pub view: bool,
    pub actions: Vec<ActionButton>,
    pub selectable: bool,
    pub select_refused: Option<String>,
}

/// An action's button, in a row's actions or in the bar of the selected rows.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ActionButton {
    /// Where the action is sent.
    pub url: String,
    pub label: String,
    pub icon: Option<crate::Icon>,
    /// The palette colour of its button.
    pub color: &'static str,
    /// The question asked before it runs, when it asks one and has no form: the form asks it
    /// itself.
    pub confirm: Option<String>,
    /// What running it does, said under the question.
    pub explain: Option<String>,
    /// It asks for something first, in a form of its own.
    pub asks: bool,
    /// That form is a page of its own: the button leaves the page it is on.
    pub leaves: bool,
    /// `inline` or `menu` when the action says where a row shows it.
    pub shown: Option<&'static str>,
    /// It is the built-in delete, the last of a row's actions.
    pub delete: bool,
    /// Why the user may not run it, when the refusal says: the button shows disabled, with it.
    pub refused: Option<String>,
}

/// A hidden field that keeps a part of the table's state when a form is sent.
#[derive(Debug, Serialize)]
pub(crate) struct Keep {
    pub name: String,
    pub value: String,
}

/// The fields a form of the table keeps for the state it doesn't change itself: the tab, the search,
/// the filters, the group, the sort and the page size, all but `own`. A form starts again on the first page.
pub(super) fn keeps(state: &ListState, own: &str) -> Vec<Keep> {
    let mut pairs = state.parts();
    pairs.retain(|(name, _)| *name != own);
    // A form that clears the last of it, such as a filter with nothing ticked, sends nothing else.
    if pairs.is_empty() && state.written_out {
        pairs.push(("page", "1".to_owned()));
    }
    pairs
        .into_iter()
        .map(|(name, value)| Keep {
            name: name.to_owned(),
            value,
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub(crate) struct Empty {
    pub heading: String,
    pub description: String,
    /// Nothing matched a search or the filters, as opposed to there being no rows at all.
    pub searching: bool,
    /// The buttons that clear what found nothing: the search, the filters, or each of them.
    pub clears: Vec<Clear>,
    /// There are no rows at all, so the first one may be offered.
    pub first: bool,
}

/// A button that clears the search or the filters.
#[derive(Debug, Serialize)]
pub(crate) struct Clear {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PageLink {
    pub number: u64,
    pub url: String,
    pub current: bool,
    /// A gap ("…") instead of a page.
    pub gap: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Choice {
    pub value: String,
    pub label: String,
    /// The value's icon as SVG and its colour, borrowed from the table's column of the same
    /// name, for a select with search to draw.
    pub icon: Option<String>,
    pub color: Option<&'static str>,
    /// For a picker's record: its key, when the user may change it from the picker.
    pub edit: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Pagination {
    /// How many records the list holds, when the table counts them.
    pub total: Option<u64>,
    pub overview: String,
    pub page_options: Vec<u64>,
    pub per_page_choices: Vec<Choice>,
    pub per_page_value: String,
    pub first_url: Option<String>,
    pub previous_url: Option<String>,
    pub next_url: Option<String>,
    pub last_url: Option<String>,
    pub pages: Vec<PageLink>,
    pub scroll_to_top: bool,
}

/// A table, as the list template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct TableView {
    pub columns: Vec<Header>,
    /// The tabs over the list, when it has any.
    pub tabs: Vec<TabLink>,
    /// What the rows may be grouped by, when by anything.
    pub grouping: Option<Grouping>,
    /// The headings over groups of columns.
    pub groups: Option<Vec<GroupCell>>,
    pub manager: Option<Manager>,
    pub rows: Vec<Row>,
    /// What stands under each column, in their order, when the table has footers and rows.
    pub footers: Vec<Vec<FooterView>>,
    pub searchable: bool,
    pub search: String,
    /// When the search box searches by itself, as `hx-trigger`; without it only Enter, which
    /// sends the search form, searches.
    pub search_trigger: Option<String>,
    /// The state the search form keeps: the sort and the page size.
    pub keep: Vec<Keep>,
    /// The state the page size form keeps: the search and the sort.
    pub per_page_keep: Vec<Keep>,
    /// The filters, set or not.
    pub filters: Vec<FilterView>,
    /// The table without its filters, when some are set.
    pub clear_filters_url: Option<String>,
    /// The table as it is shown now, to come back to after an action.
    pub here_url: String,
    /// The state the list opens with next time, as an address writes it: none where it opens so by
    /// itself or doesn't remember.
    #[serde(skip)]
    pub left_at: Option<String>,
    /// Where the table as it is shown downloads as CSV, when it may.
    pub export_url: Option<String>,
    /// Where the selected rows download as CSV, when they may.
    pub export_selected_url: Option<String>,
    /// Every record the list matches, beside the rows selected on this page.
    pub matching: Option<Matching>,
    /// Whether any row shown may be selected for a bulk action or a download.
    pub selectable: bool,
    /// Whether the rows have boxes: some may be selected, or say why not.
    pub boxes: bool,
    /// The bulk actions the user may run on some of the rows shown.
    pub bulk_actions: Vec<ActionButton>,
    /// Whether the user may change or run an action on any of the rows shown, so the rows have
    /// buttons.
    pub has_actions: bool,
    /// Whether any row has actions in its menu: an older copy of the list's template keeps the
    /// menu's place by it.
    pub row_menu: bool,
    /// Whether any row has a menu, with view and edit in it or not, so the others keep its place.
    pub any_menu: bool,
    /// Where the rows' actions show: `menu`, `inline` or `first` (the first `first_inline` of
    /// them); none for the panel's own rule.
    pub row_actions: Option<&'static str>,
    pub first_inline: u8,
    /// The rows' action buttons show their labels beside their icons.
    pub labelled: bool,
    /// The row's buttons show their labels without their icons.
    pub label_only: bool,
    pub empty: Option<Empty>,
    pub pagination: Option<Pagination>,
    /// Where the rows are in the list, when the user may move any of them.
    pub moves: Option<Moves>,
    /// The controls of the columns edited in their cells, one for each, which the script puts in
    /// the cell the user opens.
    pub controls: Vec<crate::form::FieldView>,
}

/// Where a table is and how to talk about it.
pub(crate) struct ViewContext<'a> {
    pub lang: &'a str,
    pub i18n: &'a I18n,
    pub now: Timestamp,
    pub zone: &'a TimeZone,
    /// The table's own address, such as `/admin/products`: its records' forms and actions are
    /// under it.
    pub url: &'a str,
    /// Where the table's search, sorting, filters and pages lead: its own address, or that of
    /// a related list of its records.
    pub here: &'a str,
    /// The resource's plural label, for the empty state.
    pub plural: &'a str,
    /// What the user chose in the column manager.
    pub columns: &'a Choices,
    /// The panel's pause in typing before a box that works as the user types sends it.
    pub debounce: std::time::Duration,
    /// The panel, whose resources a relation's column reads the related records from.
    pub panel: &'a crate::panel::Settings,
    /// The addresses of the resources the user may see.
    pub visible: &'a [String],
    /// The table's plain address opens a view the user saved, so the plain table has to say it is.
    pub opens_with_view: bool,
}

impl ViewContext<'_> {
    /// What a filter's kind knows, writing values with `formats`.
    pub(crate) const fn filter_context<'a>(&'a self, formats: &'a Formats) -> crate::kind::FilterContext<'a> {
        crate::kind::FilterContext {
            lang: self.lang,
            i18n: self.i18n,
            formats,
            zone: self.zone,
            now: self.now,
        }
    }

    /// What a cell's kind knows, writing values with `formats`.
    pub(super) const fn cell_context<'a>(&'a self, formats: &'a Formats) -> CellContext<'a> {
        CellContext {
            lang: self.lang,
            i18n: self.i18n,
            formats,
            now: self.now,
            zone: self.zone,
            seconds: false,
            choices: false,
        }
    }

    /// What the application calls columns and values in the reader's language.
    pub(crate) const fn names(&self) -> Names<'_> {
        Names {
            i18n: self.i18n,
            lang: self.lang,
        }
    }
}

/// What the columns of relations show on a page: the related records of each, and the
/// to-many columns' values, by row, each by the column's name.
pub(crate) struct PageRelated<'a> {
    pub titles: HashMap<String, ColumnTitles<'a>>,
    pub many: HashMap<String, Vec<ManyCell>>,
    /// What the relations' filters offer, by the filter's name.
    pub filters: HashMap<&'static str, RelationFilter>,
}

impl TableView {
    /// The table with where the browser loads its pictures from, which their disks say.
    pub(crate) async fn with_pictures(mut self) -> Self {
        for cell in self.rows.iter_mut().flat_map(|row| &mut row.cells) {
            cell.find_picture().await;
        }
        self
    }
}

/// The view of `page`; `rights` says for each of its rows what the user may do with it,
/// `bulk_actions` what they may do with the selected rows, and `related` what the columns of
/// relations show, by the column's name.
pub(crate) fn view<M: TableRow + std::fmt::Debug>(
    shape: &Shape<'_, M>,
    page: &Page<M>,
    rights: &[RowRights],
    bulk_actions: &[ActionButton],
    related: &PageRelated<'_>,
    state: &ListState,
    cx: &ViewContext<'_>,
) -> TableView {
    let text = |key: &str| cx.i18n.get(cx.lang, key, &[]);
    let formats = Formats::new(cx.lang);
    let cells = cx.cell_context(&formats);
    let names = cx.names();
    let arranged = Arranged::new(shape.table, shape.columns(), cx.columns);
    let columns = arranged.columns();
    // The state as shown: the page may have been pulled back to the last one.
    let state = &state.with_page(page.number);
    let (sorted_by, direction) = shape.order(state);
    let sorted_by_request = state.sort.as_ref().is_some_and(|(name, _)| name == sorted_by);

    let sorted_only_by = shape.sorted_only_by(state);
    let sorts = |column: &ColumnSpec<M>| sorted_only_by.is_none_or(|name| column.name == name);

    let mut headers: Vec<Header> = columns
        .iter()
        .map(|column| {
            let sorted = (sorted_by_request && column.name == sorted_by && sorts(column)).then_some(direction);
            // Sorting goes up, then down, then back to the table's own order.
            let next = match sorted {
                None => Some((column.name.to_string(), Direction::Ascending)),
                Some(Direction::Ascending) => Some((column.name.to_string(), Direction::Descending)),
                Some(Direction::Descending) => None,
            };
            Header {
                name: column.name.to_string(),
                label: names.field(&column.name, column.label.as_deref()),
                align: cell::align_of(column, shape.kind(column)).as_str(),
                visible_from: column.visible_from.and_then(Screen::as_str),
                sort_url: (shape.is_sorted(column) && sorts(column)).then(|| {
                    ListState {
                        sort: next,
                        page: 1,
                        ..state.clone()
                    }
                    .url(cx.here)
                }),
                sorted: sorted.map(|direction| {
                    if direction == Direction::Ascending {
                        "asc"
                    } else {
                        "desc"
                    }
                }),
                hidden: arranged.hides(column),
                style: None,
                cell_style: None,
                shrink: false,
                wrap: column.wrap,
                heads: false,
            }
        })
        .collect();
    for (header, (style, cell_style, shrink)) in headers.iter_mut().zip(widths(&columns, |column| shape.kind(column))) {
        header.style = style;
        header.cell_style = cell_style;
        header.shrink = shrink;
    }
    // The first column of words: pictures name nothing, and a badge is too short to stand for
    // the row on a phone. Else the first that isn't a picture.
    let heads = columns
        .iter()
        .position(|column| !column.is_image() && !column.is_badge())
        .or_else(|| columns.iter().position(|column| !column.is_image()))
        .unwrap_or(0);
    if let Some(header) = headers.get_mut(heads) {
        header.heads = true;
    }

    let rows: Vec<Row> = page
        .rows
        .iter()
        .zip(rights)
        .enumerate()
        .map(|(at, (model, rights))| Row {
            title: rights.title.clone(),
            edit_url: format!("{}/{}/edit", cx.url, encode_segment(&key_of(model))),
            view_url: rights.view.then(|| view_url(cx.url, &key_of(model))).flatten(),
            key: key_of(model),
            cells: columns
                .iter()
                .map(|column| {
                    let mut cell = match (
                        related.titles.get(column.name.as_ref()),
                        related.many.get(column.name.as_ref()),
                    ) {
                        (titles, Some(values)) => to_many(column, model, values.get(at), titles, &cells, cx),
                        (Some(titles), None) => titled(column, model, titles, &cells, cx),
                        (None, None) => cell::cell(column, model, &cells),
                    };
                    cell.name_picture(&rights.title);
                    cell
                })
                .collect(),
            editable: rights.edit,
            edit_refused: rights.edit_refused.clone(),
            actions: rights.actions.clone(),
            selectable: rights.selectable,
            select_refused: rights.select_refused.clone(),
            url: text_of(&shape.table.row_url, model).and_then(crate::url::link_address),
            heading: None,
            moves: None,
        })
        .collect();

    // A computed column's kind shows only in its values, and so does the kind of what a
    // relation's column shows: its heading sits where they do.
    for (at, (header, column)) in headers.iter_mut().zip(&columns).enumerate() {
        if column.is_computed() || column.leads_to_one() || column.many.is_some() {
            let value = rows.iter().map(|row| &row.cells[at]).find(|cell| !cell.placeholder);
            if let Some(cell) = value {
                header.align = cell.align;
            }
        }
    }

    let searching = !state.search.is_empty();
    let filtered = !state.filters.is_empty();
    let clear_filters_url = ListState {
        filters: Vec::new(),
        page: 1,
        ..state.clone()
    }
    .url(cx.here);
    let clear_search_url = ListState {
        search: String::new(),
        page: 1,
        ..state.clone()
    }
    .url(cx.here);
    let empty = rows.is_empty().then(|| {
        let clear_search = || Clear {
            label: text("Clear search"),
            url: clear_search_url.clone(),
        };
        let clear_filters = || Clear {
            label: text("Clear filters"),
            url: clear_filters_url.clone(),
        };
        let search = [("search", state.search.clone())];
        // The words say what found nothing, and each way out clears one cause.
        match (searching, filtered) {
            (true, true) => Empty {
                heading: cx
                    .i18n
                    .get(cx.lang, "Nothing matches “:search” with these filters", &search),
                description: text("Try other words or values, or clear the search or the filters."),
                searching: true,
                clears: vec![clear_search(), clear_filters()],
                first: false,
            },
            (true, false) => Empty {
                heading: cx.i18n.get(cx.lang, "Nothing matches “:search”", &search),
                description: text("Try other words, or clear the search."),
                searching: true,
                clears: vec![clear_search()],
                first: false,
            },
            (false, true) => Empty {
                heading: text("Nothing matches these filters"),
                description: text("Try other values, or clear the filters."),
                searching: true,
                clears: vec![clear_filters()],
                first: false,
            },
            (false, false) if let Some(tab) = state.tab.as_deref().and_then(|slug| shape.table.tab(slug)) => Empty {
                heading: cx.i18n.get(cx.lang, "Nothing in “:tab”", &[("tab", text(&tab.label))]),
                description: text("Records show here once they fit this tab."),
                searching: false,
                clears: Vec::new(),
                first: false,
            },
            (false, false) => {
                let (heading, description) = match &shape.table.empty_state {
                    Some((heading, description)) => (text(heading), text(description)),
                    None => {
                        let model = [("model", cx.plural.to_lowercase())];
                        (
                            cx.i18n.get(cx.lang, "No :model yet", &model),
                            text("Records appear here as soon as they are created."),
                        )
                    }
                };
                Empty {
                    heading,
                    description,
                    searching: false,
                    clears: Vec::new(),
                    first: true,
                }
            }
        }
    });
    let filters = shape
        .filters()
        .filter_map(|filter| {
            // A relation's filter only for those who see its related resource.
            let relation = related.filters.get(filter.name);
            if filter.relation.is_some() && relation.is_none() {
                return None;
            }
            Some(filter_view(shape, filter, relation, state, cx, &names, &formats))
        })
        .collect();

    let content = shape.table.action_content.unwrap_or(cx.panel.action_content);
    TableView {
        columns: headers,
        tabs: Vec::new(),
        grouping: None,
        groups: arranged.group_row(&names),
        footers: match &page.totals {
            Some(totals) if !rows.is_empty() => columns.iter().map(|column| totals.of(column, &cells)).collect(),
            _ => Vec::new(),
        },
        manager: arranged.manager(&names),
        searchable: columns.iter().any(|column| shape.is_searched(column)),
        search: state.search.clone(),
        search_trigger: shape
            .table
            .search_on
            .search(shape.table.search_debounce.unwrap_or(cx.debounce)),
        keep: keeps(state, "search"),
        per_page_keep: keeps(state, "per_page"),
        filters,
        clear_filters_url: filtered.then_some(clear_filters_url),
        here_url: state.url(cx.here),
        left_at: shape.left_at(state, cx),
        export_url: shape.table.export.then(|| {
            ListState {
                page: 1,
                per_page: None,
                ..state.clone()
            }
            .url(&format!("{}/export", cx.url))
        }),
        export_selected_url: None,
        matching: None,
        selectable: rights.iter().any(|rights| rights.selectable),
        boxes: rights
            .iter()
            .any(|rights| rights.selectable || rights.select_refused.is_some()),
        bulk_actions: bulk_actions.to_vec(),
        has_actions: rights
            .iter()
            .any(|rights| rights.edit || rights.edit_refused.is_some() || rights.view || !rights.actions.is_empty()),
        row_menu: false,
        any_menu: false,
        row_actions: match shape.table.row_actions.or(cx.panel.row_actions) {
            None => None,
            Some(RowActions::Menu) => Some("menu"),
            Some(RowActions::Inline) => Some("inline"),
            Some(RowActions::FirstInline(_)) => Some("first"),
        },
        first_inline: match shape.table.row_actions.or(cx.panel.row_actions) {
            Some(RowActions::FirstInline(first)) => first,
            _ => 0,
        },
        labelled: content != ButtonContent::Icon,
        label_only: content == ButtonContent::Label,
        empty,
        moves: None,
        controls: Vec::new(),
        pagination: (!rows.is_empty() || page.number > 1).then(|| pagination(shape.table, page, state, cx, &formats)),
        rows,
    }
}

/// The address of the record with this key's own page, in the table at `table`; none for a
/// key that is a word of the table's own pages, whose page the record can't have.
pub(crate) fn view_url(table: &str, key: &str) -> Option<String> {
    (!matches!(key, "create" | "export")).then(|| format!("{table}/{}", encode_segment(key)))
}

/// Where a related record's title leads: its own page when the user may open it, else its
/// form when they may change it.
pub(crate) fn record_url(table: &str, record: &Titled) -> Option<String> {
    if record.view
        && let Some(url) = view_url(table, &record.key)
    {
        return Some(url);
    }
    record
        .edit
        .then(|| format!("{table}/{}/edit", encode_segment(&record.key)))
}

/// The cell of a relation's column: the related record's title or shown value, leading to its
/// form when the user may change it, or "Hidden" when the user doesn't see it.
fn titled<M: std::fmt::Debug>(
    column: &ColumnSpec<M>,
    model: &M,
    titles: &ColumnTitles<'_>,
    cells: &CellContext<'_>,
    cx: &ViewContext<'_>,
) -> Cell {
    let mut cell = cell::cell(column, model, cells);
    let Some(value) = cell::read(column.read.value(model)).1 else {
        return cell;
    };
    let mut kind_label = None;
    let found = match titles {
        ColumnTitles::Hidden => None,
        ColumnTitles::Shown { records, link, look } => {
            records.get(&value.plain()).map(|record| (record, link, look.as_ref()))
        }
        ColumnTitles::Kinds(kinds) => {
            let kind = column.morph.as_ref().and_then(|morph| morph.kind(model));
            kind.and_then(|kind| kinds.get(kind.as_str())).and_then(|kind| {
                kind_label = Some(kind.label.as_str());
                kind.records
                    .get(&value.plain())
                    .map(|record| (record, &kind.link, None))
            })
        }
    };
    let Some((record, link, look)) = found else {
        cell.text = cx.i18n.get(cx.lang, "Hidden", &[]);
        cell.placeholder = true;
        cell.empty = false;
        cell.copy = None;
        return cell;
    };
    let shown = column.relation.as_ref().and_then(|relation| relation.show);
    match (shown.and_then(|show| record.values.get(show)), look) {
        (Some(value), Some(look)) => {
            let url = cell.url.take();
            cell = cell::related(column, column.look().over(*look), value.clone(), model, cells);
            cell.url = url;
            cell.name_picture(&record.title);
        }
        _ => {
            let title = record.titled_as(kind_label);
            cell.show_text(cell::limited(title.clone(), column.limit));
            if cell.copy.is_some() {
                cell.copy = Some(title);
            }
        }
    }
    if cell.url.is_none() && !cell.placeholder {
        cell.url = record_url(link, record);
    }
    cell
}

/// The cell of a to-many column: a count or another value, or the related records' titles,
/// a few of them and how many more, with the rest named where the pointer rests. "Hidden" when
/// the user doesn't see the related resource.
fn to_many<M>(
    column: &ColumnSpec<M>,
    model: &M,
    value: Option<&ManyCell>,
    titles: Option<&ColumnTitles<'_>>,
    cells: &CellContext<'_>,
    cx: &ViewContext<'_>,
) -> Cell {
    let hidden = || {
        let mut cell = cell::related(column, column.look(), db::Value::Text(None), model, cells);
        cell.text = cx.i18n.get(cx.lang, "Hidden", &[]);
        cell.empty = false;
        cell
    };
    match value {
        None => hidden(),
        Some(ManyCell::Value(value)) => cell::related(column, column.look(), value.clone(), model, cells),
        Some(ManyCell::Titles { keys, total }) => {
            let Some(ColumnTitles::Shown { records, link, .. }) = titles else {
                return hidden();
            };
            let found: Vec<&Titled> = keys
                .iter()
                .filter_map(|key| records.get(&ManyCell::plain(key)))
                .collect();
            let names: Vec<&str> = found.iter().map(|record| record.title.as_str()).collect();
            let mut cell = cell::related(column, column.look(), db::Value::Text(None), model, cells);
            cell.items = found
                .iter()
                .map(|record| cell::CellItem {
                    title: record.title.clone(),
                    url: record_url(link, record),
                })
                .collect();
            let most = match column.many.as_ref().map(|many| many.shows) {
                Some(super::Many::Titles(most)) => usize::from(most),
                _ => names.len(),
            };
            if names.is_empty() {
                return cell;
            }
            let shown = names.len().min(most);
            let text = names[..shown].join(", ");
            let more = usize::try_from(*total).unwrap_or(usize::MAX).saturating_sub(shown);
            if more > 0 {
                cell.more = Some(cx.i18n.get(cx.lang, "+:count", &[("count", more.to_string())]));
                // Every name, so a shown name its column cuts short can be read too.
                let mut all = names.join(", ");
                let unread = usize::try_from(*total)
                    .unwrap_or(usize::MAX)
                    .saturating_sub(names.len());
                let expandable = column.many.as_ref().is_some_and(|many| many.expandable) && cell.url.is_none();
                if expandable {
                    if unread > 0 {
                        let rest = cx
                            .i18n
                            .get(cx.lang, "and :count more", &[("count", unread.to_string())]);
                        all = format!("{all} {rest}");
                    }
                    cell.all = Some(all);
                } else {
                    if unread > 0 {
                        all.push_str(", …");
                    }
                    cell.tooltip = Some(all);
                }
            }
            cell.text = text;
            cell.placeholder = false;
            cell.empty = false;
            cell
        }
    }
}

fn pagination<M: TableRow>(
    table: &TableSpec<M>,
    page: &Page<M>,
    state: &ListState,
    cx: &ViewContext<'_>,
    formats: &Formats,
) -> Pagination {
    let url = |number: u64| state.with_page(number).url(cx.here);
    let (i18n, lang) = (cx.i18n, cx.lang);
    let number = |value: u64| formats.number(to_f64(value), 0);
    let first = (page.number - 1).saturating_mul(page.per_page).saturating_add(1);
    let last = first.saturating_add(page.rows.len() as u64).saturating_sub(1);
    let range = [("first", number(first)), ("last", number(last))];
    let last_page = page.total.map(|total| total.div_ceil(page.per_page).max(1));
    let (sizes, _) = page_sizes(table, cx.panel);
    let extreme = table.extreme_links.unwrap_or(cx.panel.extreme_page_links);

    let overview = match page.total {
        Some(total) => {
            let mut args = range.to_vec();
            args.push(("total", number(total)));
            i18n.get(lang, "Showing :first to :last of :total results", &args)
        }
        None => i18n.get(lang, "Showing :first to :last", &range),
    };
    Pagination {
        total: page.total,
        overview,
        per_page_choices: sizes
            .iter()
            .map(|size| Choice {
                value: size_text(*size),
                label: if *size == ALL_ROWS {
                    i18n.get(lang, "All", &[])
                } else {
                    formats.number(to_f64(*size), 0)
                },
                icon: None,
                color: None,
                edit: None,
            })
            .collect(),
        page_options: sizes,
        per_page_value: size_text(page.per_page),
        first_url: (extreme && page.number > 1).then(|| url(1)),
        previous_url: (page.number > 1).then(|| url(page.number - 1)),
        next_url: page.has_more.then(|| url(page.number.saturating_add(1))),
        last_url: last_page.filter(|last| extreme && page.number < *last).map(url),
        pages: last_page.map_or_else(Vec::new, |last_page| {
            page_window(page.number, last_page)
                .into_iter()
                .map(|slot| match slot {
                    Some(number) => PageLink {
                        number,
                        url: url(number),
                        current: number == page.number,
                        gap: false,
                    },
                    None => PageLink {
                        number: 0,
                        url: String::new(),
                        current: false,
                        gap: true,
                    },
                })
                .collect()
        }),
        scroll_to_top: false,
    }
}

/// Counts shown to people fit a float exactly far beyond any table's size.
#[allow(clippy::cast_precision_loss)]
pub(super) fn to_f64(value: u64) -> f64 {
    value as f64
}

/// The page numbers to offer: the first, the last, and two each side of the current one, with
/// `None` where pages are left out. Up to seven pages are all shown.
fn page_window(current: u64, last: u64) -> Vec<Option<u64>> {
    if last <= 7 {
        return (1..=last).map(Some).collect();
    }
    let from = current.saturating_sub(2).max(2);
    let to = current.saturating_add(2).min(last - 1);
    let mut pages = vec![Some(1)];
    if from > 2 {
        pages.push(None);
    }
    pages.extend((from..=to).map(Some));
    if to < last - 1 {
        pages.push(None);
    }
    pages.push(Some(last));
    pages
}

/// Splits each row's actions of a table, as JSON, between buttons beside edit (`inline`) and
/// the row's menu (`menu`), as the table and each action say; delete is always the last of
/// either. `any_menu` says whether any row has a menu, `row_edit` whether any row may be edited.
///
/// Without a placement, or with `RowActions::Menu`, view and edit are the first items of the
/// menu too (`opens_in_menu`), so a row is its data and one "⋯". A table whose rows offer one
/// thing only shows it as a button: a menu of one item would only be in the way.
///
/// An action keeps its place across the rows: `FirstInline(n)` counts the table's actions, not
/// the row's, and each row's `slots` hold one entry per button any row shows beside edit, the
/// row's own action or, when the row doesn't offer it, that action marked `empty`, so the
/// buttons of every row line up.
pub(crate) fn place_row_actions(table: &mut serde_json::Value) {
    let mode = table["row_actions"].as_str().map(str::to_owned);
    let first = usize::try_from(table["first_inline"].as_u64().unwrap_or(0)).unwrap_or(0);
    let is_delete = |action: &serde_json::Value| action["delete"].as_bool().unwrap_or(false);
    let rows: Vec<serde_json::Value> = table["rows"].as_array().cloned().unwrap_or_default();
    let any_edit = rows
        .iter()
        .any(|row| row["editable"].as_bool().unwrap_or(false) || row["edit_refused"].is_string());
    let any_view = rows.iter().any(|row| row["view_url"].is_string());
    // Every action of the page's rows once, in the order the rows have them, delete last.
    let mut order: Vec<serde_json::Value> = Vec::new();
    for row in &rows {
        let mut after: Option<usize> = None;
        for action in row["actions"].as_array().into_iter().flatten() {
            match order.iter().position(|known| known["url"] == action["url"]) {
                Some(at) => after = Some(at),
                None => {
                    let at = after.map_or(0, |at| at + 1);
                    order.insert(at, action.clone());
                    after = Some(at);
                }
            }
        }
    }
    order.sort_by_key(|action| is_delete(action));
    let alone = usize::from(any_view) + usize::from(any_edit) + order.len() == 1;
    let opens_in_menu = matches!(mode.as_deref(), None | Some("menu")) && !alone;
    let mut free_seen = 0;
    let beside: Vec<bool> = order
        .iter()
        .map(|action| match action["shown"].as_str() {
            Some("inline") => true,
            Some(_) => false,
            None => {
                free_seen += 1;
                match mode.as_deref() {
                    Some("inline") => true,
                    Some("menu") => false,
                    Some(_) => free_seen <= first,
                    None => alone && !action["icon"].is_null(),
                }
            }
        })
        .collect();
    let (mut any_menu, mut any_actions) = (false, false);
    for row in table["rows"].as_array_mut().into_iter().flatten() {
        let actions = row["actions"].as_array().cloned().unwrap_or_default();
        let (mut inline, mut menu, mut slots) = (Vec::new(), Vec::new(), Vec::new());
        for (action, beside) in order.iter().zip(&beside) {
            let own = actions.iter().find(|own| own["url"] == action["url"]);
            match (own, beside) {
                (Some(own), true) => {
                    inline.push(own.clone());
                    let mut slot = own.clone();
                    slot["empty"] = serde_json::Value::Bool(false);
                    slots.push(slot);
                }
                (Some(own), false) => menu.push(own.clone()),
                (None, true) => {
                    let mut empty = action.clone();
                    empty["empty"] = serde_json::Value::Bool(true);
                    slots.push(empty);
                }
                (None, false) => {}
            }
        }
        let opens = row["editable"].as_bool().unwrap_or(false)
            || row["edit_refused"].is_string()
            || row["view_url"].is_string();
        any_actions |= !menu.is_empty();
        any_menu |= !menu.is_empty() || (opens_in_menu && opens);
        row["inline"] = serde_json::Value::Array(inline);
        row["menu"] = serde_json::Value::Array(menu);
        row["slots"] = serde_json::Value::Array(slots);
    }
    // For an application's older copy of the list, whose menu never holds view and edit.
    table["row_menu"] = serde_json::Value::Bool(any_actions);
    table["any_menu"] = serde_json::Value::Bool(any_menu);
    table["row_edit"] = serde_json::Value::Bool(any_edit);
    table["row_view"] = serde_json::Value::Bool(any_view);
    table["opens_in_menu"] = serde_json::Value::Bool(opens_in_menu);
}

/// Whether a column's own width also caps it: a named width or a length in px or rem.
fn fixed_width(width: Width) -> bool {
    matches!(width, Width::Narrow | Width::Medium | Width::Wide)
        || width.length().is_some_and(|length| !length.is_percent())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{page_window, place_row_actions};

    fn placed(mode: Option<&str>, row: Value) -> Value {
        let mut table = json!({ "row_actions": mode, "first_inline": 1, "rows": [row] });
        place_row_actions(&mut table);
        table
    }

    #[test]
    fn a_row_keeps_what_it_offers_in_one_menu() {
        let edit = || json!({ "editable": true, "actions": [] });
        let mail = || json!({ "url": "/mail", "icon": "mail" });
        let both = || json!({ "editable": true, "view_url": "/1", "actions": [mail()] });

        let table = placed(None, both());
        assert_eq!(table["opens_in_menu"], true);
        assert_eq!(table["any_menu"], true);
        assert_eq!(table["rows"][0]["menu"][0]["url"], "/mail");
        assert_eq!(table["rows"][0]["inline"], json!([]));
        assert_eq!(placed(Some("menu"), both())["opens_in_menu"], true);

        // The only thing a row offers is a button, not a menu of one.
        assert_eq!(placed(None, edit())["opens_in_menu"], false);
        assert_eq!(placed(None, edit())["any_menu"], false);
        let lone = placed(None, json!({ "actions": [mail()] }));
        assert_eq!(lone["rows"][0]["inline"][0]["url"], "/mail");
        // Without an icon it has nothing to show as one.
        let words = placed(None, json!({ "actions": [{ "url": "/mail" }] }));
        assert_eq!(words["rows"][0]["menu"][0]["url"], "/mail");

        // A table that asks for buttons has them, view and edit among them.
        for mode in ["inline", "first"] {
            let table = placed(Some(mode), both());
            assert_eq!(table["opens_in_menu"], false, "{mode}");
            assert_eq!(table["rows"][0]["inline"][0]["url"], "/mail", "{mode}");
        }
        // An action that says where it goes is a button beside the menu.
        let shown = placed(
            None,
            json!({ "editable": true, "actions": [{ "url": "/mail", "shown": "inline" }] }),
        );
        assert_eq!(shown["opens_in_menu"], true);
        assert_eq!(shown["rows"][0]["inline"][0]["url"], "/mail");
    }

    #[test]
    fn page_numbers_keep_the_ends_and_the_neighbours() {
        let numbers = |current, last| -> String {
            page_window(current, last)
                .iter()
                .map(|slot| slot.map_or_else(|| "…".to_owned(), |number| number.to_string()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(numbers(1, 1), "1");
        assert_eq!(numbers(3, 7), "1 2 3 4 5 6 7");
        assert_eq!(numbers(1, 20), "1 2 3 … 20");
        assert_eq!(numbers(10, 20), "1 … 8 9 10 11 12 … 20");
        assert_eq!(numbers(20, 20), "1 … 18 19 20");
        assert_eq!(numbers(4, 20), "1 2 3 4 5 6 … 20");
    }
}
