//! A table's page of rows: what the address bar asks for, the query, and what the template draws.
//!
//! The table's state lives in the address: `?search=rope&sort=-price&page=2&per_page=50`, where a
//! minus before the column sorts it largest first; `tab=unpaid` names the tab open and `group=status`
//! what the rows are grouped by.

use std::collections::{HashMap, HashSet};

use laravel::db::{self, Builder, Condition, Expr, col};
use laravel::model::Model;
use serde::Serialize;

use super::cell::{self, Cell, CellContext, Kind};
use super::columns::{Arranged, Choices, GroupCell, Manager};
use super::filter::{self, Chosen, FilterShape, FilterSpec};
use super::{
    ButtonContent, ColumnSpec, ColumnTitles, Direction, Footer, Load, Many, ManyCell, RowActions, Screen, TableRow,
    TableSpec, Titled, Width, Withheld,
};
use super::{COLUMN_WIDTHS, COMMITTED, text_of, typing};
use crate::form::probe::Search;
use crate::format::Formats;
use crate::i18n::{I18n, Names};
use laravel::stream::{BoxStream, try_stream};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

mod data;
mod filters;
mod groups;
mod matching;
mod query;
mod read;
mod tabs;
mod totals;
mod view;

pub(crate) use self::data::{AnyData, Stored};
pub(crate) use self::filters::*;
pub(crate) use self::groups::*;
pub(crate) use self::matching::*;
pub(crate) use self::query::*;
pub(crate) use self::read::*;
pub(crate) use self::tabs::*;
pub(crate) use self::totals::*;
pub(crate) use self::view::*;

/// The most rows a page shows, for "All" or a table that isn't paginated: past it the pages
/// go on, so one page never reads a whole large table.
pub(crate) const ALL_ROWS: u64 = 1000;

/// A page size as the address writes it: `all` for "All".
fn size_text(size: u64) -> String {
    if size == ALL_ROWS {
        "all".to_owned()
    } else {
        size.to_string()
    }
}

/// The page sizes a user may pick from `table` in `panel`, and the one a page starts with:
/// the table's own, else the panel's. A table that isn't paginated offers none and shows them
/// all.
pub(crate) fn page_sizes<M: TableRow>(table: &TableSpec<M>, panel: &crate::panel::Settings) -> (Vec<u64>, u64) {
    if !table.paginated {
        return (Vec::new(), ALL_ROWS);
    }
    let sizes = table.page_sizes.as_deref().unwrap_or(&panel.page_sizes);
    let mut sizes: Vec<u64> = sizes.iter().map(|size| size.rows()).collect();
    let first = table.per_page.map_or(panel.per_page, super::PageSize::rows);
    if !sizes.contains(&first) {
        sizes.push(first);
    }
    sizes.sort_unstable();
    sizes.dedup();
    (sizes, first)
}

/// The longest search a table runs; the rest of a longer one is dropped.
const SEARCH_LIMIT: usize = 200;

/// The address's parameters that are the table's whatever it filters by.
const OWN: [&str; 7] = ["search", "sort", "page", "per_page", "tab", "group", VIEW];

/// The parameter that says which of the user's views is open.
pub(crate) const VIEW: &str = "view";

/// A table's query string, as it arrives. Everything is text so a broken value is ignored instead
/// of failing the page.
#[laravel::query]
pub(crate) struct ListParams {
    search: Option<String>,
    sort: Option<String>,
    page: Option<String>,
    per_page: Option<String>,
    tab: Option<String>,
    group: Option<String>,
}

/// What the address bar asks a table for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListState {
    pub search: String,
    pub sort: Option<(String, Direction)>,
    pub page: u64,
    pub per_page: Option<u64>,
    /// The tab open, by its name in the address: what that gave until the table has read it, then
    /// one of the table's; none for "All".
    pub tab: Option<String>,
    /// What the rows are grouped by, by its name in the address: what that gave until the table has
    /// read it.
    pub group: Option<String>,
    /// The filters set, by name, as the address writes them: what it gave until the table has
    /// read them, then only what the table understood.
    pub filters: Vec<(String, String)>,
    /// The view the list was opened with, which it may differ from by now.
    pub view: Option<i64>,
    /// Its address is written with a parameter of the table, `?page=1` for the plain one: the
    /// address alone says something else, such as the filters the list opens with.
    pub written_out: bool,
}

