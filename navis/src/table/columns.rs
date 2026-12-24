//! Which of a table's columns a user shows, and in what order: what they chose in the column
//! manager, kept in a cookie per table so the page arrives as they left it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ColumnSpec, TableRow, TableSpec, Toggle};
use crate::i18n::Names;

/// The longest choice kept: far more than a table's columns need, well under a cookie's limit.
pub(crate) const LONGEST: usize = 2000;

/// The cookie that keeps the choice for the table of the resource at `slug`.
pub(crate) fn cookie_name(slug: &str) -> String {
    format!("navis_columns_{slug}")
}

/// The cookie that keeps the choice for a list shown with one of the user's views, which has columns
/// of its own: those the user chose for the list itself wait for it in [`cookie_name`].
pub(crate) fn view_cookie_name(slug: &str) -> String {
    format!("navis_view_columns_{slug}")
}

/// What a user chose in a table's column manager. Entries are keyed `c:{column}` and
/// `g:{group's heading}`; names the table no longer has are ignored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Choices {
    /// Columns the user turned on or off.
    pub visible: BTreeMap<String, bool>,
    /// The entries outside groups, in the user's order.
    pub order: Vec<String>,
    /// Each group's columns, in the user's order.
    pub groups: BTreeMap<String, Vec<String>>,
}

impl Choices {
    /// The choice as the cookie keeps it; a missing or broken one is no choice.
    pub(crate) fn parse(text: Option<&str>) -> Self {
        text.filter(|text| text.len() <= LONGEST)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }

    fn shows<M>(&self, column: &ColumnSpec<M>) -> bool {
        let chosen = self.visible.get(column.name.as_ref()).copied();
        match column.toggle {
            Toggle::Fixed => true,
            Toggle::Shown => chosen != Some(false),
            Toggle::Hidden => chosen == Some(true),
        }
    }
}

fn column_key(name: &str) -> String {
    format!("c:{name}")
}

fn group_key(heading: &str) -> String {
    format!("g:{heading}")
}

/// What the column manager sends as a form, without the script.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    /// The columns it offers to hide, and those of them ticked.
    pub offered: Vec<String>,
    pub shown: Vec<String>,
    /// The groups with a box, by key, and those of them ticked.
    pub offered_groups: Vec<String>,
    pub groups: Vec<String>,
    /// The entry to move one place up, or down, by key.
    pub up: Option<String>,
    pub down: Option<String>,
}

/// Swaps the entry `key` with the one before it (`up`) or after it, when `keys` holds it;
/// whether it held it.
fn move_one(keys: &mut [String], key: &str, up: bool) -> bool {
    let Some(at) = keys.iter().position(|kept| kept == key) else {
        return false;
    };
    let other = if up { at.checked_sub(1) } else { Some(at + 1) };
    if let Some(other) = other.filter(|other| *other < keys.len()) {
        keys.swap(at, other);
    }
    true
}

/// A column outside a group, or a group of columns; columns by their place in the table's shown
/// columns.
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Column(usize),
    Group(usize, Vec<usize>),
}

/// The table's columns as a user sees them: in their order, and which of them are hidden.
pub(crate) struct Arranged<'a, M: TableRow> {
    table: &'a TableSpec<M>,
    columns: Vec<&'a ColumnSpec<M>>,
    entries: Vec<Entry>,
    choices: &'a Choices,
}

