//! What a table holds for each column: how it reads, looks up and shows a value.

use super::*;

/// A related record as a relation's column shows it: its title, the values of the columns
/// [`Table::show`] names, its key, which its page's address holds, and whether the user may
/// change it, so its cell leads to its form.
#[derive(Clone, Debug)]
pub(crate) struct Titled {
    pub title: String,
    pub key: String,
    pub values: HashMap<&'static str, Value<'static>>,
    pub edit: bool,
    /// The record has its own page the user may open.
    pub view: bool,
}

impl Titled {
    /// The title, after what the record is when a morph-to leads to it: "Post · Knots".
    pub(crate) fn titled_as(&self, kind: Option<&str>) -> String {
        match kind {
            Some(kind) => format!("{kind} · {}", self.title),
            None => self.title.clone(),
        }
    }
}

/// Reads the related records some relation's columns show for some rows, given the values the
/// rows hold, in one query; the records come back by those values, as text. It owns its query,
/// so a download asks it again for every chunk.
pub(crate) type TitleLookup = Arc<
    dyn Fn(Vec<Value<'static>>) -> Pin<Box<dyn Future<Output = laravel::Result<HashMap<String, Titled>>> + Send>>
        + Send
        + Sync,
>;

/// What a relation's column shows on one page.
pub(crate) enum ColumnTitles<'a> {
    /// The user doesn't see the related resource: every record is "Hidden".
    Hidden,
    /// The related records, shared by the page's columns of relations to the same resource; the
    /// related resource's address; and how the related resource shows the column `.show(..)`
    /// names, when it names one.
    Shown {
        records: Arc<HashMap<String, Titled>>,
        link: String,
        look: Option<Look<'a>>,
    },
    /// What a morph-to's column shows, by the morph name of each model whose resource the user
    /// sees; a record of any other is "Hidden".
    Kinds(HashMap<&'static str, KindTitles>),
}

/// The records of one model that a morph-to's column shows on one page.
pub(crate) struct KindTitles {
    /// What the model's resource calls one of them.
    pub label: String,
    /// The resource's address.
    pub link: String,
    /// The records, by their keys.
    pub records: Arc<HashMap<String, Titled>>,
}

/// How a column shows its values: what a relation's column showing a column of the related
/// model borrows from the related resource's own column, where it sets nothing itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look<'a> {
    /// The kind the column shows its values as; by their type without one.
    pub kind: Option<&'a Shows>,
    pub colors: &'a [(String, Color)],
    pub icons: &'a [(String, Icon)],
    pub icon: Option<Icon>,
    /// The column holds one of an enum's values, shown in words.
    pub choices: bool,
    /// A time shows its seconds.
    pub seconds: bool,
    /// The disk a picture's file is on, unless its kind says.
    pub disk: Option<&'a str>,
}

impl<'a> Look<'a> {
    /// This look, with what it leaves unset taken from `under`.
    pub(crate) fn over(self, under: Self) -> Self {
        Self {
            kind: self.kind.or(under.kind),
            colors: if self.colors.is_empty() {
                under.colors
            } else {
                self.colors
            },
            icons: if self.icons.is_empty() { under.icons } else { self.icons },
            icon: self.icon.or(under.icon),
            choices: self.choices || under.choices,
            seconds: self.seconds || under.seconds,
            disk: self.disk.or(under.disk),
        }
    }
}

/// The icon or the colour `marks` give `value`, as text.
pub(super) fn of_value<T: Copy>(marks: &[(String, T)], value: &str) -> Option<T> {
    marks.iter().find(|(text, _)| text == value).map(|(_, mark)| *mark)
}

/// Text worked out from a row, such as a helper or an address; `None` when the row has none.
pub(crate) type RowText<M> = Arc<dyn Fn(&M) -> Option<String> + Send + Sync>;

/// The text `text` works out from a row, as an option that takes such text keeps it: `None`, or
/// an empty text, is none for that row.
pub(crate) fn row_text<M, R: Into<Option<String>>>(text: impl Fn(&M) -> R + Send + Sync + 'static) -> RowText<M> {
    Arc::new(move |model| text(model).into().filter(|text| !text.is_empty()))
}