impl ListState {
    /// The state `params` and the rest of the query string ask for.
    pub(crate) fn parse(params: &ListParams, query: Option<&str>) -> Self {
        let search: String = params
            .search
            .as_deref()
            .unwrap_or("")
            .trim()
            .chars()
            .take(SEARCH_LIMIT)
            .collect();
        let sort = params
            .sort
            .as_deref()
            .filter(|sort| !sort.is_empty())
            .map(|sort| match sort.strip_prefix('-') {
                Some(name) => (name.to_owned(), Direction::Descending),
                None => (sort.to_owned(), Direction::Ascending),
            });
        let number = |text: &Option<String>| text.as_deref().and_then(|text| text.parse::<u64>().ok());
        Self {
            search,
            sort,
            page: number(&params.page).filter(|page| *page > 0).unwrap_or(1),
            per_page: match params.per_page.as_deref() {
                Some("all") => Some(ALL_ROWS),
                _ => number(&params.per_page).filter(|size| (1..=ALL_ROWS).contains(size)),
            },
            tab: params.tab.clone().filter(|tab| !tab.is_empty()),
            group: params.group.clone().filter(|group| !group.is_empty()),
            filters: filter::raw(query),
            view: form_urlencoded::parse(query.unwrap_or("").as_bytes())
                .find(|(name, _)| name == VIEW)
                .and_then(|(_, id)| id.parse().ok()),
            // Also one with nothing in it, as a search box that was cleared sends.
            written_out: form_urlencoded::parse(query.unwrap_or("").as_bytes())
                .any(|(name, _)| OWN.contains(&name.as_ref())),
        }
    }

    /// Whether it is every record in the table's own order, on whichever page.
    pub(crate) fn is_plain(&self) -> bool {
        self.search.is_empty()
            && self.sort.is_none()
            && self.per_page.is_none()
            && self.tab.is_none()
            && self.group.is_none()
            && self.filters.is_empty()
    }

    /// The address of the table at `base` in this state. The first page and an empty search are
    /// left out, so the plain address is the plain table, unless that is
    /// [written out](Self::written_out).
    pub(crate) fn url(&self, base: &str) -> String {
        match self.query().as_str() {
            "" => base.to_owned(),
            query => format!("{base}?{query}"),
        }
    }

    /// The query string of that address.
    pub(crate) fn query(&self) -> String {
        let mut pairs = self.parts();
        if self.page > 1 || (self.written_out && pairs.is_empty()) {
            pairs.push(("page", self.page.max(1).to_string()));
        }
        let query: Vec<String> = pairs
            .iter()
            .map(|(name, value)| format!("{name}={}", encode(value)))
            .collect();
        query.join("&")
    }

    /// What a view keeps of it: neither the page nor the view itself.
    pub(crate) fn kept(&self) -> String {
        let kept = Self {
            page: 1,
            view: None,
            written_out: false,
            ..self.clone()
        };
        kept.query()
    }

    /// The parameters it is written with, all but the page.
    fn parts(&self) -> Vec<(&str, String)> {
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(view) = self.view {
            pairs.push((VIEW, view.to_string()));
        }
        if let Some(tab) = &self.tab {
            pairs.push(("tab", tab.clone()));
        }
        if !self.search.is_empty() {
            pairs.push(("search", self.search.clone()));
        }
        for (name, value) in &self.filters {
            pairs.push((name.as_str(), value.clone()));
        }
        if let Some(group) = &self.group {
            pairs.push(("group", group.clone()));
        }
        if let Some((name, direction)) = &self.sort {
            let sign = if *direction == Direction::Descending { "-" } else { "" };
            pairs.push(("sort", format!("{sign}{name}")));
        }
        if let Some(size) = self.per_page {
            pairs.push(("per_page", size_text(size)));
        }
        pairs
    }

    pub(crate) fn with_page(&self, page: u64) -> Self {
        Self { page, ..self.clone() }
    }

    /// The state the address `url` of a table asks for.
    pub(crate) fn from_address(url: &str) -> Self {
        Self::from_query(url.split_once('?').map_or("", |(_, query)| query))
    }

    /// The state a table's address asks for, from its query string.
    pub(crate) fn from_query(query: &str) -> Self {
        let mut params = ListParams {
            search: None,
            sort: None,
            page: None,
            per_page: None,
            tab: None,
            group: None,
        };
        for (name, value) in form_urlencoded::parse(query.as_bytes()) {
            let value = Some(value.into_owned());
            match name.as_ref() {
                "search" => params.search = value,
                "sort" => params.sort = value,
                "page" => params.page = value,
                "per_page" => params.per_page = value,
                "tab" => params.tab = value,
                "group" => params.group = value,
                _ => {}
            }
        }
        Self::parse(&params, Some(query))
    }
}

/// The records before and after one in a table's order, each by its key and the table's page
/// it is on.
#[derive(Debug, Default)]
pub(crate) struct Neighbours {
    pub previous: Option<(String, u64)>,
    pub next: Option<(String, u64)>,
}

/// `text` as a query string value.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            // Commas too, which join a filter's values: `status=active,draft`.
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// `text` as one segment of a path, such as a record's key in `/admin/products/{key}/edit`:
/// everything but letters, digits and `-_.~` percent-encoded, so a key holding `/`, `?`, `#`,
/// `%` or a space stays one segment and reads back as it was.
pub(crate) fn encode_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    // `.` and `..` alone would be read as the directory and its parent.
    match out.as_str() {
        "." => "%2E".to_owned(),
        ".." => "%2E%2E".to_owned(),
        _ => out,
    }
}

