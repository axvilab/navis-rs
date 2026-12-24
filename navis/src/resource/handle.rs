//! One resource with its definitions built once: tables, buttons, records and its record page.

use super::*;

/// One resource with its definitions, built once.
pub(super) struct Handle<R: Queries + Access + Writes + Relating> {
    pub(super) info: Info,
    pub(super) table: TableSpec<R::Model>,
    /// The form, when the resource names an input struct: for a new record and for a record,
    /// each field shown in the forms of the input structs that have it.
    pub(super) form: Option<FormSpec<R::Model>>,
    /// Whether the resource creates records, and whether it edits them: whether it has an
    /// input struct for each.
    pub(super) creates: bool,
    pub(super) edits: bool,
    /// The actions on a record and on the selected records, with delete.
    pub(super) actions: Actions<R::Model>,
    /// What the first row seen told about the columns.
    facts: OnceLock<Facts>,
    /// The rules of the related resources' columns its tables show, known once every resource is.
    pub(super) borrowed: OnceLock<Borrowed>,
    /// The relations the attribute names.
    pub(super) relations: Vec<RelationSpec>,
    /// The related lists under a record's form.
    pub(super) lists: Vec<ListSpec>,
    /// How the lists show when there are several, when the resource says.
    pub(super) related_layout: Option<crate::relation::RelatedLayout>,
    /// Where the record's page opens, when the resource says.
    pub(super) view_place: Option<Place>,
    /// How the window the record opens in looks, when the resource says.
    pub(super) view_window: Option<crate::Window>,
    /// Where the labels of the page's values sit, unless a value says.
    view_labels: crate::record_view::LabelPosition,
    /// How the page shows its values, when the resource says.
    view_style: Option<crate::record_view::ViewStyle>,
    /// What the page does with empty values, when the resource says.
    view_empty: Option<crate::record_view::Empty>,
    /// What the record's page shows, when the resource or its form says: the page's columns
    /// and its values, and the table that reads them. Without it the page shows the table's
    /// columns.
    view_layout: Option<ViewLayout<R::Model>>,
    /// The resource's blocks on its screens.
    pub(super) screens: crate::Screens<R::Model>,
    /// What a plugin and the application change, in the order they do.
    pub(super) changes: Vec<Arc<Changes<R::Model>>>,
}