impl<'a, M: TableRow> Arranged<'a, M> {
    /// `columns` are the columns shown, in the table's order.
    pub(crate) fn new(table: &'a TableSpec<M>, columns: Vec<&'a ColumnSpec<M>>, choices: &'a Choices) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for (at, column) in columns.iter().enumerate() {
            match (column.group, entries.last_mut()) {
                (Some(group), Some(Entry::Group(last, members))) if *last == group => members.push(at),
                (Some(group), _) => entries.push(Entry::Group(group, vec![at])),
                (None, _) => entries.push(Entry::Column(at)),
            }
        }
        let mut arranged = Self {
            table,
            columns,
            entries,
            choices,
        };
        if table.reorderable {
            arranged.reorder();
        }
        arranged
    }

    fn key(&self, entry: &Entry) -> String {
        match entry {
            Entry::Column(at) => column_key(&self.columns[*at].name),
            Entry::Group(group, _) => group_key(&self.table.groups[*group]),
        }
    }

    /// Puts the entries in the user's order; those the choice doesn't name keep their place
    /// after the named ones.
    fn reorder(&mut self) {
        let rank =
            |keys: &[String], key: &str, at: usize| keys.iter().position(|kept| kept == key).unwrap_or(keys.len() + at);
        let mut entries = std::mem::take(&mut self.entries);
        for entry in &mut entries {
            if let Entry::Group(group, members) = entry {
                let Some(keys) = self.choices.groups.get(&group_key(&self.table.groups[*group])) else {
                    continue;
                };
                let mut ranked: Vec<(usize, usize)> = members
                    .iter()
                    .enumerate()
                    .map(|(at, member)| (rank(keys, &column_key(&self.columns[*member].name), at), *member))
                    .collect();
                ranked.sort_unstable();
                *members = ranked.into_iter().map(|(_, member)| member).collect();
            }
        }
        let mut ranked: Vec<(usize, Entry)> = entries
            .into_iter()
            .enumerate()
            .map(|(at, entry)| (rank(&self.choices.order, &self.key(&entry), at), entry))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        self.entries = ranked.into_iter().map(|(_, entry)| entry).collect();
    }

    /// The choice after the column manager was sent as a form, without the script: the
    /// columns it offers are shown as ticked, a group whose box changed shows or hides all its
    /// columns, and an entry moved one place up or down takes its neighbour's place.
    pub(crate) fn apply(&self, sent: &Sent) -> Choices {
        let mut choices = self.choices.clone();
        for column in &self.columns {
            if column.toggle != Toggle::Fixed && sent.offered.iter().any(|name| name.as_str() == column.name) {
                let shown = sent.shown.iter().any(|name| name.as_str() == column.name);
                choices.visible.insert(column.name.to_string(), shown);
            }
        }
        for entry in &self.entries {
            let Entry::Group(_, members) = entry else {
                continue;
            };
            let key = self.key(entry);
            if !sent.offered_groups.contains(&key) {
                continue;
            }
            let was_shown = members.iter().any(|at| !self.hides(self.columns[*at]));
            let shown = sent.groups.contains(&key);
            if shown == was_shown {
                continue;
            }
            for at in members {
                let column = self.columns[*at];
                if column.toggle != Toggle::Fixed {
                    choices.visible.insert(column.name.to_string(), shown);
                }
            }
        }
        if self.table.reorderable {
            self.apply_move(sent, &mut choices);
        }
        choices
    }

    /// Moves the entry `sent` names one place up or down within its list, and keeps the whole
    /// order.
    fn apply_move(&self, sent: &Sent, choices: &mut Choices) {
        let (key, up) = match (&sent.up, &sent.down) {
            (Some(key), _) => (key, true),
            (None, Some(key)) => (key, false),
            (None, None) => return,
        };
        let mut order: Vec<String> = self.entries.iter().map(|entry| self.key(entry)).collect();
        let mut groups: BTreeMap<String, Vec<String>> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Group(_, members) => Some((
                    self.key(entry),
                    members.iter().map(|at| column_key(&self.columns[*at].name)).collect(),
                )),
                Entry::Column(_) => None,
            })
            .collect();
        let moved = std::iter::once(&mut order)
            .chain(groups.values_mut())
            .any(|keys| move_one(keys, key, up));
        if moved {
            choices.order = order;
            choices.groups = groups;
        }
    }

    /// The columns in the user's order.
    pub(crate) fn columns(&self) -> Vec<&'a ColumnSpec<M>> {
        let mut columns = Vec::with_capacity(self.columns.len());
        for entry in &self.entries {
            match entry {
                Entry::Column(at) => columns.push(self.columns[*at]),
                Entry::Group(_, members) => columns.extend(members.iter().map(|at| self.columns[*at])),
            }
        }
        columns
    }

    /// Whether the user hid the column.
    pub(crate) fn hides(&self, column: &ColumnSpec<M>) -> bool {
        !self.choices.shows(column)
    }

    /// The row of group headings over the columns, when the table has groups.
    pub(crate) fn group_row(&self, names: &Names<'_>) -> Option<Vec<GroupCell>> {
        if !self.entries.iter().any(|entry| matches!(entry, Entry::Group(..))) {
            return None;
        }
        let row = self
            .entries
            .iter()
            .map(|entry| {
                let members: Vec<&ColumnSpec<M>> = match entry {
                    Entry::Column(at) => vec![self.columns[*at]],
                    Entry::Group(_, members) => members.iter().map(|at| self.columns[*at]).collect(),
                };
                let shown = members.iter().filter(|column| !self.hides(column)).count();
                GroupCell {
                    key: self.key(entry),
                    heading: match entry {
                        Entry::Group(group, _) => Some(names.text(&self.table.groups[*group])),
                        Entry::Column(_) => None,
                    },
                    members: members
                        .iter()
                        .map(|column| column.name.as_ref())
                        .collect::<Vec<_>>()
                        .join(" "),
                    span: shown.max(1),
                    empty: shown == 0,
                }
            })
            .collect();
        Some(row)
    }

    /// The column manager, when the user may change anything in it.
    pub(crate) fn manager(&self, names: &Names<'_>) -> Option<Manager> {
        let toggles = self.columns.iter().any(|column| column.toggle != Toggle::Fixed);
        if !toggles && !self.table.reorderable {
            return None;
        }
        let item = |at: usize| {
            let column = self.columns[at];
            ManagerItem {
                key: column_key(&column.name),
                name: column.name.to_string(),
                label: names.field(&column.name, column.label.as_deref()),
                index: at,
                toggleable: column.toggle != Toggle::Fixed,
                hidden_by_default: column.toggle == Toggle::Hidden,
                hidden: self.hides(column),
                group: false,
                columns: Vec::new(),
            }
        };
        let items: Vec<ManagerItem> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| match entry {
                Entry::Column(at) => item(*at),
                Entry::Group(group, members) => {
                    let columns: Vec<ManagerItem> = members.iter().map(|at| item(*at)).collect();
                    ManagerItem {
                        key: self.key(entry),
                        name: group.to_string(),
                        label: names.text(&self.table.groups[*group]),
                        index,
                        toggleable: columns.iter().any(|column| column.toggleable),
                        hidden_by_default: false,
                        hidden: columns.iter().all(|column| column.hidden),
                        group: true,
                        columns,
                    }
                }
            })
            .collect();
        Some(Manager {
            items,
            reorderable: self.table.reorderable,
            columns: self.table.manager_columns.count(),
            choices: serde_json::to_string(&self.kept()).unwrap_or_default(),
        })
    }

    /// The user's choice without the columns and groups that aren't theirs to see: another user's
    /// of the same browser, or one they were allowed before.
    fn kept(&self) -> Choices {
        let columns: Vec<String> = self.columns.iter().map(|column| column_key(&column.name)).collect();
        let entries: Vec<String> = self.entries.iter().map(|entry| self.key(entry)).collect();
        let mut kept = self.choices.clone();
        kept.visible
            .retain(|name, _| self.columns.iter().any(|column| column.name == name.as_str()));
        kept.order.retain(|key| entries.contains(key));
        kept.groups.retain(|key, _| entries.contains(key));
        for members in kept.groups.values_mut() {
            members.retain(|key| columns.contains(key));
        }
        kept
    }
}

/// A cell of the row of group headings: a group's heading, or a blank over a column outside a
/// group.
#[derive(Debug, Serialize)]
pub(crate) struct GroupCell {
    pub key: String,
    pub heading: Option<String>,
    /// The names of the columns under it, which the page's script counts again as columns are
    /// hidden and shown.
    pub members: String,
    pub span: usize,
    /// All its columns are hidden.
    pub empty: bool,
}

/// The column manager, as its template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct Manager {
    pub items: Vec<ManagerItem>,
    pub reorderable: bool,
    /// The columns of the manager's own list.
    pub columns: u8,
    /// The choice as kept, for the page's script to start from.
    pub choices: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct ManagerItem {
    pub key: String,
    pub name: String,
    pub label: String,
    /// The entry's place in the table's own order.
    pub index: usize,
    pub toggleable: bool,
    pub hidden_by_default: bool,
    /// Hidden now.
    pub hidden: bool,
    pub group: bool,
    pub columns: Vec<ManagerItem>,
}