/// The text `text`, if set, works out from the row `model`.
pub(crate) fn text_of<M>(text: &Option<RowText<M>>, model: &M) -> Option<String> {
    text.as_ref().and_then(|text| text(model))
}

/// A badge's colour worked out from a row; `None` leaves it to the value's own.
pub(crate) type RowColor<M> = Arc<dyn Fn(&M) -> Option<Color> + Send + Sync>;

/// Where a column's value comes from.
pub(crate) enum Read<M> {
    /// A column of the model, and the name of the struct's field that holds it.
    Field(for<'a> fn(&'a M) -> Value<'a>, &'static str),
    /// Worked out from the row; never searched or sorted by, as the database doesn't hold it.
    Computed(Arc<dyn Fn(&M) -> Value<'static> + Send + Sync>),
}

impl<M> Clone for Read<M> {
    fn clone(&self) -> Self {
        match self {
            Self::Field(read, field) => Self::Field(*read, field),
            Self::Computed(read) => Self::Computed(Arc::clone(read)),
        }
    }
}

impl<M: TableRow> Read<M> {
    /// Reads the model's column `name`, when it has one.
    pub(super) fn column(name: &str) -> Option<Self> {
        let column = M::columns().iter().find(|column| column.name == name)?;
        Some(Self::Field(column.value, column.field))
    }
}

impl<M: std::fmt::Debug> Read<M> {
    /// The value as a screen shows it: never an encrypted column's own.
    pub(crate) fn value<'a>(&self, model: &'a M) -> Value<'a> {
        match self {
            Self::Field(read, field) => crate::encrypted::shown(model, field, read(model)),
            Self::Computed(read) => read(model),
        }
    }
}

/// One column of a table.
#[derive(Clone)]
pub(crate) struct ColumnSpec<M> {
    /// The column's name in the database, which is also its name in the address bar.
    pub name: Cow<'static, str>,
    pub label: Option<String>,
    pub read: Read<M>,
    /// The kind the column shows its values as; by their type without one.
    pub kind: Option<Shows>,
    /// A badge's colour for each value, as the value's text.
    pub colors: Vec<(String, Color)>,
    /// A badge's colour worked out from the row, over the value's.
    pub color_by: Option<RowColor<M>>,
    /// `None` leaves it to the value's type: text and whole numbers are searched.
    pub searchable: Option<bool>,
    pub sortable: Option<bool>,
    pub copyable: bool,
    /// Its value may be changed in the table's cell.
    pub editable: bool,
    pub align: Option<Align>,
    /// The narrowest window the column is shown in.
    pub visible_from: Option<Screen>,
    /// How wide the column is, and at least and at most.
    pub width: Option<Width>,
    pub min_width: Option<Width>,
    pub max_width: Option<Width>,
    /// A long value goes on over more lines instead of ending in an ellipsis.
    pub wrap: bool,
    /// The most characters shown; the rest becomes "…".
    pub limit: Option<usize>,
    /// What an empty value shows as.
    pub placeholder: Option<String>,
    /// Whether users may hide the column, and whether it starts hidden.
    pub toggle: Toggle,
    /// The group the column belongs to, by its place in [`TableSpec::groups`].
    pub group: Option<usize>,
    /// A second, quieter line under the value.
    pub description: Option<RowText<M>>,
    /// Where the value leads, and whether in a new tab.
    pub url: Option<RowText<M>>,
    pub new_tab: bool,
    /// Shown when the pointer rests on the value.
    pub tooltip: Option<RowText<M>>,
    /// The icon before the value, and the icons of particular values, as the value's text.
    pub icon: Option<Icon>,
    pub icons: Vec<(String, Icon)>,
    /// The enum's values, as stored, when the column holds one of them: it shows them in words,
    /// as forms and filters do, and a search finds them by those words.
    pub choices: Option<Vec<&'static str>>,
    /// A time or a moment shows its seconds.
    pub seconds: bool,
    /// The disk the form's file field of the column's name keeps its files on.
    pub disk: Option<String>,
    /// The belongs-to the column shows, whose key `read` reads from the row.
    pub relation: Option<RelationColumn>,
    /// The morph-to the column shows; `read` reads the related record's key from the row.
    pub morph: Option<MorphColumn<M>>,
    /// The to-many relation the column shows; `read` reads the row's key.
    pub many: Option<ManyColumn<M>>,
    /// What stands under the column, worked out over every record the list finds.
    pub footers: Vec<Footer>,
    /// Who gets the column; for anyone else the table doesn't have it.
    pub rules: Rules,
}