/// A record page's columns and values, and the table that reads them.
pub(super) type ViewLayout<M> = (Option<form::Columns>, Vec<EntrySpec>, TableSpec<M>);

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    pub(super) fn new(around: &Around<'_>) -> Self {
        let changes = changes_of::<R>(around.adjusted);
        let name = short_name(std::any::type_name::<R>());
        // `#[navis::resource]` writes the `SLUG` it makes from the name when there is none.
        let slug = R::SLUG.unwrap_or_default().to_owned();
        let mut relations = R::declared();
        for rows in relations.iter_mut().filter_map(|relation| relation.rows.as_mut()) {
            let related = around.declared_by(rows.model);
            Arc::make_mut(rows).relations = related;
        }
        let (created, edited) = (R::fields(), R::update_fields());
        let (creates, edits) = (created.is_some(), edited.is_some());
        let (fields, apart) = joined(created, edited);
        let choices: Vec<(&str, Vec<&'static str>)> = fields
            .iter()
            .flatten()
            .filter_map(|field| match &field.kind {
                form::probe::ValueShape::Choice(values) => Some((field.name, values.clone())),
                _ => None,
            })
            .collect();
        let table = Changes::table(&changes, described_table::<R>(Table::generated(relations.clone())))
            .finished()
            .checked()
            .mark_choices(&choices);
        let form =
            fields.map(|fields| checked_form::<R>(fields, apart, &relations, &changes).borrow_marks(table.columns()));
        assert!(
            form.is_some() || changes.iter().all(|changes| changes.form.is_none()),
            "Navis: `adjust` changes the form of `{name}`, which has none: it names no input struct"
        );
        let shelves = form.as_ref().map(|form| form.shelves(&slug)).unwrap_or_default();
        let table = table.on_disks(&shelves);
        let actions = checked_actions::<R>(Changes::actions(&changes, R::actions(Actions::new())), &shelves);
        // A resource's one input gives it both forms; it may go without either.
        let (creates, edits) = (creates && actions.create, edits && actions.edit);
        if let Some(form) = &form {
            check_unsent::<R>(form, creates, edits);
            check_withheld::<R>(form, creates, edits);
        }
        check_cells::<R>(&table, form.as_ref(), edits);
        if let Some(import) = &table.import {
            assert!(
                !import.adds || (form.is_some() && creates),
                "Navis: the table of `{name}` has `.import_csv(..)`, which fills the form for a new record, and it has none"
            );
            if let Some(by) = import.by {
                let field = form
                    .as_ref()
                    .is_some_and(|form| form.names().any(|name| name == by.name));
                assert!(
                    edits && field,
                    "Navis: the import of `{name}` matches its rows by `{}`, which needs a form for a record with a field of that name",
                    by.name
                );
            }
        }
        check_replicate::<R>(&actions, creates);
        let named = R::relations(Relations::generated(relations.clone())).finished();
        let related_layout = named.layout_asked();
        let lists = named.lists();
        let view = R::view(RecordView::generated(relations.clone())).finished();
        check_view_style::<R>(view.style_asked(), form.is_some());
        check_window::<R>("form", form.as_ref().and_then(FormSpec::window_asked));
        check_window::<R>("record", view.window_asked());
        let view_layout = view
            .named()
            .or_else(|| form.as_ref().map(FormSpec::entries))
            .map(|(columns, entries)| {
                let names: Vec<&'static str> = entries.iter().map(|entry| entry.name).collect();
                let table = table
                    .clone()
                    .for_record(&names)
                    .money_as(&form.as_ref().map(FormSpec::money_fields).unwrap_or_default());
                (columns, entries, view.dress(table))
            });
        guard_titles(&table, form.as_ref(), view_layout.as_ref());
        Self {
            info: Info {
                slug,
                label: Changes::last(&changes, |changes| changes.label.as_ref())
                    .unwrap_or_else(|| R::LABEL.map_or_else(|| words(<R::Model as Model>::META.name), str::to_owned)),
                plural: Changes::last(&changes, |changes| changes.plural.as_ref())
                    .unwrap_or_else(|| R::PLURAL_LABEL.map_or_else(|| words(name), str::to_owned)),
                icon: R::ICON,
                group: R::GROUP,
                sort: R::SORT,
                under: R::UNDER,
                in_menu: R::IN_MENU,
                in_search: R::IN_SEARCH,
                resource: TypeId::of::<R>(),
                model: TypeId::of::<R::Model>(),
                model_name: <R::Model as Model>::META.name,
                morph: <R::Model as Model>::META.morph,
            },
            table,
            form,
            creates,
            edits,
            actions,
            facts: OnceLock::new(),
            borrowed: OnceLock::new(),
            relations,
            lists,
            related_layout,
            view_place: view.place(),
            view_window: view.window_asked().cloned(),
            view_labels: view.label_default(),
            view_style: view.style_asked(),
            view_empty: view.empty_asked(),
            view_layout,
            screens: R::screens(crate::Screens::default()),
            changes,
        }
    }

    /// Whether the user may do `operation`: its [`answer`](Self::answer), without the reason.
    pub(super) async fn allows(&self, request: &Request, operation: Operation<'_, R::Model>) -> laravel::Result<bool> {
        Ok(self.answer(request, operation).await?.allowed())
    }

    /// What the last change that says who may, else the resource itself, answers about
    /// `operation`, asked once a request for each record.
    pub(super) async fn answer(
        &self,
        request: &Request,
        operation: Operation<'_, R::Model>,
    ) -> laravel::Result<Answer> {
        let (name, key) = match &operation {
            Operation::ViewAny => ("view_any", String::new()),
            Operation::View(record) => ("view", list::key_of(*record)),
            Operation::Create => ("create", String::new()),
            Operation::Update(record) => ("update", list::key_of(*record)),
            Operation::Delete(record) => ("delete", list::key_of(*record)),
        };
        let question = format!("{}::{name}", std::any::type_name::<R>());
        match Changes::rights(&self.changes) {
            Some(rights) => crate::answers::answer(request, &question, key, rights(request, operation)).await,
            None => crate::answers::answer(request, &question, key, R::allows(request, operation)).await,
        }
    }

    /// The related lists under `record`: each the relation's own query, and, when the list
    /// creates records, what ties a new one to `record`.
    pub(super) fn bases(
        &self,
        request: &Request,
        record: &R::Model,
        resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> laravel::Result<Vec<ListBase>> {
        let title = R::title(record);
        self.lists
            .iter()
            .filter_map(|list| {
                let relation = self.relations.iter().find(|relation| relation.name == list.relation)?;
                let query = relation.query.as_ref()?.downcast_ref::<RelatedQuery<R::Model>>()?;
                let tie = crate::relation::tie(resources, &self.info, relation);
                let filled = |tie: Tie<'_>| Fill {
                    foreign_key: tie.foreign_key,
                    value: value_of(record, tie.owner.map(|owner| owner.name)),
                    kind: tie.kind,
                };
                let mut fill = tie
                    .filter(|tie| {
                        let child = tie.child;
                        list.create && child.has_form() && tie.columns().all(|column| child.has_field(column))
                    })
                    .map(filled);
                let mut moves = match (tie, &relation.narrows) {
                    (Some(tie), Some(narrows)) if list.attach || list.detach => {
                        narrows.downcast_ref::<Narrows<R::Model>>().map(|narrows| Moves {
                            tie: filled(tie),
                            owner: tie.owner,
                            own: narrows(record, true),
                            others: narrows(record, false),
                        })
                    }
                    _ => None,
                };
                // Who may not fill the field that ties a new record to this one doesn't create it
                // from the list, which fills it, nor moves one here or away.
                if let Some(tie) = tie.filter(|_| fill.is_some() || moves.is_some()) {
                    match tie.child.withheld_fields(request) {
                        Ok(withheld) if tie.columns().any(|column| withheld.contains(&column)) => {
                            (fill, moves) = (None, None);
                        }
                        Ok(_) => {}
                        Err(error) => return Some(Err(error)),
                    }
                }
                let links = relation
                    .links
                    .as_ref()
                    .and_then(|links| links.downcast_ref::<Linking<R::Model>>())
                    .map(|links| AttachBy::Links(bound_links(links, record)))
                    .or(moves.map(AttachBy::Moves));
                Some(Ok(ListBase {
                    list: list.clone(),
                    title: title.clone(),
                    query: query(record),
                    left_out: tie
                        .map(|tie| tie.foreign_key)
                        .or_else(|| crate::relation::many_back(resources, &self.info, relation)),
                    fill,
                    links,
                }))
            })
            .collect()
    }

    /// The resource's table with what a list of records asks for: its columns, order and rows.
    pub(super) async fn picked_table(
        &self,
        request: &Request,
        asked: &crate::block::Records,
    ) -> laravel::Result<TableSpec<R::Model>> {
        let facts = self.facts().await?;
        let shape = self.shape(request, &self.table).await?;
        // With those the user isn't allowed, whose rules go with them: the list leaves them out.
        let shown = shape.known_columns();
        let mut columns: Vec<ColumnSpec<R::Model>> = Vec::new();
        for pick in asked.columns.iter().flatten() {
            let found: Vec<_> = shown.iter().filter(|column| pick.is(column)).collect();
            // Without a row, a table made from the model doesn't know its columns yet.
            if found.is_empty() && (self.table.is_named() || facts.is_some()) {
                crate::block::mistake(&format!(
                    "Navis: a `RecordList` of `{}` shows the column `{}`, which its table doesn't have",
                    self.info.plural,
                    pick.name()
                ));
            }
            for column in found {
                if columns.iter().all(|taken| taken.name != column.name) {
                    columns.push((*column).clone());
                }
            }
        }
        let mut table = self.table.clone().for_list(columns, asked.sort, asked.per_page);
        if !asked.footers {
            table = table.without_footers();
        }
        // The list may leave out the column it is sorted by, and its rule with it.
        table.default_sort = table.default_sort.filter(|(name, _)| !shape.withholds(name));
        Ok(table)
    }

    /// `table`, the resource's or one made of it, as the user of `request` gets it.
    pub(super) async fn shape<'a>(
        &'a self,
        request: &Request,
        table: &'a TableSpec<R::Model>,
    ) -> laravel::Result<Shape<'a, R::Model>> {
        let withheld = self.withheld(request, table)?;
        Ok(Shape::new(table, self.facts().await?, withheld))
    }

    /// What `table` leaves out for the user of `request`.
    pub(super) fn withheld(&self, request: &Request, table: &TableSpec<R::Model>) -> laravel::Result<Withheld> {
        let borrowed = self
            .borrowed
            .get()
            .ok_or_else(|| laravel::Error::msg("Navis: a table is read before the panel started"))?;
        let mut withheld = table.withheld(request, borrowed)?;
        if !table.row_groups.is_empty() {
            let mut details = Vec::new();
            for detail in self.details() {
                if !detail.rules.let_in(request)? {
                    details.push(detail.name);
                }
            }
            table.withhold_groups(&mut withheld, &self.fields_withheld(request)?, &details);
        }
        Ok(withheld)
    }

    /// The form's fields the user of `request` isn't allowed.
    pub(super) fn fields_withheld(&self, request: &Request) -> laravel::Result<WithheldFields> {
        self.form
            .as_ref()
            .map_or_else(|| Ok(WithheldFields::default()), |form| form.withheld(request))
    }

    /// What the input struct of the form for `record` gets of the record itself: for the fields
    /// `withheld` from the user, but a `Sometimes`, which left out keeps what the record has; and
    /// for the fields `sent`, as the form would send them with nothing changed.
    pub(super) async fn carried(
        &self,
        request: &Request,
        (form, record): (&FormSpec<R::Model>, &R::Model),
        withheld: &WithheldFields,
        sent: &[&'static str],
        seen: Seen<'_>,
    ) -> laravel::Result<StartValues> {
        let (mut values, rows, others) = self
            .database_values(request, (form, record), withheld, sent, seen)
            .await?;
        // What the resource's `edit` starts the form with: all of it for a field the form sends,
        // and what is no column's for one kept from the user.
        if !(others.is_empty() && sent.is_empty())
            && let Some(start) = R::edit_values(request, record).await?
        {
            let wanted = |name: &str| sent.contains(&name) || others.contains(&name);
            values.extend(start.into_iter().filter(|(name, _)| wanted(name)));
        }
        // The rows of a has-many are its records as they are, whatever `edit` answers.
        for (name, rows) in rows {
            if values.contains_key(&name) || sent.contains(&name.as_str()) {
                values.insert(name, rows);
            }
        }
        Ok(values)
    }

    /// What the database has for the fields `sent` and those kept from the user: the values of
    /// columns and relations, the rows of has-many fields, and the names of the fields that are
    /// neither.
    pub(super) async fn database_values(
        &self,
        request: &Request,
        (form, record): (&FormSpec<R::Model>, &R::Model),
        withheld: &WithheldFields,
        sent: &[&'static str],
        seen: Seen<'_>,
    ) -> laravel::Result<(StartValues, StartValues, Vec<&'static str>)> {
        let (mut values, mut others) = form.carried(record, |field| {
            sent.contains(&field.name) || (withheld.has(field.name) && !field.sometimes)
        });
        let asked = |name: &str| sent.contains(&name) || withheld.has(name);
        for relation in self.relations.iter().filter(|relation| asked(relation.name)) {
            let Some(linker) = relation.linker::<R::Model>() else {
                continue;
            };
            let Related::Model { model, .. } = relation.related else {
                continue;
            };
            if let Ok(Some(related)) = of_model(seen.resources, model) {
                let linked = (linker.linked)(record, related.keeps(request, None).await?).await?;
                values.insert(relation.name.to_owned(), linked.into());
                others.retain(|name| *name != relation.name);
            }
        }
        let rows = self.own_rows(request, record, asked, seen.resources).await?;
        others.retain(|name| !rows.contains_key(*name));
        Ok((values, rows, others))
    }

    /// What the user's form of `record` sends with nothing changed, but for what the resource's
    /// `edit` puts there.
    pub(super) async fn drawn(
        &self,
        request: &Request,
        (form, record): (&FormSpec<R::Model>, &R::Model),
        reader: Reader<'_>,
    ) -> laravel::Result<Vec<crate::routes::DrawnField>> {
        let withheld = self.fields_withheld(request)?;
        let sent = form.sent_unchanged(&withheld);
        let seen = Seen {
            resources: &reader.panel.resources,
            visible: reader.visible,
        };
        let (values, rows, _) = self
            .database_values(request, (form, record), &withheld, &sent, seen)
            .await?;
        let value = |name: &str| rows.get(name).or_else(|| values.get(name));
        let fields = sent.into_iter().filter_map(|name| Some((name, value(name)?)));
        let fields = fields.map(|(name, value)| crate::routes::DrawnField {
            name,
            boxes: form::typed(form, name, value, &reader.names(), reader.zone),
            is_flag: value.is_boolean(),
        });
        Ok(fields.collect())
    }

    /// Every table the resource reads records with: its own, and its record page's.
    pub(super) fn tables(&self) -> impl Iterator<Item = &TableSpec<R::Model>> {
        std::iter::once(&self.table).chain(self.view_layout.as_ref().map(|(_, _, table)| table))
    }

    /// The values the record's page names.
    pub(super) fn details(&self) -> impl Iterator<Item = &EntrySpec> {
        self.view_layout.iter().flat_map(|(_, entries, _)| entries)
    }

    /// The records of `base` the user sees, as `table` shows them at `state`;
    /// see [`AnyResource::related_list`]. The resource's own table is the same with all of them
    /// and nothing left out.
    pub(super) async fn table_of(
        &self,
        table: &TableSpec<R::Model>,
        (request, base): (&Request, Builder<R::Model>),
        left_out: Option<&'static str>,
        limits: Limits,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<TableView> {
        let shape = self.shape(request, table).await?.without(left_out);
        // A card shows its one record, whatever the list of such records opens with.
        let state = &match limits.one {
            true => state.clone(),
            false => seen_filters(&shape, shape.clean(state, cx), cx),
        };
        let records = Records {
            handle: self,
            request,
            base,
            one: limits.one,
        };
        let (page, tabs) = records.page(&shape, state, cx).await?;
        // A card's record has no actions: only whether it may be changed is asked.
        let allowed = |spec: &&Spec<R::Model>| !limits.one && (limits.delete || !deletes(spec));
        let mut rights = Vec::with_capacity(page.rows.len());
        // Whoever sees a row may download it, where the table offers that.
        let downloads = table.export && limits.bulk;
        // For each bulk action, whether it may run on some row, or the first reason why not.
        let mut bulk: Vec<Option<Answer>> = vec![None; self.actions.bulk.len()];
        for row in &page.rows {
            let title = R::title(row);
            let mut actions = Vec::new();
            for spec in self.actions.row.iter().filter(allowed) {
                let answer = self.may_run(request, spec, row).await?;
                if !refusal::is_plain(&answer) {
                    actions.push(self.button(Kind::Row, spec, Some(&title), &answer, cx));
                }
            }
            let mut selectable = downloads;
            let mut select_refused = None;
            for (at, spec) in self.actions.bulk.iter().enumerate() {
                if !limits.bulk || !allowed(&spec) {
                    continue;
                }
                let answer = self.may_run(request, spec, row).await?;
                if answer.allowed() {
                    selectable = true;
                    bulk[at] = Some(answer);
                } else if let Some(reason) = refusal::reason(&answer) {
                    select_refused.get_or_insert_with(|| cx.i18n.get(cx.lang, &reason, &[]));
                    bulk[at].get_or_insert(answer);
                }
            }
            let edit = if limits.edit {
                self.may_edit(request, row).await?
            } else {
                refusal::no()
            };
            rights.push(RowRights {
                edit: edit.allowed(),
                edit_refused: refusal::reason(&edit).map(|reason| cx.i18n.get(cx.lang, &reason, &[])),
                view: self.actions.view && self.allows(request, Operation::View(row)).await?,
                title,
                actions,
                selectable,
                select_refused: select_refused.filter(|_| !selectable),
            });
        }
        let bulk: Vec<ActionButton> = self
            .actions
            .bulk
            .iter()
            .zip(bulk)
            .filter_map(|(spec, answer)| Some(self.button(Kind::Bulk, spec, None, &answer?, cx)))
            .collect();
        let many = many_values(&shape, &page.rows, cx);
        let titles = page_titles(request, &shape, &page.rows, &many, cx).await?;
        let filters = if limits.one {
            HashMap::new()
        } else {
            relation_filters(request, &shape, state, &self.info.slug, cx).await?
        };
        let related = list::PageRelated { titles, many, filters };
        let mut view = list::view(&shape, &page, &rights, &bulk, &related, state, cx);
        view.tabs = tabs;
        if !limits.one {
            view.grouping = shape.grouping(state, cx, |group| seen_group(group, cx));
            let titles = group_titles(request, &shape, &page.rows, state, cx).await?;
            shape.head_groups(&mut view, &page, &titles, state, cx);
        }
        if limits.bulk {
            view.matching = list::Matching::of(&page, self.actions.bulk_limit, cx);
            view.export_selected_url = table.export.then(|| format!("{}/export", cx.url));
        }
        if limits.order {
            self.move_rows(request, (&shape, state), (&page, &mut view), cx).await?;
        }
        // A card only shows its record.
        if !limits.one {
            self.edit_cells(request, &shape, &page.rows, &mut view, cx)?;
        }
        Ok(view.with_pictures().await)
    }

    /// Gives the table `view` the controls of the columns edited in their cells, and the cells of
    /// `records`, its rows, what those start with: where the user may change the record, and its
    /// form sends the field.
    fn edit_cells(
        &self,
        request: &Request,
        shape: &Shape<'_, R::Model>,
        records: &[R::Model],
        view: &mut TableView,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<()> {
        let editable = shape.columns().into_iter().filter(|column| column.editable);
        let mut editable: Vec<&ColumnSpec<R::Model>> = editable.collect();
        let Some(form) = self.form.as_ref().filter(|_| !editable.is_empty()) else {
            return Ok(());
        };
        let withheld = form.withheld(request)?;
        editable.retain(|column| !withheld.has(&column.name));
        let (names, zone) = (cx.names(), cx.zone);
        let formats = crate::format::Formats::new(cx.lang);
        let field = crate::kind::FieldContext {
            name: "",
            lang: cx.lang,
            i18n: cx.i18n,
            formats: &formats,
            zone,
            now: cx.now,
        };
        let conditions = form.conditions(true, &withheld);
        let waits = editable
            .iter()
            .any(|column| conditions.iter().any(|condition| condition.field == column.name));
        for (row, record) in view.rows.iter_mut().zip(records).filter(|(row, _)| row.editable) {
            let hidden = if waits {
                form.hidden_for(record, &withheld, &names, zone)
            } else {
                Vec::new()
            };
            for cell in &mut row.cells {
                let here = editable.iter().any(|column| column.name == cell.name);
                if here && !hidden.iter().any(|field| *field == cell.name) {
                    cell.edit = Some(cell::CellEdit {
                        url: format!("{}/{}/_cells/{}", cx.url, list::encode_segment(&row.key), cell.name),
                        value: form.cell_value(record, &cell.name, &field),
                    });
                }
            }
        }
        let controls = editable.iter().filter_map(|column| {
            let label = names.field(&column.name, column.label.as_deref());
            form.cell_control(&column.name, label, &names, zone)
        });
        view.controls = controls.collect();
        Ok(())
    }

    /// Every action of the resource: its row and bulk actions and its form's fields' actions.
    pub(super) fn every_action(&self) -> impl Iterator<Item = &Spec<R::Model>> {
        let fields = self
            .form
            .iter()
            .flat_map(|form| form.affixes())
            .map(|affix| &affix.spec);
        self.actions.row.iter().chain(&self.actions.bulk).chain(fields)
    }

    /// The action of this kind at `slug`.
    pub(super) fn spec(&self, kind: Kind, slug: &str) -> Option<&Spec<R::Model>> {
        let specs = match kind {
            Kind::Row => &self.actions.row,
            Kind::Bulk => &self.actions.bulk,
        };
        specs.iter().find(|spec| spec.slug() == slug)
    }

    /// Whether the user of `request` may run `spec` on `record`: its `allowed` and the policy
    /// allow it. The reason either refuses with is the answer's only when the other doesn't
    /// refuse plainly: it is for who could run it but for that.
    pub(super) async fn may_run(
        &self,
        request: &Request,
        spec: &Spec<R::Model>,
        record: &R::Model,
    ) -> laravel::Result<Answer> {
        let allowed = spec.allows(request, record)?;
        if refusal::is_plain(&allowed) {
            return Ok(allowed);
        }
        let policy = match &spec.gate {
            Gate::Permission(Permission::Update) => self.answer(request, Operation::Update(record)).await?,
            Gate::Permission(Permission::Delete) => self.answer(request, Operation::Delete(record)).await?,
            // A copy is a new record, made by someone who sees the record it copies.
            Gate::Permission(Permission::Replicate) => self.may_copy(request, record).await?,
            Gate::Policy(asks) => {
                // The action's own policy method, one per action.
                let question = format!("{:p}", Arc::as_ptr(asks).cast::<()>());
                crate::answers::answer(request, &question, list::key_of(record), asks(request, record)).await?
            }
        };
        Ok(refusal::both(allowed, policy))
    }

    /// Whether the user of `request` may change `record` in its form, when the resource has one.
    pub(super) async fn may_edit(&self, request: &Request, record: &R::Model) -> laravel::Result<Answer> {
        if !self.edits {
            return Ok(refusal::no());
        }
        self.answer(request, Operation::Update(record)).await
    }

    /// Whether the user of `request` may delete `record`, when the resource offers it.
    pub(super) async fn may_delete(&self, request: &Request, record: &R::Model) -> laravel::Result<Answer> {
        if !self.actions.delete {
            return Ok(refusal::no());
        }
        self.answer(request, Operation::Delete(record)).await
    }

    /// Whether the user of `request` may make a copy of `record`: a copy is a new record, made
    /// by someone who sees the record it copies.
    pub(super) async fn may_copy(&self, request: &Request, record: &R::Model) -> laravel::Result<Answer> {
        if !self.creates {
            return Ok(refusal::no());
        }
        Ok(refusal::both(
            self.answer(request, Operation::Create).await?,
            self.answer(request, Operation::View(record)).await?,
        ))
    }

    /// Whether the user of `request` may run a form's field action, for `record` or, without
    /// one, in the form for a new record: where the policy's `create` allows it and, when the
    /// action names a policy, its `policy_for_new` too. An action allowed by a policy about a
    /// record, with nothing to ask without one, is not allowed there.
    pub(super) async fn may_run_in_form(
        &self,
        request: &Request,
        spec: &Spec<R::Model>,
        record: Option<&R::Model>,
    ) -> laravel::Result<Answer> {
        if let Some(record) = record {
            return self.may_run(request, spec, record).await;
        }
        let own = match (&spec.gate, &spec.gate_new) {
            (Gate::Permission(Permission::Delete | Permission::Replicate), _) | (Gate::Policy(_), None) => {
                return Ok(refusal::no());
            }
            (_, Some(asks)) => Some(asks),
            (Gate::Permission(_), None) => None,
        };
        let create = self.answer(request, Operation::Create).await?;
        match own {
            Some(asks) if !refusal::is_plain(&create) => Ok(refusal::both(create, asks(request).await?)),
            _ => Ok(create),
        }
    }

    /// The buttons of the fields' actions the user may run, put in their fields.
    pub(super) async fn affix_buttons(
        &self,
        request: &Request,
        form: &FormSpec<R::Model>,
        record: Option<&R::Model>,
        sections: &mut [SectionView],
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let title = record.map_or_else(|| self.info.new_title(reader.i18n, reader.lang), R::title);
        // The question names the record as a row's does: `:title`, `:label` and `:plural`.
        let args = [
            ("title", title),
            ("label", self.info.label(reader.i18n, reader.lang).to_lowercase()),
            ("plural", self.info.plural(reader.i18n, reader.lang).to_lowercase()),
        ];
        let withheld = self.fields_withheld(request)?;
        // A field the user isn't allowed isn't there to have a button, nor a reason why not.
        for affix in form.affixes().iter().filter(|affix| !withheld.has(affix.field)) {
            let spec = &affix.spec;
            let answer = self.may_run_in_form(request, spec, record).await?;
            if refusal::is_plain(&answer) {
                continue;
            }
            let view = form::AffixView {
                refused: refusal::reason(&answer).map(|reason| reader.i18n.get(reader.lang, &reason, &[])),
                slug: spec.slug(),
                label: reader.i18n.get(reader.lang, &spec.label, &[]),
                icon: spec.icon,
                confirm: spec
                    .confirm
                    .as_deref()
                    .map(|question| reader.i18n.get(reader.lang, question, &args)),
                explain: spec
                    .explain
                    .as_deref()
                    .filter(|_| spec.confirm.is_some())
                    .map(|text| reader.i18n.get(reader.lang, text, &args)),
                color: spec.color.as_str(),
            };
            let field = sections
                .iter_mut()
                .flat_map(|section| section.fields.iter_mut())
                .find(|field| field.name == affix.field);
            if let Some(field) = field {
                if affix.prefix {
                    field.prefix_action = Some(view);
                } else {
                    field.suffix_action = Some(view);
                }
            }
        }
        Ok(())
    }

    /// The records with these keys that exist, each once, as (key, record), in the order of
    /// `keys`, read with one query, and how many of the keys name no record: one that isn't a key,
    /// or a record already gone.
    pub(super) async fn records(
        &self,
        request: &Request,
        keys: &[String],
    ) -> laravel::Result<(Vec<(String, R::Model)>, u64)> {
        let mut parsed: Vec<<R::Model as Model>::Key> = Vec::new();
        let mut gone = 0_u64;
        for text in keys {
            match R::parse_key(text) {
                Some(key) if !parsed.contains(&key) => parsed.push(key),
                Some(_) => {}
                None => gone += 1,
            }
        }
        if parsed.is_empty() {
            return Ok((Vec::new(), gone));
        }
        let asked = parsed.len();
        let key = <R::Model as Model>::META.key.name();
        let found = R::scoped(request)
            .await?
            .filter(laravel::db::col(key).is_in(parsed))
            .get()
            .await?;
        gone += (asked - found.len().min(asked)) as u64;
        let mut records: Vec<(String, R::Model)> = found
            .into_iter()
            .map(|record| (list::key_of(&record), record))
            .collect();
        records.sort_by_key(|(key, _)| keys.iter().position(|sent| sent == key).unwrap_or(usize::MAX));
        Ok((records, gone))
    }

    /// The button of `spec` for `record` (none for a bulk action), in `cx`'s language: disabled,
    /// with the reason, when `answer` refuses it.
    pub(super) fn button(
        &self,
        kind: Kind,
        spec: &Spec<R::Model>,
        title: Option<&str>,
        answer: &Answer,
        cx: &ViewContext<'_>,
    ) -> ActionButton {
        let mut args = vec![
            ("label", self.info.label(cx.i18n, cx.lang).to_lowercase()),
            ("plural", self.info.plural(cx.i18n, cx.lang).to_lowercase()),
        ];
        if let Some(title) = title {
            args.push(("title", title.to_owned()));
        }
        ActionButton {
            url: format!("{}/{}/{}", cx.url, kind.path(), spec.slug()),
            label: cx.i18n.get(cx.lang, &spec.label, &[]),
            icon: spec.icon,
            color: spec.color.as_str(),
            // A bulk action's `:count` is the number selected, which the script fills in.
            confirm: spec
                .confirm
                .as_deref()
                .filter(|_| spec.form.is_none())
                .map(|question| cx.i18n.get(cx.lang, question, &args)),
            explain: spec
                .explain
                .as_deref()
                .filter(|_| spec.confirm.is_some() && spec.form.is_none())
                .map(|text| cx.i18n.get(cx.lang, text, &args)),
            asks: spec.form.is_some(),
            leaves: spec.form.is_some() && spec.place == Place::Page,
            shown: spec.shown.map(crate::action::Shown::as_str),
            delete: is_delete(spec),
            refused: refusal::reason(answer).map(|reason| cx.i18n.get(cx.lang, &reason, &[])),
        }
    }

    /// The record with this key when the user may change it: `None` when there is no such record
    /// or no form, a 403 when the policy refuses.
    pub(super) async fn editable(&self, request: &Request, key: &str) -> laravel::Result<Option<R::Model>> {
        if !self.edits {
            return Ok(None);
        }
        let Some(record) = self.find(request, key).await? else {
            return Ok(None);
        };
        let answer = self.may_edit(request, &record).await?;
        if !answer.allowed() {
            return Err(refusal::error(&answer));
        }
        Ok(Some(record))
    }

    /// What a form that isn't `record`'s own, a copy's or an action's, starts with in place of the
    /// record's encrypted values: nothing for each, when the user may not change the record and so
    /// doesn't read them in its form.
    pub(super) async fn kept_back(&self, request: &Request, record: &R::Model) -> laravel::Result<StartValues> {
        if self.allows(request, Operation::Update(record)).await? {
            return Ok(StartValues::new());
        }
        Ok(crate::encrypted::each(record, &serde_json::Value::Null))
    }

    /// What an action's form starts with in place of `record`'s values: those [`kept_back`](Self::kept_back),
    /// and nothing for a column kept from the user, nor for a field of `form` that waits for one:
    /// what it holds would tell the other's value.
    pub(super) async fn kept_from_action(
        &self,
        request: &Request,
        form: &FormSpec<R::Model>,
        record: &R::Model,
    ) -> laravel::Result<StartValues> {
        let mut kept = self.kept_back(request, record).await?;
        let names = self.columns_withheld(request).await?;
        kept.extend(names.into_iter().map(|name| (name.to_owned(), serde_json::Value::Null)));
        // In the form's order, so a chain goes whole.
        for wait in form.waits(false, &WithheldFields::default()) {
            if kept.contains_key(wait.other) {
                kept.insert(wait.field.to_owned(), serde_json::Value::Null);
            }
        }
        Ok(kept)
    }

    /// The model's columns the resource's table or form keeps from the user of `request`.
    pub(super) async fn columns_withheld(&self, request: &Request) -> laravel::Result<Vec<&'static str>> {
        let shape = self.shape(request, &self.table).await?;
        let fields = self.fields_withheld(request)?;
        let columns = <R::Model as Model>::META.columns.iter().map(|column| column.name);
        Ok(columns
            .filter(|name| shape.withholds(name) || fields.has(name))
            .collect())
    }

    /// The record with this key among those the user of `request` sees; `None` when there is
    /// none, or it isn't theirs to see.
    pub(super) async fn find(&self, request: &Request, key: &str) -> laravel::Result<Option<R::Model>> {
        let Some(key) = R::parse_key(key) else {
            return Ok(None);
        };
        let name = <R::Model as Model>::META.key.name();
        R::scoped(request)
            .await?
            .filter(laravel::db::col(name).eq(key))
            .first()
            .await
    }
}

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    /// The query of this model that a related list was given with its type erased.
    pub(super) fn base_of(&self, base: Box<dyn Any + Send>) -> laravel::Result<Builder<R::Model>> {
        base.downcast().map(|base| *base).map_err(|_| self.foreign_base())
    }

    pub(super) fn foreign_base(&self) -> laravel::Error {
        laravel::Error::msg(format!(
            "Navis: a related list of `{}` was given another model's records",
            self.info.plural
        ))
    }

    /// What saving `record` did: for another form's picker, the record as it offers it.
    pub(super) async fn saved_for(
        &self,
        request: &Request,
        record: &R::Model,
        picking: Option<&form::Picker>,
    ) -> laravel::Result<Saved> {
        let picked = match picking {
            Some(picker) => Some(self.offered_as(request, record, picker).await?),
            None => None,
        };
        Ok(Saved::Done(list::key_of(record), picked))
    }

    /// The file fields of the form for a record, when `editing`, or for a new record, for one
    /// request.
    pub(super) fn uploads(&self, removed: Removed, editing: bool, withheld: &WithheldFields) -> Uploads {
        let Some(form) = &self.form else {
            return Uploads::new(Vec::new(), removed.fields, removed.files);
        };
        let mut unsent = form.unsent(editing, withheld);
        unsent.extend(removed.hidden);
        Uploads::new(form.shelves(&self.info.slug), removed.fields, removed.files)
            .without(unsent)
            .withholding(withheld.names())
    }

    /// The files the fields hold now, with where they can be opened.
    pub(super) async fn stored_files(&self, form: &FormSpec<R::Model>, sections: &mut [SectionView]) {
        let shelves = form.shelves(&self.info.slug);
        for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
            let Some(shelf) = shelves.iter().find(|shelf| shelf.field == field.name) else {
                continue;
            };
            if field.control == "files" {
                for path in stored_paths(Some(cell::CellValue::Json(field.items.clone()))) {
                    field.files.push(FileView::of(&path, &shelf.disk).await);
                }
            } else if !field.value.is_empty() {
                field.file = Some(FileView::of(&field.value, &shelf.disk).await);
            }
        }
    }

    /// The record with this key on its own page: read once, with what its columns of
    /// relations show, its values laid out as the resource, its form or its table says. `None`
    /// when there is no such record among those the user sees, or no such page; a 403 when the
    /// policy doesn't let the user read it.
    pub(super) async fn record_page(
        &self,
        request: &Request,
        key: &str,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Option<DrawnRecord>> {
        if !self.actions.view {
            return Ok(None);
        }
        let Some(parsed) = R::parse_key(key) else {
            return Ok(None);
        };
        let table = self.view_layout.as_ref().map_or(&self.table, |(_, _, table)| table);
        let shape = self.shape(request, table).await?;
        let withheld = self.fields_withheld(request)?;
        let state = ListState::default();
        let parent = (&self.info, self.relations.as_slice());
        let related = relation_query::<R::Model>(request, &shape, &state, parent, true, cx).await?;
        let name = <R::Model as Model>::META.key.name();
        let base = R::scoped(request).await?.filter(laravel::db::col(name).eq(parsed));
        let page = list::first(base, &shape, &state, related).await?;
        let Some(record) = page.rows.first() else {
            return Ok(None);
        };
        let answer = self.answer(request, Operation::View(record)).await?;
        if !answer.allowed() {
            return Err(refusal::error(&answer));
        }
        let mut drawn = DrawnRecord {
            title: R::title(record),
            sections: Vec::new(),
            editable: self.may_edit(request, record).await?,
            deletable: self.may_delete(request, record).await?,
            lists: self.bases(request, record, &cx.panel.resources)?,
            form: None,
            record: Box::new(record.clone()),
        };

        // The edit form, every control disabled, in place of the values, when asked for.
        let style = self.view_style.unwrap_or(cx.panel.view_style);
        let reader = Reader {
            i18n: cx.i18n,
            lang: cx.lang,
            zone: cx.zone,
            panel: cx.panel,
            visible: cx.visible,
            sent: None,
            tied: None,
        };
        if style == crate::record_view::ViewStyle::DisabledForm
            && let Some(form) = &self.form
        {
            // A page to read: without what the table or the page keeps from the user, too.
            let own = self.shape(request, &self.table).await?;
            let mut more: Vec<&'static str> = form.names().filter(|name| own.withholds(name)).collect();
            for entry in self.details() {
                if !entry.rules.let_in(request)? {
                    more.push(entry.name);
                }
            }
            let withheld = form.with_waiting(withheld.and(more));
            let mut sections = form::view(form, &withheld, Some(record), &reader.names(), cx.zone);
            self.fill_pickers(request, form, Some(record), None, &mut sections, reader)
                .await?;
            self.fill_rows(request, RowsFrom::Read(record), &mut sections, reader)
                .await?;
            self.stored_files(form, &mut sections).await;
            drawn.form = Some(sections);
            return Ok(Some(drawn));
        }

        let many = many_values(&shape, &page.rows, cx);
        let titles = page_titles(request, &shape, &page.rows, &many, cx).await?;
        let rights = [RowRights {
            title: drawn.title.clone(),
            edit: false,
            edit_refused: None,
            view: false,
            actions: Vec::new(),
            selectable: false,
            select_refused: None,
        }];
        let related = list::PageRelated {
            titles,
            many,
            filters: HashMap::new(),
        };
        let shown = list::view(&shape, &page, &rights, &[], &related, &state, cx);
        let shown = shown.with_pictures().await;
        let mut cells: HashMap<String, cell::Cell> = shown
            .rows
            .into_iter()
            .next()
            .map(|row| row.cells.into_iter().map(|cell| (cell.name.clone(), cell)).collect())
            .unwrap_or_default();
        let names = cx.names();
        let hide_empty = self.view_empty.unwrap_or(cx.panel.view_empty) == crate::record_view::Empty::Hide;

        let Some((columns, entries, _)) = &self.view_layout else {
            // Without a layout: the table's columns, under their headings.
            let entries = shown
                .columns
                .iter()
                .filter_map(|header| {
                    let cell = cells.remove(&header.name)?;
                    (!(cell.empty && hide_empty))
                        .then(|| crate::record_view::cell_entry(header.label.clone(), "1", cell))
                })
                .collect();
            drawn.sections.push(EntrySection {
                entries,
                ..EntrySection::default()
            });
            return Ok(Some(drawn));
        };

        // What the form shows of the record, for the fields drawn as their kind asks.
        let mut fields: HashMap<&'static str, form::FieldView> = HashMap::new();
        if let Some(form) = &self.form {
            let mut sections = form::view(form, &WithheldFields::default(), Some(record), &names, cx.zone);
            self.stored_files(form, &mut sections).await;
            self.fill_rows(request, RowsFrom::Read(record), &mut sections, reader)
                .await?;
            fields.extend(
                sections
                    .into_iter()
                    .flat_map(|section| section.fields)
                    .map(|field| (field.name, field)),
            );
        }
        let form_columns = columns.map(form::Columns::count);
        let mut sections = vec![EntrySection {
            columns: form_columns,
            ..EntrySection::default()
        }];
        // The columns of the section the values are in, for a fieldset that sets none.
        let mut section_columns = form_columns;
        for entry in entries {
            let parts = &entry.parts;
            if entry.section.is_some() || parts.tab.is_some() || parts.fieldset.is_some() {
                let section = entry.section.as_ref();
                if parts.tab.is_some() {
                    section_columns = form_columns;
                }
                if let Some(section) = section {
                    section_columns = section.columns.map(form::Columns::count).or(form_columns);
                }
                let fieldset = parts.fieldset.as_ref();
                sections.push(EntrySection {
                    tab: parts.tab.as_ref().map(|tab| form::PartView::of(tab, &names)),
                    heading: section.map(|section| names.text(&section.heading)),
                    description: section
                        .and_then(|section| section.description.as_deref())
                        .map(|text| names.text(text)),
                    columns: fieldset
                        .and_then(|fieldset| fieldset.columns)
                        .map(form::Columns::count)
                        .or(section_columns),
                    collapsible: section.is_some_and(|section| section.collapsible),
                    collapsed: section.is_some_and(|section| section.collapsed),
                    aside: section.is_some_and(|section| section.aside),
                    legend: fieldset.map(|fieldset| names.text(&fieldset.legend)),
                    entries: Vec::new(),
                });
            }
            // Laid out as the form, a morph-to's two fields are one value, where its key is.
            let morph = self.morph_of(entry.name).filter(|_| entry.of_field);
            if morph.is_some_and(|(_, kind, key)| entry.name == kind && entries.iter().any(|entry| entry.name == key)) {
                continue;
            }
            // Not for this user: by the value's own rule, the table's column's, or, laid out as the
            // form, its field's. One the form shows by a value they don't get would tell it.
            let kept_back = match morph {
                Some((_, kind, key)) => withheld.has(kind) || withheld.has(key),
                None if entry.of_field => withheld.has(entry.name),
                None => withheld.waits(entry.name),
            };
            if kept_back || shape.withholds(entry.name) || !entry.rules.let_in(request)? {
                continue;
            }
            let label = match (morph, &entry.label) {
                (Some((relation, ..)), None) => names.field(relation, None),
                _ => names.field(entry.name, entry.label.as_deref()),
            };
            let span = crate::record_view::span_of(entry.span, entry.wide);
            let field = fields.remove(entry.name);
            // A password never shows; a field the form shows only on a condition, only then.
            if let Some(field) = &field {
                let hidden = field.when.as_ref().is_some_and(|when| !when.starts_shown());
                if field.control == "password" || hidden {
                    continue;
                }
            }
            // A many-to-many the form links shows its records, as a table's column of them does.
            let linked = self
                .form
                .as_ref()
                .is_some_and(|form| form.link_fields().contains(&entry.name));
            let shown = match field {
                Some(mut field)
                    if !linked
                        && morph.is_none()
                        && !entry.as_cell
                        && crate::record_view::FIELD_KINDS.contains(&field.control) =>
                {
                    if field.control == "rows" {
                        field.write_rows(&crate::format::Formats::new(names.lang));
                    }
                    Some(crate::record_view::field_entry(entry.name, label, span, field))
                }
                _ => shape
                    .columns()
                    .into_iter()
                    .find(|column| column.shows(entry.name))
                    .and_then(|column| cells.remove(column.name.as_ref()))
                    .map(|cell| crate::record_view::cell_entry(label, span, cell)),
            };
            // A value with a placeholder of its own shows it, unless it says otherwise.
            let hide = match entry.empty {
                Some(empty) => empty == crate::record_view::Empty::Hide,
                None => hide_empty && entry.placeholder.is_none(),
            };
            if shown.as_ref().is_some_and(|shown| shown.empty && hide) {
                continue;
            }
            if let (Some(shown), Some(section)) = (shown, sections.last_mut()) {
                section.entries.push(shown.dressed(entry, self.view_labels, &names));
            }
        }
        // A run with nothing to show goes, but a tab it starts stays, for the runs after it.
        // One none of whose runs has anything for the user goes too.
        let mut in_tab = false;
        for section in sections.iter_mut().rev() {
            in_tab |= !section.entries.is_empty();
            if section.tab.is_some() && !std::mem::take(&mut in_tab) {
                section.tab = None;
            }
        }
        sections.retain(|section| !section.entries.is_empty() || section.tab.is_some());
        drawn.sections = sections;
        Ok(Some(drawn))
    }

    /// The listed morph-to one of whose columns is `name`: its name, and the columns that hold
    /// what its record is and its key.
    fn morph_of(&self, name: &str) -> Option<(&'static str, &'static str, &'static str)> {
        self.relations.iter().find_map(|relation| match relation.kind {
            RelationKind::MorphTo { type_column, id_column } if [type_column, id_column].contains(&name) => {
                Some((relation.name, type_column, id_column))
            }
            _ => None,
        })
    }

    /// What is known about the columns, asking the table for one row the first time.
    pub(super) async fn facts(&self) -> laravel::Result<Option<&Facts>> {
        if self.facts.get().is_none()
            && let Some(row) = R::query().first().await?
        {
            // Another request may have got here first; either answer is the same.
            let _ = self.facts.set(Facts::learn(&row));
        }
        Ok(self.facts.get())
    }
}
