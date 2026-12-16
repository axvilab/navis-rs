//! The rows of a has-many its parent's form writes, `rows(lines)`: drawn from the records the user
//! sees, read from what the form sent, and written with the parent, all or nothing.
//!
//! A save deletes only a record the form said it showed and that didn't come back. Whatever else
//! the parent has, added meanwhile or out of the user's sight, stays; and a form that didn't send
//! its rows at all changes none of them.

use serde_json::{Map, Value};

use super::*;
use crate::form::{COPY, RowFields, RowView, SHOWN};
use crate::kind::Reading;
use crate::parent::FoundParent;
use crate::relation::{AnyRow, Rows, WritesRows};

/// What is said of a row whose record isn't among the parent's that the user sees.
const GONE: &str = "This row isn't there any more. Remove it here; to keep it, add it as a new one.";

/// What is said of a second row with the record of another.
const TWICE: &str = "This row is here twice. Remove one of them.";

/// What a form may do to one record of its rows, as the record's own resource is asked.
pub(crate) enum OfLine<'a> {
    Create,
    Update(&'a Record),
    Delete(&'a Record),
}

/// Which records of a relation are read for rows, and how.
#[derive(Clone, Copy, Default)]
pub(crate) struct LinesAsked {
    /// The column that keeps their order, the key's otherwise.
    pub position: Option<&'static str>,
    /// Those outside the user's sight too.
    pub all: bool,
    /// Locked until the transaction ends.
    pub lock: bool,
}

/// What the boxes of one row hold, by field.
type Boxes = Map<String, Value>;

/// The files of records deleted as rows: each record's key, and its files by field.
pub(crate) type LineFiles = Vec<(String, Vec<(&'static str, String)>)>;

/// The rows a form sent, for each has-many it writes; one it didn't send isn't here, and none of
/// its records change.
#[derive(Debug, Default)]
pub(crate) struct SentRows(Vec<RowsOfField>);

#[derive(Debug)]
struct RowsOfField {
    name: &'static str,
    /// The records the form showed.
    shown: Vec<String>,
    /// What each row sent changes of its record, in the rows' order.
    changed: Vec<Vec<&'static str>>,
}

/// What a form sent for its rows, read.
#[derive(Default)]
pub(crate) struct ReadRows {
    pub sent: SentRows,
    /// What the input struct gets for each has-many: the rows with the values their records have
    /// in everything that wasn't changed. `None` to leave the field out.
    pub values: form::FormRows,
    /// What the form shows again when something is wrong: the rows as they were typed; none when
    /// they weren't sent.
    pub typed: form::FormRows,
    /// The same without what their records hold already, which the session doesn't need to keep,
    /// least of all a secret.
    pub kept: form::FormRows,
    /// The fields of rows no draft keeps.
    pub secrets: Vec<(&'static str, Vec<&'static str>)>,
    pub errors: InvalidInput,
}

/// The record the rows of a form are drawn from.
pub(super) enum RowsFrom<'a, M> {
    /// A new record has none.
    Nothing,
    /// A copy starts with the rows of the record copied, as new ones.
    Copied(&'a M),
    /// The record the form changes.
    Edited(&'a M),
    /// The record a page shows to read.
    Read(&'a M),
}

/// A has-many the form writes, with all that reads and writes it.
struct Written<'a, M> {
    name: &'static str,
    relation: &'a RelationSpec,
    rows: &'a Rows,
    row: &'a dyn RowFields,
    writer: &'a dyn WritesRows<M>,
    query: &'a RelatedQuery<M>,
    child: &'a dyn AnyResource,
}

impl<M> Written<'_, M> {
    fn asked(&self) -> LinesAsked {
        LinesAsked {
            position: self.rows.position,
            ..LinesAsked::default()
        }
    }

    /// The records of `parent`, as `asked`.
    async fn lines(&self, request: &Request, parent: &M, asked: LinesAsked) -> laravel::Result<Vec<Record>> {
        self.child.lines(request, (self.query)(parent), asked).await
    }

    /// What the input struct gets for the rows of `parent` when the form doesn't change them:
    /// all of its records as they are.
    async fn own(&self, request: &Request, parent: &M) -> laravel::Result<Value> {
        let all = LinesAsked {
            all: true,
            ..self.asked()
        };
        let lines = self.lines(request, parent, all).await?;
        Ok(lines
            .iter()
            .map(|line| {
                let mut own = self.row.own(line.as_ref());
                own.insert(self.row.key().to_owned(), self.child.line_key(line).into());
                Value::Object(own)
            })
            .collect())
    }
}

/// The text of a value sent in a row, a flag as its box sends it.
fn sent_as(value: &Value) -> String {
    match value {
        Value::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
        Value::Null => String::new(),
        // A box of several lines, or a client, may send its breaks another way.
        Value::String(text) => text.replace('\r', ""),
        other => other.to_string(),
    }
}

/// Whether `sent` is what the box held, `held`.
fn unchanged(sent: &Value, held: &Value, flag: bool) -> bool {
    let read = |value: &Value| match sent_as(value).as_str() {
        "true" | "on" | "yes" if flag => "1".to_owned(),
        "false" | "off" | "no" | "" if flag => "0".to_owned(),
        text => text.to_owned(),
    };
    read(sent) == read(held)
}

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    /// The has-manys the form writes, those whose records the user may see when `visible` says
    /// which resources they do.
    fn written<'a>(
        &'a self,
        resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
        visible: Option<&[String]>,
    ) -> Vec<Written<'a, R::Model>> {
        let fields = self.form.iter().flat_map(FormSpec::row_fields);
        fields
            .filter_map(|(name, row)| {
                let relation = self.relations.iter().find(|relation| relation.name == name)?;
                let Related::Model { model, .. } = relation.related else {
                    return None;
                };
                let child = of_model(resources, model).ok().flatten()?;
                if visible.is_some_and(|visible| !visible.contains(&child.info().slug)) {
                    return None;
                }
                Some(Written {
                    name,
                    relation,
                    rows: relation.rows.as_deref()?,
                    row: row.as_ref(),
                    writer: relation.writer::<R::Model>()?.as_ref(),
                    query: relation.query.as_ref()?.downcast_ref()?,
                    child: child.as_ref(),
                })
            })
            .collect()
    }

    /// What the input struct gets of `record` for the has-manys `asked` whose rows the form
    /// doesn't send.
    pub(super) async fn own_rows(
        &self,
        request: &Request,
        record: &R::Model,
        asked: impl Fn(&str) -> bool,
        resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> laravel::Result<StartValues> {
        let mut own = StartValues::new();
        for field in self.written(resources, None) {
            if asked(field.name) {
                own.insert(field.name.to_owned(), field.own(request, record).await?);
            }
        }
        Ok(own)
    }

    /// What the form for the record `key`, or for a new one, a copy of `copy`, sent for its rows,
    /// `sent`. Those in `left_out` weren't the form's to send.
    pub(super) async fn rows_read(
        &self,
        request: &Request,
        sent: &Map<String, Value>,
        (key, copy): (Option<&str>, Option<&str>),
        left_out: &[&'static str],
        reader: Reader<'_>,
    ) -> laravel::Result<ReadRows> {
        let mut read = ReadRows::default();
        let resources = &reader.panel.resources;
        let fields = self.written(resources, None);
        if fields.is_empty() {
            return Ok(read);
        }
        let record = match key {
            Some(key) => match self.editable(request, key).await? {
                Some(record) => Some(record),
                // The save says so itself.
                None => return Ok(read),
            },
            None => None,
        };
        let source = match copy {
            Some(copy) => self.find(request, copy).await?,
            None => None,
        };
        // Only who may copy the record gets what its rows hold.
        let source = match source {
            Some(source) if self.may_copy(request, &source).await?.allowed() => Some(source),
            _ => None,
        };
        for field in fields {
            let name = field.name;
            let rows = match sent.get(name) {
                Some(Value::Array(rows))
                    if !left_out.contains(&name) && reader.visible.contains(&field.child.info().slug) =>
                {
                    rows
                }
                // Not sent: the struct gets what the record has, and nothing is written.
                _ => {
                    let empty = self.form.as_ref().and_then(|form| form.empty_of(name));
                    let own = match (&record, empty) {
                        (Some(record), Some(_)) => Some(field.own(request, record).await?),
                        (_, empty) => empty,
                    };
                    read.values.push((name, own));
                    read.typed.push((name, None));
                    read.kept.push((name, None));
                    continue;
                }
            };
            let lines = match &record {
                Some(record) => field.lines(request, record, field.asked()).await?,
                None => Vec::new(),
            };
            let copied = match &source {
                Some(source) => field.lines(request, source, field.asked()).await?,
                None => Vec::new(),
            };
            read.secrets.push((
                name,
                field.row.secrets(lines.first().or(copied.first()).map(AsRef::as_ref)),
            ));
            let shown = sent.get(SHOWN).and_then(|shown| shown.get(name));
            let mut of_field = RowsOfField {
                name,
                shown: shown
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(text_of)
                    .collect(),
                changed: Vec::new(),
            };
            let (mut values, mut typed, mut kept) = (Vec::new(), Vec::new(), Vec::new());
            let mut picked: Vec<(usize, &'static str, String)> = Vec::new();
            for (at, row) in rows.iter().filter_map(Value::as_object).enumerate() {
                let one = self.read_row(request, &field, row, (&lines, &copied), reader).await?;
                for (name, said) in one.refused {
                    read.errors.add(format!("{}.{at}.{name}", field.name), said);
                }
                for name in &one.changed {
                    let value = row.get(*name).map(sent_as).unwrap_or_default();
                    if !value.is_empty() && field.row.picker(name).is_some() {
                        picked.push((at, name, value));
                    }
                }
                if one.gone {
                    let said = reader.i18n.get(reader.lang, GONE, &[]);
                    read.errors.add(format!("{name}.{at}"), said);
                }
                values.push(Value::Object(one.values));
                typed.push(Value::Object(one.typed));
                kept.push(Value::Object(one.kept));
                of_field.changed.push(one.changed);
            }
            for path in refused_in_rows(request, &field, &picked, reader).await? {
                let said = reader.i18n.get(reader.lang, "Choose one of the offered records.", &[]);
                read.errors.add(path, said);
            }
            read.values.push((name, Some(values.into())));
            read.typed.push((name, Some(typed.into())));
            read.kept.push((name, Some(kept.into())));
            read.sent.0.push(of_field);
        }
        Ok(read)
    }

    /// One row sent: what its struct gets, what it changes of its record, and what the form shows
    /// of it again.
    async fn read_row(
        &self,
        request: &Request,
        field: &Written<'_, R::Model>,
        row: &Map<String, Value>,
        (lines, copied): (&[Record], &[Record]),
        reader: Reader<'_>,
    ) -> laravel::Result<OneRow> {
        let key = row.get(field.row.key()).and_then(text_of);
        let copy = row.get(COPY).and_then(text_of).filter(|_| key.is_none());
        let among = |lines: &'_ [Record], key: &str| lines.iter().position(|line| field.child.line_key(line) == key);
        let line = key.as_deref().and_then(|key| among(lines, key)).map(|at| &lines[at]);
        let source = copy.as_deref().and_then(|key| among(copied, key)).map(|at| &copied[at]);
        let start = line.or(source);
        // A copy doesn't hold the encrypted values of a record its user may not change.
        let mut hide = None;
        let mut own = start.map(|line| field.row.own(line.as_ref())).unwrap_or_default();
        if let Some(source) = source
            && !field
                .child
                .may_of_line(request, OfLine::Update(source))
                .await?
                .allowed()
        {
            hide = Some("");
            for name in field.row.secrets(Some(source.as_ref())) {
                own.remove(name);
            }
        }
        let held = start
            .map(|line| field.row.boxes(line.as_ref(), hide, &reader.names(), reader.zone))
            .unwrap_or_default();
        let flags = field.row.flags();
        let mut one = OneRow {
            values: if start.is_some() { own } else { field.row.empty() },
            gone: key.is_some() && line.is_none(),
            ..OneRow::default()
        };
        for name in field.row.names() {
            let flag = flags.contains(name);
            let Some(sent) = row.get(*name) else {
                // A box not ticked sends nothing for a new row; a row with a record keeps its own.
                if flag && start.is_none() {
                    one.values.insert((*name).to_owned(), "0".into());
                }
                continue;
            };
            one.typed.insert((*name).to_owned(), sent.clone());
            let read = |value: &Value| match value {
                Value::String(text) => field.row.read(name, text, &reader.names(), reader.zone),
                other => Reading::Value(sent_as(other)),
            };
            let reading = read(sent);
            // Typed another way, such as `1 234,50` for the `1234,50` the box held, it is the same.
            let same = |held: &Value| {
                unchanged(sent, held, flag) || matches!(reading, Reading::Value(_)) && reading == read(held)
            };
            if held.get(*name).is_some_and(same) {
                continue;
            }
            one.kept.insert((*name).to_owned(), sent.clone());
            let value = match reading {
                Reading::Value(text) if sent.is_string() => text.into(),
                Reading::Value(_) => sent.clone(),
                Reading::LeftOut => continue,
                Reading::Invalid(said) => {
                    one.refused.push((name, said));
                    sent.clone()
                }
            };
            one.values.insert((*name).to_owned(), value);
            one.changed.push(name);
        }
        for (name, value) in [(field.row.key(), &key), (COPY, &copy)] {
            if let Some(value) = value {
                one.typed.insert(name.to_owned(), value.clone().into());
                one.kept.insert(name.to_owned(), value.clone().into());
            }
        }
        match key {
            Some(key) => one.values.insert(field.row.key().to_owned(), key.into()),
            None => one.values.remove(field.row.key()),
        };
        Ok(one)
    }

    /// Writes the rows `sent` of `record`, just saved, from the input struct's, `rows`: records are
    /// deleted, changed and created, or, when anything is wrong with one of them, nothing is.
    /// Answers with the files of those deleted, for after the transaction.
    pub(super) async fn write_rows(
        &self,
        request: &Request,
        record: &R::Model,
        rows: Vec<(&'static str, Vec<AnyRow>)>,
        sent: &SentRows,
        seen: Seen<'_>,
    ) -> laravel::Result<Vec<(String, LineFiles)>> {
        let mut gone = Vec::new();
        if sent.0.is_empty() {
            return Ok(gone);
        }
        // The same record saved twice at once is saved one after the other, so each finds the
        // rows the other left.
        let key = <R::Model as Model>::META.key.name();
        if let Some(parsed) = R::parse_key(&list::key_of(record)) {
            R::query()
                .filter(laravel::db::col(key).eq(parsed))
                .lock_for_update()
                .first()
                .await?;
        }
        let fields = self.written(seen.resources, Some(seen.visible));
        for (name, rows) in rows {
            let (Some(field), Some(sent)) = (
                fields.iter().find(|field| field.name == name),
                sent.0.iter().find(|sent| sent.name == name),
            ) else {
                continue;
            };
            let files = self.write_field(request, record, field, rows, sent).await?;
            gone.push((field.child.info().slug.clone(), files));
        }
        Ok(gone)
    }

    async fn write_field(
        &self,
        request: &Request,
        record: &R::Model,
        field: &Written<'_, R::Model>,
        rows: Vec<AnyRow>,
        sent: &RowsOfField,
    ) -> laravel::Result<LineFiles> {
        if rows.len() != sent.changed.len() {
            return Err(laravel::Error::msg(
                "Navis: the input struct lost some of the form's rows",
            ));
        }
        let (child, name) = (field.child, field.name);
        let cx = ErasedPage::current(request)?;
        let locked = LinesAsked {
            lock: true,
            ..field.asked()
        };
        // Read again and locked: what the form was drawn from may be gone by now.
        let lines = field.lines(request, record, locked).await?;
        let mut lines: Vec<(String, Option<Record>)> = lines
            .into_iter()
            .map(|line| (child.line_key(&line), Some(line)))
            .collect();
        let mut errors = InvalidInput::new();
        let mut seen = HashSet::new();
        // Each row's record, by its place among the lines.
        let mut places = Vec::with_capacity(rows.len());
        for (at, row) in rows.iter().enumerate() {
            let key = field.writer.key(row)?;
            let place = key
                .as_ref()
                .and_then(|key| lines.iter().position(|(line, _)| line == key));
            if key.is_some() && place.is_none() {
                errors.add(format!("{name}.{at}"), cx.text(GONE));
            } else if place.is_some_and(|place| !seen.insert(place)) {
                errors.add(format!("{name}.{at}"), cx.text(TWICE));
            }
            places.push(place);
        }
        let deleted: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(place, (key, _))| !seen.contains(place) && sent.shown.contains(key))
            .map(|(place, _)| place)
            .collect();
        let held: Vec<Option<i64>> = match field.rows.position {
            Some(column) => {
                let held = lines.iter().map(|(_, line)| child.line_number(line.as_ref()?, column));
                held.collect()
            }
            None => Vec::new(),
        };
        let positions = match field.rows.position {
            Some(_) => positions(&places, &held),
            None => vec![None; rows.len()],
        };

        // Who may: each record that changes is asked about.
        let line = |place: usize| lines[place].1.as_ref();
        for (at, place) in places.iter().enumerate() {
            let answer = match place.and_then(line) {
                None => child.may_of_line(request, OfLine::Create).await?,
                Some(_) if sent.changed[at].is_empty() && positions[at].is_none() => continue,
                Some(line) => child.may_of_line(request, OfLine::Update(line)).await?,
            };
            if !answer.allowed() && !errors.errors().contains_key(&format!("{name}.{at}")) {
                let plain = if place.is_some() {
                    "You can't change this row."
                } else {
                    "You can't add a row here."
                };
                errors.add(format!("{name}.{at}"), said(&cx, &answer, plain));
            }
        }
        for line in deleted.iter().filter_map(|place| line(*place)) {
            let answer = child.may_of_line(request, OfLine::Delete(line)).await?;
            if !answer.allowed() {
                let said = said(&cx, &answer, "You can't remove it.");
                errors.add(name, format!("{}: {said}", child.line_title(line)));
            }
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }

        // Deleted first, so a new row may take what a removed one had to itself.
        let deleted: Vec<Record> = deleted.iter().filter_map(|place| lines[*place].1.take()).collect();
        let parent = FoundParent {
            record: Arc::new(record.clone()),
            model_name: <R::Model as Model>::META.name,
            relation: field.relation.method,
        };
        let files = child.delete_lines(request, parent, deleted).await?;
        let mut added = Vec::new();
        for (at, row) in rows.into_iter().enumerate() {
            let (changed, position) = (sent.changed[at].clone(), positions[at]);
            match places[at].and_then(|place| lines[place].1.take()) {
                None => added.push((row, position)),
                // As it is: nothing to write.
                Some(_) if changed.is_empty() && position.is_none() => {}
                Some(line) => field.writer.update(line, row, changed, position).await?,
            }
        }
        for (row, position) in added {
            field.writer.create(record, row, position).await?;
        }
        Ok(files)
    }

    /// Fills the rows of the has-manys the form writes: the records of the record `from` that the
    /// user sees, or the rows sent by a form drawn again. One whose records the
    /// user doesn't see at all isn't shown.
    pub(super) async fn fill_rows(
        &self,
        request: &Request,
        from: RowsFrom<'_, R::Model>,
        sections: &mut Vec<SectionView>,
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let resources = &reader.panel.resources;
        for section in sections.iter_mut() {
            for field in self.written(resources, None) {
                let Some(at) = section.fields.iter().position(|view| view.name == field.name) else {
                    continue;
                };
                if reader.visible.contains(&field.child.info().slug) {
                    self.fill_field(request, &from, &field, &mut section.fields[at], reader)
                        .await?;
                } else {
                    section.fields.remove(at);
                }
            }
        }
        form::without_empty(sections);
        Ok(())
    }

    async fn fill_field(
        &self,
        request: &Request,
        from: &RowsFrom<'_, R::Model>,
        field: &Written<'_, R::Model>,
        view: &mut form::FieldView,
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let (child, names) = (field.child, reader.names());
        let lines = match from {
            RowsFrom::Nothing => Vec::new(),
            RowsFrom::Copied(parent) | RowsFrom::Edited(parent) | RowsFrom::Read(parent) => {
                field.lines(request, parent, field.asked()).await?
            }
        };
        let copied = matches!(from, RowsFrom::Copied(_));
        // What each record's row starts as.
        let mut drawn: Vec<(String, Map<String, Value>, RowView)> = Vec::with_capacity(lines.len());
        for line in &lines {
            let key = child.line_key(line);
            let locked = !child.may_of_line(request, OfLine::Update(line)).await?.allowed();
            let removable = copied || child.may_of_line(request, OfLine::Delete(line)).await?.allowed();
            // Who may not change the record doesn't read its encrypted values, nor does a page.
            let hide = match from {
                RowsFrom::Read(_) => Some(crate::encrypted::HIDDEN),
                RowsFrom::Copied(_) if locked => Some(""),
                _ if locked => Some(crate::encrypted::HIDDEN),
                _ => None,
            };
            drawn.push((
                key.clone(),
                field.row.boxes(line.as_ref(), hide, &names, reader.zone),
                RowView {
                    key: (!copied).then(|| key.clone()),
                    copy: copied.then_some(key),
                    locked: locked && !copied,
                    removable,
                },
            ));
        }
        // What the records hold themselves, whatever was typed over it.
        let own: Vec<Boxes> = drawn.iter().map(|(_, values, _)| values.clone()).collect();
        let sent = |name: &str| match reader.sent {
            _ if matches!(from, RowsFrom::Read(_)) => None,
            Some(sent) => sent.get(name).cloned(),
            None => request.session().ok().and_then(|session| session.old::<Value>(name)),
        };
        let mut owned = form::RowsView {
            key: field.row.key(),
            ordered: field.rows.position.is_some(),
            adds: child.may_of_line(request, OfLine::Create).await?.allowed(),
            most: match from {
                RowsFrom::Nothing | RowsFrom::Copied(_) => field.rows.most.0,
                RowsFrom::Edited(_) | RowsFrom::Read(_) => field.rows.most.1,
            },
            ..form::RowsView::default()
        };
        let mut rows: Vec<Map<String, Value>> = Vec::new();
        if let Some(Value::Array(typed)) = sent(field.name) {
            let shown = sent(SHOWN).and_then(|shown| shown.get(field.name).cloned());
            owned.shown = shown
                .as_ref()
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(text_of)
                .collect();
            for row in typed.iter().filter_map(Value::as_object) {
                let text = |name: &str| row.get(name).and_then(text_of);
                let (key, copy) = (text(field.row.key()), text(COPY));
                let own = key.as_ref().or(copy.as_ref());
                let own = own.and_then(|own| drawn.iter().position(|(line, ..)| line == own));
                let (mut values, mark) = match own.map(|own| &mut drawn[own]) {
                    Some((_, values, mark)) => (values.clone(), std::mem::take(mark)),
                    None => (
                        Map::new(),
                        RowView {
                            removable: true,
                            ..RowView::default()
                        },
                    ),
                };
                // A row the user may not change shows its record, whatever came.
                if !mark.locked {
                    let names = field.row.names().iter();
                    values.extend(names.filter_map(|name| Some(((*name).to_owned(), row.get(*name)?.clone()))));
                }
                rows.push(values);
                owned.rows.push(RowView { key, copy, ..mark });
            }
            // What the user may not delete is back.
            for (key, values, mark) in drawn {
                if mark.key.is_some() && !mark.removable && owned.shown.contains(&key) {
                    rows.push(values);
                    owned.rows.push(mark);
                }
            }
        } else if !matches!(from, RowsFrom::Nothing) {
            for (key, values, mark) in drawn {
                if !copied {
                    owned.shown.push(key);
                }
                rows.push(values);
                owned.rows.push(mark);
            }
        } else {
            // What the resource's `create` starts a new record with.
            for row in view.items.as_array().into_iter().flatten().filter_map(Value::as_object) {
                rows.push(field.row.start(row, &names, reader.zone));
                owned.rows.push(RowView {
                    removable: true,
                    ..RowView::default()
                });
            }
        }
        let mut columns = field.row.columns(&names, reader.zone);
        let reads = matches!(from, RowsFrom::Read(_));
        let key = match from {
            RowsFrom::Edited(record) => Some(list::key_of(*record)),
            _ => None,
        };
        self.fill_columns(
            request,
            (field, key.as_deref()),
            &mut columns,
            (&own, &rows, reads),
            reader,
        )
        .await?;
        let flags = field.row.flags();
        for (name, value) in rows.iter_mut().flat_map(Map::iter_mut) {
            if flags.contains(&name.as_str()) {
                *value = unchanged(value, &Value::Bool(true), true).into();
            }
        }
        let room = owned.most.map_or(usize::MAX, |most| most.saturating_sub(rows.len()));
        owned.spare = if owned.adds { room.min(SPARE) } else { 0 };
        view.columns = columns;
        view.items = rows.into_iter().map(Value::Object).collect();
        view.owned = Some(owned);
        Ok(())
    }

    /// What the rows' belongs-tos offer, in the form of the record `key`, as the form's own do:
    /// every record when they are few; those the rows hold, the others asked for as the user
    /// types, when they are many. `own` is what the records of the rows hold, `rows` what is
    /// shown, to one who only `reads` it or to fill in. Who doesn't see the related records sees
    /// the rows' own. All the rows are asked for at once.
    async fn fill_columns(
        &self,
        request: &Request,
        (field, key): (&Written<'_, R::Model>, Option<&str>),
        columns: &mut [form::ColumnView],
        (own, rows, reads): (&[Boxes], &[Boxes], bool),
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        for column in columns {
            let Some(picker) = field.row.picker(column.name) else {
                continue;
            };
            let Ok(Some(related)) = of_model(&reader.panel.resources, picker.related) else {
                continue;
            };
            // A record's title needs the room a text does.
            column.width = form::WIDE;
            let sees = reader.visible.contains(&related.info().slug);
            column.control = if sees { "select" } else { "shown" };
            if sees && !reads {
                match related.offer(request, &picker, None).await?.all {
                    Some(all) => column.options = all.into_iter().map(choice).collect(),
                    None => column.picker = Some(self.row_picker_view((field.name, column.name), key, reader)),
                }
                column.searchable = column.picker.is_some() || column.options.len() > form::SEARCH_ABOVE;
            }
            let not_listed = |rows: &[Boxes]| {
                let values = rows
                    .iter()
                    .filter_map(|values| values.get(column.name).and_then(text_of));
                let mut values: Vec<String> = values
                    .filter(|value| !value.is_empty() && column.options.iter().all(|option| option.value != *value))
                    .collect();
                values.sort();
                values.dedup();
                values
            };
            let mut held = not_listed(own);
            // What was typed is named only when the field offers it: a title tells what it is of.
            if sees && (reads || column.picker.is_some()) {
                let mut asked = not_listed(rows);
                asked.extend(held.iter().cloned());
                asked.sort();
                asked.dedup();
                if !asked.is_empty() {
                    let offered = related.offered_among(request, &picker, &asked).await?;
                    column.others = offered.into_iter().map(choice).collect();
                }
                held.retain(|value| column.others.iter().all(|other| other.value != *value));
            }
            if held.is_empty() {
                continue;
            }
            let records = related.picked_records(request, picker.owner, &held).await?;
            column.others.extend(records.into_iter().map(choice));
            for value in held {
                // Outside the user's sight: kept, and not named.
                if column.others.iter().all(|other| other.value != value) {
                    column.others.push(choice(Offered {
                        key: value,
                        title: reader.i18n.get(reader.lang, "Hidden", &[]),
                        edit: None,
                    }));
                }
            }
        }
        Ok(())
    }

    /// Where the field `name` of the rows `list` asks for its records, in the form of the record
    /// `key` or of a new one.
    fn row_picker_view(
        &self,
        (list, name): (&str, &str),
        key: Option<&str>,
        reader: Reader<'_>,
    ) -> form::RowPickerView {
        let slug = &self.info.slug;
        let key = key.map(list::encode_segment);
        let url = format!("/pick/{slug}/{list}.{name}");
        form::RowPickerView {
            url: reader.panel.url(&match &key {
                Some(key) => format!("{url}?key={key}"),
                None => url,
            }),
            choose: reader.panel.url(&match &key {
                Some(key) => format!("/{slug}/{key}/fields/{list}.{name}/pick"),
                None => format!("/{slug}/fields/{list}.{name}/pick"),
            }),
        }
    }

    /// See [`AnyResource::row_picker`].
    pub(super) async fn picker_in_rows(
        &self,
        request: &Request,
        field: form::RowField<'_>,
        (key, line): (Option<&str>, Option<&str>),
        reader: Reader<'_>,
    ) -> laravel::Result<form::Picker> {
        let written = self.written(&reader.panel.resources, Some(reader.visible));
        let found = written.into_iter().find(|written| written.name == field.list);
        let picker = found.as_ref().and_then(|written| written.row.picker(field.name));
        let (Some(written), Some(picker)) = (found, picker) else {
            return Err(laravel::abort(404));
        };
        // A form that doesn't send the rows has none to pick for.
        if self.unsent_fields(request, key.is_some())?.contains(&written.name) {
            return Err(laravel::abort(403));
        }
        let of_record = match (key, line) {
            (Some(key), Some(line)) => {
                let Some(record) = self.editable(request, key).await? else {
                    return Err(laravel::abort(404));
                };
                let lines = written.lines(request, &record, written.asked()).await?;
                let own = lines.into_iter().find(|own| written.child.line_key(own) == line);
                Some(own.ok_or_else(|| laravel::abort(404))?)
            }
            (None, Some(_)) => return Err(laravel::abort(404)),
            (_, None) => None,
        };
        let writes = of_record.as_ref().map_or(OfLine::Create, OfLine::Update);
        let answer = written.child.may_of_line(request, writes).await?;
        if answer.allowed() {
            Ok(picker)
        } else {
            Err(laravel::abort(403))
        }
    }
}

/// How many empty rows the form shows without the script.
const SPARE: usize = 3;

/// One row sent, read.
#[derive(Default)]
struct OneRow {
    values: Map<String, Value>,
    typed: Map<String, Value>,
    kept: Map<String, Value>,
    changed: Vec<&'static str>,
    /// What its fields' kinds couldn't read, and what they say of it.
    refused: Vec<(&'static str, String)>,
    /// It says it has a record the parent doesn't.
    gone: bool,
}

/// The paths of the records `picked` in rows, each a row, its field and the value, that the field
/// doesn't offer. Each field asks once, for all of its rows.
async fn refused_in_rows<M>(
    request: &Request,
    field: &Written<'_, M>,
    picked: &[(usize, &'static str, String)],
    reader: Reader<'_>,
) -> laravel::Result<Vec<String>> {
    let mut refused = Vec::new();
    for name in field.row.names() {
        let of_field = || picked.iter().filter(|(_, picked, _)| picked == name);
        let Some(picker) = field.row.picker(name).filter(|_| of_field().next().is_some()) else {
            continue;
        };
        let Ok(Some(related)) = of_model(&reader.panel.resources, picker.related) else {
            continue;
        };
        let mut values: Vec<String> = of_field().map(|(_, _, value)| value.clone()).collect();
        values.sort();
        values.dedup();
        let mut offered = HashSet::new();
        if !reader.visible.contains(&related.info().slug) {
            // Nothing to choose from.
        } else if picker.owner.is_none() {
            let found = related.offered_among(request, &picker, &values).await?;
            offered.extend(found.into_iter().map(|record| record.key));
        } else {
            for value in values {
                if related.offers(request, &picker, &value).await? {
                    offered.insert(value);
                }
            }
        }
        refused.extend(
            of_field()
                .filter(|(_, _, value)| !offered.contains(value))
                .map(|(at, name, _)| format!("{}.{at}.{name}", field.name)),
        );
    }
    Ok(refused)
}

/// Why `answer` refuses, in the words of the application or, when it gives none, `plain`.
fn said(cx: &ErasedPage, answer: &Answer, plain: &str) -> String {
    cx.text(refusal::reason(answer).as_deref().unwrap_or(plain))
}

/// The position each row gets, when it isn't the one its record has: `places` is each row's place
/// among the records, in their order, whose positions are `held`. As few as it takes change, so a
/// removed row leaves a gap and the rest as they are.
fn positions(places: &[Option<usize>], held: &[Option<i64>]) -> Vec<Option<i64>> {
    // The last row's position, and its record's place: two records of one position stand in the
    // order of their keys, and a new row after them.
    let mut last: Option<(i64, usize)> = None;
    places
        .iter()
        .map(|place| {
            let own = place.and_then(|place| Some((held[place]?, place)));
            if let Some(own) = own.filter(|own| last.is_none_or(|last| *own > last)) {
                last = Some(own);
                return None;
            }
            let next = last.map_or(1, |(position, _)| position.saturating_add(1));
            last = Some((next, place.unwrap_or(usize::MAX)));
            Some(next)
        })
        .collect()
}

/// The number `line`'s column `name` holds.
pub(super) fn number_of<M: Model>(line: &Record, name: &str) -> Option<i64> {
    let column = M::META.columns.iter().find(|column| column.name == name)?;
    match cell::read((column.value)(line.downcast_ref::<M>()?)).1? {
        cell::CellValue::Integer(number) => i64::try_from(number).ok(),
        _ => None,
    }
}

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    /// See [`AnyResource::lines`].
    pub(super) async fn lines_of(
        &self,
        request: &Request,
        base: Box<dyn Any + Send>,
        asked: LinesAsked,
    ) -> laravel::Result<Vec<Record>> {
        let Ok(base) = base.downcast::<Builder<R::Model>>() else {
            return Err(laravel::abort(404));
        };
        let meta = <R::Model as Model>::META;
        let column = |name: &str| laravel::db::col(format!("{}.{name}", meta.table));
        let mut query = *base;
        if !asked.all {
            query = R::scoped_from(request, query).await?;
        }
        if let Some(position) = asked.position {
            query = query.unordered().order_by(column(position));
        }
        query = query.order_by(column(meta.key.name()));
        if asked.lock {
            query = query.lock_for_update();
        }
        let lines = query.get().await?;
        Ok(lines.into_iter().map(|line| Box::new(line) as Record).collect())
    }

    /// See [`AnyResource::may_of_line`].
    pub(super) async fn line_answer(&self, request: &Request, of: OfLine<'_>) -> laravel::Result<Answer> {
        let line = |line: &'_ Record| line.downcast_ref::<R::Model>().cloned();
        match of {
            OfLine::Create => policy_answer::<R>(request, Operation::Create).await,
            OfLine::Update(record) => match line(record) {
                Some(line) => policy_answer::<R>(request, Operation::Update(&line)).await,
                None => Ok(refusal::no()),
            },
            OfLine::Delete(record) => match line(record) {
                Some(line) => policy_answer::<R>(request, Operation::Delete(&line)).await,
                None => Ok(refusal::no()),
            },
        }
    }

    /// See [`AnyResource::delete_lines`].
    pub(super) async fn lines_deleted(
        &self,
        request: &Request,
        parent: FoundParent,
        lines: Vec<Record>,
    ) -> laravel::Result<LineFiles> {
        let shelves = self.form.as_ref().map(|form| form.shelves(&self.info.slug));
        let shelves = shelves.unwrap_or_default();
        let mut files = Vec::with_capacity(lines.len());
        for line in lines {
            let Ok(line) = line.downcast::<R::Model>() else {
                continue;
            };
            files.push((list::key_of(line.as_ref()), files_of::<R>(&line, &shelves)));
            let Some(crate::page::KeptParts(parts)) = request.extension::<crate::page::KeptParts>() else {
                return Err(laravel::Error::msg(
                    "Navis: rows are written only from the panel's routes",
                ));
            };
            let mut parts = parts.clone();
            parts.extensions.insert(ErasedPage::current(request)?);
            ErasedPage::put_doing(&mut parts, crate::page::Doing::Delete)?;
            parts.extensions.insert(parent.clone());
            R::destroy(Some(parts), *line).await?;
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::positions;

    #[test]
    fn as_few_positions_change_as_it_takes() {
        let held = [Some(1), Some(2), Some(3)];
        let of = |places: &[Option<usize>]| positions(places, &held);
        assert_eq!(of(&[Some(0), Some(1), Some(2)]), [None, None, None]);
        // One removed, one added at the end.
        assert_eq!(of(&[Some(0), Some(2), None]), [None, None, Some(4)]);
        // The last first; a new one in the middle.
        assert_eq!(of(&[Some(2), Some(0), Some(1)]), [None, Some(4), Some(5)]);
        assert_eq!(of(&[Some(0), None, Some(1)]), [None, Some(2), Some(3)]);
    }

    #[test]
    fn records_that_never_had_a_position_keep_their_order() {
        let held = [Some(0), Some(0), None];
        assert_eq!(positions(&[Some(0), Some(1), None], &held), [None, None, Some(1)]);
        assert_eq!(positions(&[Some(1), Some(0)], &held), [None, Some(1)]);
        assert_eq!(positions(&[Some(2)], &held), [Some(1)]);
    }
}