/// What a table leaves out for one user: the columns and the filters that `.allowed(..)` keeps
/// from them, by name.
#[derive(Debug, Default)]
pub(crate) struct Withheld {
    columns: Vec<String>,
    filters: Vec<&'static str>,
    /// What the rows can't be grouped by for them.
    pub(super) groups: Vec<&'static str>,
}

impl Withheld {
    pub(crate) fn has_group(&self, group: &GroupSpec) -> bool {
        self.groups.contains(&group.name)
    }

    pub(crate) fn has_column<M>(&self, column: &ColumnSpec<M>) -> bool {
        self.columns.iter().any(|name| *name == column.name)
    }

    pub(crate) fn has_filter(&self, filter: &filter::FilterSpec) -> bool {
        self.filters.contains(&filter.name)
    }
}

/// The rules of the related resources' own columns that a table's columns show, by the related
/// model and its column.
pub(crate) type Borrowed = HashMap<(TypeId, &'static str), Rules>;

impl<M: TableRow> TableSpec<M> {
    /// What the table leaves out for the user of `request`; `borrowed` are the rules of the
    /// related columns it shows. A column's own rule holds for a filter that tells its values too.
    pub(crate) fn withheld(&self, request: &Request, borrowed: &Borrowed) -> laravel::Result<Withheld> {
        let mut withheld = Withheld::default();
        for filter in &self.filters {
            if !filter.rules.let_in(request)? {
                withheld.filters.push(filter.name);
            }
        }
        for column in self.columns() {
            let own = column.rules.let_in(request)?;
            let lent = match column.borrowed().and_then(|key| borrowed.get(&key)) {
                Some(rules) => rules.let_in(request)?,
                None => true,
            };
            if !own {
                let told = self.filters.iter().filter(|filter| column.is_told_by(filter));
                withheld.filters.extend(told.map(|filter| filter.name));
            }
            if !(own && lent) {
                withheld.columns.push(column.name.to_string());
            }
        }
        Ok(withheld)
    }

    /// The columns and filters with rules of their own, each as an error at start names it.
    pub(crate) fn rules(&self) -> impl Iterator<Item = (String, &Rules)> {
        let columns = self
            .columns()
            .iter()
            .map(|column| (format!("column `{}`", column.name), &column.rules));
        let filters = self
            .filters
            .iter()
            .map(|filter| (format!("filter `{}`", filter.name), &filter.rules));
        columns.chain(filters).filter(|(_, rules)| !rules.is_empty())
    }
}

/// Adds what a to-many column shows to the query of a page of rows, given the condition that
/// keeps the related records the user sees.
pub(crate) type Load<M> = Arc<dyn Fn(Builder<M>, Condition) -> Builder<M> + Send + Sync>;

/// Adds a to-many column's titles to the query of a page of rows: at most this many related
/// records the condition keeps, all without, and how many there are.
pub(crate) type TitlesLoad<M> = Arc<dyn Fn(Builder<M>, Condition, Option<u64>) -> Builder<M> + Send + Sync>;

/// Reads an aggregate from a row as JSON: the framework writes it beside the row's columns.
pub(crate) type FromJson = Arc<dyn Fn(&serde_json::Value) -> Value<'static> + Send + Sync>;

/// A column that shows a belongs-to's record: the row holds its key, or the value of the
/// related column `owner`, in `foreign_key`; the related resource gives its title, or the
/// value of its column `show`.
#[derive(Clone, Debug)]
pub(crate) struct RelationColumn {
    pub foreign_key: &'static str,
    pub owner: Option<&'static str>,
    /// The related model, by type and by name.
    pub related: TypeId,
    pub related_name: &'static str,
    pub show: Option<&'static str>,
}

/// A column that shows a morph-to's record: the row holds its key in `id_column` and the morph
/// name of its model in `type_column`; the resource of that model gives its title.
#[derive(Clone)]
pub(crate) struct MorphColumn<M> {
    pub type_column: &'static str,
    pub id_column: &'static str,
    /// Reads the type column from a row.
    read: for<'a> fn(&'a M) -> Value<'a>,
    /// Whether a morph name is of one of the relation's models.
    pub parses: fn(&str) -> bool,
}