/// What a row told us about the model's columns: the framework's metadata doesn't say what a
/// column holds, but every value does, even an empty one.
pub(crate) struct Facts {
    kinds: HashMap<&'static str, Kind>,
    /// The columns the model shows in JSON. A generated table shows only these, so a password
    /// hash marked `#[serde(skip)]` never appears by itself.
    exposed: HashSet<&'static str>,
}

impl Facts {
    /// What a table of rows that aren't a model's knows of them: every column shows, as the
    /// application gives them, and none is searched or sorted by what it holds.
    pub(crate) fn of_rows<M: TableRow>() -> Self {
        Self {
            kinds: HashMap::new(),
            exposed: M::columns().iter().map(|field| field.field).collect(),
        }
    }

    /// The same, with what the row `first` holds in each column, so that headings, footers and
    /// widths follow the values as a model's table does.
    pub(crate) fn of_rows_seen<M: TableRow>(first: Option<&M>) -> Self {
        let mut facts = Self::of_rows::<M>();
        if let Some(row) = first {
            for field in M::columns() {
                facts.kinds.insert(field.name, cell::read((field.value)(row)).0);
            }
        }
        facts
    }

    pub(crate) fn learn<M: Model + Serialize + std::fmt::Debug>(model: &M) -> Self {
        let json = serde_json::to_value(model).unwrap_or_default();
        let mut kinds = HashMap::new();
        let mut exposed = HashSet::new();
        for field in M::META.columns {
            // Ciphertext holds nothing to search or sort by.
            let kind = if crate::encrypted::holds(model, field) {
                Kind::Other
            } else {
                cell::read((field.value)(model)).0
            };
            kinds.insert(field.name, kind);
            if json.get(field.field).is_some() {
                exposed.insert(field.name);
            }
        }
        Self { kinds, exposed }
    }
}

/// Whether a column's name says it holds a secret, which a generated table never shows even
/// when the model shows it in JSON: a password or its hash, a token, a secret, a key to an API.
pub(crate) fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["password", "secret", "token", "api_key", "apikey", "private_key"]
        .iter()
        .any(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use super::{Direction, ListParams, ListState};

    fn params(search: &str, sort: &str, page: &str, per_page: &str) -> ListParams {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        ListParams {
            search: some(search),
            sort: some(sort),
            page: some(page),
            per_page: some(per_page),
            tab: None,
            group: None,
        }
    }

    #[test]
    fn the_plain_table_is_written_out_where_its_address_means_another() {
        let base = "/admin/products";
        let cleared = ListState::from_query("page=1");
        assert_eq!(cleared.url(base), "/admin/products?page=1");
        assert_eq!(ListState::from_query("search=").url(base), "/admin/products?page=1");
        let found = ListState {
            search: "rope".to_owned(),
            ..cleared
        };
        assert_eq!(found.url(base), "/admin/products?search=rope", "said already");
        assert!(
            !ListState::from_query("status=paid").written_out,
            "maybe no filter of the table"
        );
    }

    #[test]
    fn broken_values_fall_back_instead_of_failing() {
        let state = ListState::parse(&params("  rope  ", "-price", "0", "5000"), None);
        assert_eq!(state.search, "rope");
        assert_eq!(state.sort, Some(("price".into(), Direction::Descending)));
        assert_eq!(state.page, 1, "there is no page 0");
        assert_eq!(state.per_page, None, "no page holds 5000 rows");
        let all = ListState::parse(&params("", "", "1", "all"), None);
        assert_eq!(all.per_page, Some(super::ALL_ROWS));
        assert!(all.url("/t").contains("per_page=all"), "{}", all.url("/t"));
        assert_eq!(
            ListState::parse(&params("", "", "abc", "-5"), None),
            ListState {
                page: 1,
                ..ListState::default()
            }
        );
    }

    #[test]
    fn the_address_leaves_out_what_is_default() {
        let base = "/admin/products";
        assert_eq!(ListState::parse(&params("", "", "", ""), None).url(base), base);
        assert_eq!(
            ListState::parse(&params("rope & chain", "-price", "3", "50"), None).url(base),
            "/admin/products?search=rope+%26+chain&sort=-price&per_page=50&page=3"
        );
        assert_eq!(
            ListState::parse(&params("якір", "", "", ""), None).url(base),
            "/admin/products?search=%D1%8F%D0%BA%D1%96%D1%80"
        );
    }

    #[test]
    fn a_key_stays_one_segment_of_a_path() {
        use super::encode_segment;
        assert_eq!(encode_segment("12"), "12");
        assert_eq!(encode_segment("a/b?c#d%e f"), "a%2Fb%3Fc%23d%25e%20f");
        assert_eq!(encode_segment("якір"), "%D1%8F%D0%BA%D1%96%D1%80");
        assert_eq!(encode_segment(".."), "%2E%2E");
        assert_eq!(encode_segment("v1.2"), "v1.2");
    }
}