impl<M> MorphColumn<M> {
    /// The morph name of the model of `row`'s record.
    pub(crate) fn kind(&self, row: &M) -> Option<String> {
        cell::read((self.read)(row).into_owned()).1.map(|kind| kind.plain())
    }
}

/// The icons and badge colours a column gives some of its values, as the values' text. A
/// select of an enum's values, in a form or a filter, draws them beside the values of the
/// column of the same name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    pub icons: Vec<(String, Icon)>,
    pub colors: Vec<(String, Color)>,
}

impl Marks {
    /// The value's icon, as SVG.
    pub(crate) fn icon(&self, value: &str) -> Option<String> {
        of_value(&self.icons, value).map(|icon| icon.svg("nv-icon"))
    }

    /// The value's colour, as the stylesheet names it.
    pub(crate) fn color(&self, value: &str) -> Option<&'static str> {
        of_value(&self.colors, value).map(Color::as_str)
    }
}

/// Whether users may hide a column in the column manager.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Toggle {
    /// Always shown.
    #[default]
    Fixed,
    /// Shown until the user hides it.
    Shown,
    /// Hidden until the user shows it.
    Hidden,
}

impl<M> ColumnSpec<M> {
    pub(crate) const fn is_computed(&self) -> bool {
        matches!(self.read, Read::Computed(_))
    }

    /// The currency the column shows its values in, and whether in its smallest unit.
    pub(crate) fn money(&self) -> Option<(crate::Currency, bool)> {
        self.kind.as_ref().and_then(|kind| kind.money)
    }

    /// Whether the column shows pictures.
    pub(crate) fn is_image(&self) -> bool {
        self.kind.as_ref().is_some_and(Shows::is_image)
    }

    /// Whether the column shows its values as badges.
    pub(crate) fn is_badge(&self) -> bool {
        self.kind.as_ref().is_some_and(Shows::is_badge)
    }

    /// Whether the column shows its values as code.
    pub(crate) fn is_code(&self) -> bool {
        self.kind.as_ref().is_some_and(Shows::is_code)
    }

    /// Changes the picture the column shows, right after `.image()`.
    pub(super) fn change_image(&mut self, change: impl FnOnce(ImageKind) -> ImageKind) {
        if let Some(kind) = &mut self.kind {
            kind.change_image(change);
        }
    }

    /// How the column shows its values.
    pub(crate) fn look(&self) -> Look<'_> {
        Look {
            kind: self.kind.as_ref(),
            colors: &self.colors,
            icons: &self.icons,
            icon: self.icon,
            choices: self.choices.is_some(),
            seconds: self.seconds,
            disk: self.disk.as_deref(),
        }
    }

    /// The icons and colours of the column's values, which a select of the same name borrows.
    pub(crate) fn marks(&self) -> Marks {
        Marks {
            icons: self.icons.clone(),
            colors: self.colors.clone(),
        }
    }

    pub(super) fn new(name: &'static str, read: Read<M>) -> Self {
        Self {
            name: Cow::Borrowed(name),
            label: None,
            read,
            kind: None,
            colors: Vec::new(),
            color_by: None,
            searchable: None,
            sortable: None,
            copyable: false,
            editable: false,
            align: None,
            visible_from: None,
            width: None,
            min_width: None,
            max_width: None,
            wrap: false,
            limit: None,
            placeholder: None,
            toggle: Toggle::Fixed,
            group: None,
            description: None,
            url: None,
            new_tab: false,
            tooltip: None,
            icon: None,
            icons: Vec::new(),
            choices: None,
            seconds: false,
            disk: None,
            relation: None,
            morph: None,
            many: None,
            footers: Vec::new(),
            rules: Rules::default(),
        }
    }

    /// Whether a cell leads to one related record, by the key the row holds.
    pub(crate) const fn leads_to_one(&self) -> bool {
        self.relation.is_some() || self.morph.is_some()
    }

    /// The column of a related model whose values this one shows or adds up, by that model: who
    /// doesn't get it there doesn't get it here.
    pub(crate) fn borrowed(&self) -> Option<(TypeId, &'static str)> {
        match (&self.relation, &self.many) {
            (Some(relation), _) => Some((relation.related, relation.show?)),
            (None, Some(many)) => match many.shows {
                Many::Of(_, column) => Some((many.related, column)),
                _ => None,
            },
            (None, None) => None,
        }
    }

    /// Whether narrowing the rows by `filter` tells what the column shows: a filter of the same
    /// column, belongs-to or morph-to, or of the relation whose records it counts or names.
    fn is_told_by(&self, filter: &filter::FilterSpec) -> bool {
        if let Some(many) = &self.many {
            return many.relation == filter.name && !matches!(many.shows, Many::Of(..));
        }
        let kind_told = match (&self.morph, &filter.relation) {
            (Some(morph), None) => morph.type_column == filter.name,
            (None, Some(filter::FilterRelation::Morph { type_column, .. })) => self.name == *type_column,
            _ => false,
        };
        kind_told || self.name == filter.name || self.field() == filter.held()
    }

    /// Whether the column shows `name` on a record's page: the model's column of that name, a
    /// belongs-to by its key or its name, a morph-to by either of its columns or its name, or a
    /// to-many relation's titles.
    pub(crate) fn shows(&self, name: &str) -> bool {
        if let Some(morph) = &self.morph {
            return [morph.type_column, morph.id_column, &self.name].contains(&name);
        }
        match (&self.relation, &self.many) {
            (Some(relation), _) => relation.foreign_key == name || self.name == name,
            (None, Some(many)) => many.relation == name && matches!(many.shows, Many::Titles(_)),
            (None, None) => self.name == name,
        }
    }

    /// The column of the model the cells read: the belongs-to's or morph-to's key for a
    /// relation's column.
    pub(crate) fn field(&self) -> &str {
        match (&self.relation, &self.morph) {
            (Some(relation), _) => relation.foreign_key,
            (None, Some(morph)) => morph.id_column,
            (None, None) => &self.name,
        }
    }

    /// The column showing the belongs-to `relation`, whose key the model reads with `read`.
    pub(super) fn of_relation(relation: &RelationSpec, read: Read<M>) -> Option<Self> {
        let (RelationKind::BelongsTo { foreign_key, owner }, Related::Model { model, name }) =
            (&relation.kind, relation.related)
        else {
            return None;
        };
        let mut column = Self::new(relation.name, read);
        column.relation = Some(RelationColumn {
            foreign_key,
            owner: owner.map(|owner| owner.name),
            related: model,
            related_name: name,
            show: None,
        });
        Some(column)
    }
}

impl<M: TableRow> ColumnSpec<M> {
    /// The column showing the morph-to `relation`: never searched or sorted by, as its records are
    /// of several models.
    pub(super) fn of_morph(relation: &RelationSpec) -> Option<Self> {
        let (RelationKind::MorphTo { type_column, id_column }, Related::Morph { parses }) =
            (&relation.kind, relation.related)
        else {
            return None;
        };
        let kind = M::columns().iter().find(|column| column.name == *type_column)?;
        let mut column = Self::new(relation.name, Read::column(id_column)?);
        column.morph = Some(MorphColumn {
            type_column,
            id_column,
            read: kind.value,
            parses,
        });
        column.searchable = Some(false);
        column.sortable = Some(false);
        Some(column)
    }
}
