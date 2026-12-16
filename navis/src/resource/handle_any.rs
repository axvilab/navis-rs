//! How a resource answers the routes: `AnyResource` for every resource.

use super::*;

impl<R: Queries + Access + Writes + Relating> AnyResource for Handle<R> {
    fn info(&self) -> &Info {
        &self.info
    }

    fn relations(&self) -> &[RelationSpec] {
        &self.relations
    }

    fn sorted_aggregates(&self) -> Vec<&'static str> {
        self.table.sorted_aggregates()
    }

    fn has_policy(&self) -> bool {
        R::HAS_POLICY || Changes::rights(&self.changes).is_some()
    }

    fn learn_title(&self) -> Boxed<'_, ()> {
        Box::pin(crate::title::learn::<R::Model>())
    }

    fn check_columns(&self, panel: crate::form::Columns) {
        let plural = &self.info.plural;
        if let Some(form) = &self.form {
            form.check_columns(panel, &format!("`{plural}`'s form"));
        }
        for spec in self.actions.row.iter().chain(&self.actions.bulk) {
            if let Some(form) = &spec.form {
                form.check_columns(panel, &format!("the form of `{plural}`'s action “{}”", spec.label));
            }
        }
    }

    fn check_users(&self, panel: crate::user::UserType) {
        let plural = &self.info.plural;
        for (function, user) in R::users() {
            user.check(panel, &format!("`{plural}`'s `{function}`"));
        }
        for spec in self.every_action() {
            for user in &spec.users {
                user.check(panel, &format!("`{plural}`'s action “{}”", spec.label));
            }
        }
        for user in self.screens.users() {
            user.check(panel, &format!("`{plural}`'s `screens`"));
        }
        for tab in &self.table.tabs {
            for user in &tab.users {
                user.check(panel, &format!("`{plural}`'s tab “{}”", tab.label));
            }
        }
        let table = self
            .table
            .rules()
            .map(|(item, rules)| (format!("the `allowed` of `{plural}`'s {item}"), rules));
        let fields = self.form.iter().flat_map(FormSpec::rules);
        let fields = fields.map(|(name, rules)| (format!("the `allowed` of `{plural}`'s field `{name}`"), rules));
        let details = self.details().map(|entry| {
            (
                format!("the `allowed` of `{plural}`'s detail `{}`", entry.name),
                &entry.rules,
            )
        });
        for (what, rules) in table.chain(fields).chain(details) {
            for user in rules.users() {
                user.check(panel, &what);
            }
        }
    }

    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(self.allows(request, Operation::ViewAny))
    }

    fn count<'a>(&'a self, request: &'a Request) -> Boxed<'a, u64> {
        Box::pin(async move { R::scoped(request).await?.count().await })
    }

    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let every = Limits {
                edit: true,
                delete: true,
                order: true,
                bulk: true,
                one: false,
            };
            self.table_of(&self.table, (request, R::query()), None, every, state, cx)
                .await
        })
    }

    fn record_list<'a>(
        &'a self,
        request: &'a Request,
        asked: &'a crate::block::Records,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let base = match &asked.query {
                None => R::query(),
                Some(query) => query.downcast_ref::<Builder<R::Model>>().cloned().ok_or_else(|| {
                    laravel::Error::msg(format!(
                        "Navis: a `RecordList` of `{}` was given another model's records",
                        self.info.plural
                    ))
                })?,
            };
            let table = self.picked_table(request, asked).await?;
            let limits = Limits {
                edit: true,
                delete: true,
                order: false,
                bulk: false,
                one: false,
            };
            let mut view = self
                .table_of(&table, (request, base), None, limits, &ListState::default(), cx)
                .await?;
            view.manager = None;
            view.pagination = None;
            // The others may be there: none of those asked for is.
            if let (Some(empty), Some(_)) = (&mut view.empty, &asked.query) {
                empty.description = String::new();
            }
            Ok(view)
        })
    }

    fn related_list<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        left_out: Option<&'static str>,
        limits: Limits,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let Ok(base) = base.downcast::<Builder<R::Model>>() else {
                return Err(laravel::Error::msg(format!(
                    "Navis: a related list of `{}` was given another model's records",
                    self.info.plural
                )));
            };
            self.table_of(&self.table, (request, *base), left_out, limits, state, cx)
                .await
        })
    }

    fn matching<'a>(
        &'a self,
        request: &'a Request,
        related: Option<(Box<dyn Any + Send>, Option<&'static str>)>,
        address: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<list::Matched>> {
        Box::pin(async move {
            let (base, left_out) = match related {
                None => (R::query(), None),
                Some((base, left_out)) => match base.downcast::<Builder<R::Model>>() {
                    Ok(base) => (*base, left_out),
                    Err(_) => {
                        return Err(laravel::Error::msg(format!(
                            "Navis: a related list of `{}` was given another model's records",
                            self.info.plural
                        )));
                    }
                },
            };
            if !self.table.counted {
                return Ok(None);
            }
            let shape = self.shape(request, &self.table).await?.without(left_out);
            let asked = ListState::from_query(address.split_once('?').map_or("", |(_, query)| query));
            let state = seen_filters(&shape, shape.clean(&asked, cx), cx);
            if state.url(cx.here) != address {
                return Ok(None);
            }
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, &state, parent, true, cx).await?;
            let scoped = R::scoped_from(request, base).await?;
            let scoped = shape.in_tab(scoped, &state, request).await?;
            let query = list::query(scoped, &shape, &state, &related, cx);
            let found = list::matched(query, &shape, &state, related.sort, self.actions.bulk_limit).await?;
            Ok(Some(found))
        })
    }

    fn lists(&self) -> &[ListSpec] {
        &self.lists
    }

    fn related_layout(&self) -> Option<crate::relation::RelatedLayout> {
        self.related_layout
    }

    fn related_count<'a>(&'a self, request: &'a Request, base: &(dyn Any + Send)) -> Boxed<'a, u64> {
        let base = base.downcast_ref::<Builder<R::Model>>().cloned();
        Box::pin(async move {
            let Some(base) = base else {
                return Err(laravel::Error::msg(format!(
                    "Navis: a related list of `{}` was given another model's records",
                    self.info.plural
                )));
            };
            R::scoped_from(request, base).await?.count().await
        })
    }

    fn opens_narrowed(&self) -> bool {
        self.table.opens_narrowed()
    }

    fn counted(&self) -> bool {
        self.table.counted
    }

    fn remembers(&self, panel: Option<bool>) -> bool {
        self.table.remembers(panel)
    }

    fn reopened<'a>(
        &'a self,
        request: &'a Request,
        asked: &'a ListState,
        left: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let left = ListState::from_query(left);
            let state = seen_filters(&shape, shape.fitting(&left, cx), cx);
            // The plain table, when that is how the user left it; not what is left once nothing
            // they had set is there any more.
            let gone = state.is_plain() && !left.is_plain();
            Ok((!gone && !shape.says(asked)).then(|| state.url(cx.url)))
        })
    }

    fn borrow_rules(&self, resources: &BTreeMap<String, Arc<dyn AnyResource>>) {
        let lent = |(model, column): (TypeId, &'static str)| {
            let related = of_model(resources, model).ok().flatten()?;
            let rules = related.column_rules(column);
            (!rules.is_empty()).then_some(((model, column), rules))
        };
        let columns = self.tables().flat_map(TableSpec::columns);
        let borrowed = columns.filter_map(ColumnSpec::borrowed).filter_map(lent).collect();
        let _ = self.borrowed.set(borrowed);
    }

    fn column_rules(&self, column: &str) -> Rules {
        self.table
            .spec(column)
            .map(|column| column.rules.clone())
            .unwrap_or_default()
    }

    fn withheld_fields(&self, request: &Request) -> laravel::Result<Vec<&'static str>> {
        Ok(self.fields_withheld(request)?.names().to_vec())
    }

    fn morph_fields(&self) -> Vec<(&'static str, &'static str)> {
        self.form.as_ref().map(FormSpec::morph_fields).unwrap_or_default()
    }

    fn stand_ins<'a>(&'a self, request: &'a Request, key: Option<&'a str>, seen: Seen<'a>) -> Boxed<'a, StartValues> {
        Box::pin(async move {
            let withheld = self.fields_withheld(request)?;
            let Some(form) = self.form.as_ref().filter(|_| !withheld.names().is_empty()) else {
                return Ok(StartValues::new());
            };
            let Some(key) = key else {
                return Ok(form.stand_ins(&withheld));
            };
            // Without the record, or the right to change it, the save itself says so.
            let Some(record) = self.editable(request, key).await? else {
                return Ok(StartValues::new());
            };
            self.carried(request, (form, &record), &withheld, &[], seen).await
        })
    }

    fn cell_column<'a>(&'a self, request: &'a Request, name: &'a str) -> Boxed<'a, Option<&'static str>> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let withheld = self.fields_withheld(request)?;
            let shown = shape
                .columns()
                .iter()
                .any(|column| column.editable && column.name == name);
            let mut fields = self.form.iter().flat_map(FormSpec::names);
            Ok(fields.find(|field| shown && *field == name && !withheld.has(field)))
        })
    }

    fn move_row<'a>(
        &'a self,
        request: &'a Request,
        base: Option<Box<dyn Any + Send>>,
        key: &'a str,
        to: &'a RowPlace,
    ) -> Boxed<'a, Moved> {
        Box::pin(self.row_moved(request, base, key, to))
    }

    fn form_of_record<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        seen: Seen<'a>,
    ) -> Boxed<'a, Option<StartValues>> {
        Box::pin(async move {
            let (Some(form), Some(record)) = (&self.form, self.editable(request, key).await?) else {
                return Ok(None);
            };
            let withheld = self.fields_withheld(request)?;
            let sent = form.sent_unchanged(&withheld);
            Ok(Some(
                self.carried(request, (form, &record), &withheld, &sent, seen).await?,
            ))
        })
    }

    fn refuses_tie(&self, field: &str, detached: bool) -> Option<String> {
        refuses_tie::<R>(self.form.as_ref(), self.edits, (field, detached))
    }

    fn picked_lines<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        keys: &'a [String],
        lock: bool,
    ) -> Boxed<'a, Vec<Record>> {
        Box::pin(async move {
            let key = <R::Model as Model>::META.key.name();
            if lock {
                // By their keys alone, in one order: the query below may join what no database
                // locks, and what it reads is then what the last to change them left.
                self.among(R::query(), None, keys)
                    .order_by(laravel::db::col(key))
                    .lock_for_update()
                    .get()
                    .await?;
            }
            let offered = self.offered(request, picker).await?;
            let lines = self.among(offered, None, keys).get().await?;
            Ok(lines.into_iter().map(|line| Box::new(line) as Record).collect())
        })
    }

    fn line_value(&self, line: &Record, column: &str) -> String {
        let line = line.downcast_ref::<R::Model>();
        line.map(|line| value_of(line, Some(column))).unwrap_or_default()
    }

    fn has_field(&self, name: &str) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| form.names().any(|field| field == name))
    }

    fn lists_of<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> Boxed<'a, Option<ListsOf>> {
        Box::pin(async move {
            if !self.actions.view && self.form.is_none() {
                return Ok(None);
            }
            let Some(record) = self.find(request, key).await? else {
                return Ok(None);
            };
            let viewable = self.actions.view && self.allows(request, Operation::View(&record)).await?;
            let editable = self.edits && self.allows(request, Operation::Update(&record)).await?;
            if !viewable && !editable {
                return Err(laravel::abort(403));
            }
            Ok(Some(ListsOf {
                lists: self.bases(request, &record, resources)?,
                viewable,
                editable,
                record: Arc::new(record),
            }))
        })
    }

    fn holds<'a>(&'a self, request: &'a Request, base: Box<dyn Any + Send>, keys: &'a [String]) -> Boxed<'a, bool> {
        Box::pin(async move {
            let Ok(base) = base.downcast::<Builder<R::Model>>() else {
                return Err(laravel::Error::msg(format!(
                    "Navis: a related list of `{}` was given another model's records",
                    self.info.plural
                )));
            };
            let mut parsed = Vec::with_capacity(keys.len());
            for key in keys {
                let Some(key) = R::parse_key(key) else {
                    return Ok(false);
                };
                parsed.push(key);
            }
            // By the table's name too: a many-to-many's query joins the join table.
            let meta = <R::Model as Model>::META;
            let column = laravel::db::col(format!("{}.{}", meta.table, meta.key.name()));
            let found = R::scoped_from(request, *base)
                .await?
                .filter(column.is_in(parsed))
                .get()
                .await?;
            let found: HashSet<String> = found.iter().map(list::key_of).collect();
            Ok(keys.iter().all(|key| found.contains(key)))
        })
    }

    fn takes(&self, handler: Handler<'_>) -> crate::parent::Takes {
        match handler {
            Handler::Named(name) => {
                let needs = R::needs();
                crate::parent::Takes::of(
                    needs
                        .iter()
                        .filter(|(function, _)| *function == name)
                        .map(|(_, need)| need),
                )
            }
            Handler::Action(kind, slug) => {
                crate::parent::Takes::of(self.spec(kind, slug).into_iter().flat_map(|spec| &spec.needs))
            }
            Handler::Field(field, slug) => crate::parent::Takes::of(
                self.form
                    .as_ref()
                    .and_then(|form| form.affix_of(field, slug))
                    .into_iter()
                    .flat_map(|spec| &spec.needs),
            ),
        }
    }

    fn check_needs(&self, resources: &BTreeMap<String, Arc<dyn AnyResource>>) {
        let plural = &self.info.plural;
        let actions = self
            .every_action()
            // The built-in delete takes what `destroy` takes, which is checked by its name.
            .filter(|spec| !is_delete(spec))
            .flat_map(|spec| {
                spec.needs
                    .iter()
                    .map(|need| (format!("`{plural}`'s action “{}”", spec.label), *need))
            });
        // Deleting a record from the rows of its parent's form gives `destroy` that parent.
        let of_rows = |model: TypeId| {
            let mut parents = resources.values().filter(|parent| parent.info().model == model);
            parents.any(|parent| {
                let mut written = parent.relations().iter().filter(|relation| relation.rows.is_some());
                written.any(
                    |relation| matches!(relation.related, Related::Model { model, .. } if model == self.info.model),
                )
            })
        };
        let given = |function: &str, need: &crate::parent::Need| {
            function == "destroy" && matches!(need, crate::parent::Need::Parent { model, .. } if of_rows(*model))
        };
        let named = R::needs()
            .into_iter()
            .filter(|(function, need)| !given(function, need))
            .map(|(function, need)| (format!("`{plural}`'s `{function}`"), need));
        for (what, need) in named.chain(actions) {
            crate::parent::check(
                need,
                &what,
                (&self.info, self.creates && self.form.is_some()),
                resources,
            );
        }
    }

    fn choose_columns<'a>(&'a self, request: &'a Request, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            Ok(Arranged::new(&self.table, shape.columns(), kept).apply(sent))
        })
    }

    fn export<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        keys: Option<&'a [String]>,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>> {
        Box::pin(async move {
            if !self.table.export {
                return Ok(None);
            }
            let shape = self.shape(request, &self.table).await?;
            let state = match keys {
                None => seen_filters(&shape, shape.clean(state, cx), cx),
                // The records are named: of the list only its order.
                Some(_) => {
                    let order = ListState {
                        sort: state.sort.clone(),
                        group: state.group.clone(),
                        ..ListState::default()
                    };
                    seen_filters(&shape, order, cx)
                }
            };
            let hidden = cx.i18n.get(cx.lang, "Hidden", &[]);
            let mut related = HashMap::new();
            for column in shape.columns() {
                let (show, many) = match (&column.relation, &column.many) {
                    _ if column.morph.is_some() => (None, None),
                    (Some(relation), _) => (relation.show, None),
                    (None, Some(many)) => {
                        let seen = seen_model(cx, many.related);
                        (None, Some(seen.map(|related| (many.reader(), related.key_field()))))
                    }
                    (None, None) => continue,
                };
                let (group, hidden) = (None, hidden.clone());
                related.insert(
                    column.name.to_string(),
                    export::Related {
                        group,
                        show,
                        hidden,
                        many,
                        kinds: Vec::new(),
                    },
                );
            }
            let mut lookups = Vec::new();
            for (at, group) in related_groups(&shape, cx).into_iter().enumerate() {
                let shows = shows_of(&group.columns);
                lookups.push(group.resource.titles(request, group.owner, shows).await?);
                for column in group.columns {
                    if let Some(found) = related.get_mut(column.name.as_ref()) {
                        found.group = Some(at);
                    }
                }
                for column in group.morphs {
                    if let Some(found) = related.get_mut(column.name.as_ref()) {
                        let info = group.resource.info();
                        found.kinds.push((info.morph, info.label(cx.i18n, cx.lang), at));
                    }
                }
            }
            let (headings, columns) = export::columns(&shape, related, cx);
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, &state, parent, false, cx).await?;
            let mut scoped = shape.in_tab(R::scoped(request).await?, &state, request).await?;
            if let Some(keys) = keys {
                let keys: Vec<_> = keys.iter().filter_map(|key| R::parse_key(key)).collect();
                let meta = <R::Model as Model>::META;
                scoped = scoped.filter(laravel::db::col(format!("{}.{}", meta.table, meta.key.name())).is_in(keys));
            }
            let query = related.loaded(list::query(scoped, &shape, &state, &related, cx));
            let (name, direction) = shape.order(&state);
            let query = shape.by_group(query, &state, related.sort.as_ref());
            // In groups the rows aren't in the order of one column, after whose value a chunk starts.
            let sort = related.sort.or_else(|| {
                let own = || laravel::db::col(format!("{}.{name}", <R::Model as Model>::META.table));
                shape.group(&state).map(|_| own())
            });
            let rows = list::in_chunks(query, (name.to_owned(), direction), sort, export::CHUNK);
            let date = cx.zone.to_datetime(cx.now).date();
            let name = format!("{}-{date}.csv", self.info.slug);
            Ok(Some(export::download(name, &headings, columns, lookups, rows)))
        })
    }

    fn searches(&self) -> bool {
        // Which columns a generated table searches only a row tells.
        !self.table.is_named()
            || self
                .table
                .columns()
                .iter()
                .any(|column| column.searchable == Some(true))
    }

    fn search<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        limit: usize,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<crate::SearchResult>> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, state, parent, false, cx).await?;
            // A few more than are shown, for those the policy hides.
            let rows =
                list::search_first(R::scoped(request).await?, &shape, state, &related, cx, limit as u64 * 3).await?;
            let mut results = Vec::new();
            for row in &rows {
                if results.len() == limit {
                    break;
                }
                if !self.allows(request, Operation::View(row)).await? {
                    continue;
                }
                let key = list::key_of(row);
                let url = match list::view_url(cx.url, &key).filter(|_| self.actions.view) {
                    Some(url) => url,
                    None if self.edits && self.allows(request, Operation::Update(row)).await? => {
                        format!("{}/{}/edit", cx.url, list::encode_segment(&key))
                    }
                    // No page of its own: the table, as its search shows the record.
                    None => state.url(cx.url),
                };
                let mut result = crate::SearchResult::new(R::title(row), url).icon(self.info.icon);
                result.description = R::description(row);
                results.push(result);
            }
            Ok(results)
        })
    }

    fn has_form(&self) -> bool {
        self.form.is_some()
    }

    fn titles<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: Vec<&'static str>,
    ) -> Boxed<'a, TitleLookup> {
        Box::pin(async move {
            let query = R::scoped(request).await?;
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            let lookup: TitleLookup = Arc::new(move |values| {
                let query = query.clone();
                let shows = shows.clone();
                Box::pin(async move {
                    let rows = related_rows(query, by, values).await?;
                    Ok(rows
                        .iter()
                        .map(|row| (value_of(row, Some(by)), titled::<R>(row, &shows, false, false)))
                        .collect())
                })
            });
            Ok(lookup)
        })
    }

    fn records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: &'a [&'static str],
        values: Vec<laravel::db::Value<'static>>,
    ) -> Boxed<'a, HashMap<String, Titled>> {
        Box::pin(async move {
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            let rows = related_rows(R::scoped(request).await?, by, values).await?;
            let mut records = HashMap::with_capacity(rows.len());
            for row in &rows {
                // A policy call for each record, no query: the cell leads only where the user may go.
                let edit = self.edits && self.allows(request, Operation::Update(row)).await?;
                let view = self.actions.view && self.allows(request, Operation::View(row)).await?;
                records.insert(value_of(row, Some(by)), titled::<R>(row, shows, edit, view));
            }
            Ok(records)
        })
    }

    fn look(&self, column: &str) -> Option<Look<'_>> {
        self.table.spec(column).map(ColumnSpec::look)
    }

    fn keeps<'a>(
        &'a self,
        request: &'a Request,
        search: Option<(&'a str, &'a crate::i18n::Names<'a>)>,
    ) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let mut kept = R::scoped(request).await?;
            if let Some((term, names)) = search {
                let shape = self.shape(request, &self.table).await?;
                // `db::any` of nothing matches no row: nothing is found.
                kept = kept.filter(laravel::db::any(shape.search(term, names)));
            }
            // Named with its table: a many-to-many's query joins another that may have the column.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(kept.select_column(key)))
        })
    }

    fn keeps_picked<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let kept = self.among(R::scoped(request).await?, None, keys).select_column(key);
            // Named with its table, as `keeps` is.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(kept))
        })
    }

    fn keeps_offered<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
    ) -> Boxed<'a, laravel::db::Condition> {
        Box::pin(async move {
            let meta = <R::Model as Model>::META;
            let key = meta.key.name();
            let offered = self.offered(request, picker).await?.select_column(key);
            // Named with its table, as `keeps` is.
            Ok(laravel::db::col(format!("{}.{key}", meta.table)).is_in(offered))
        })
    }

    fn key_field(&self) -> &'static str {
        let meta = <R::Model as Model>::META;
        meta.columns
            .iter()
            .find(|field| field.name == meta.key.name())
            .map_or(meta.key.name(), |field| field.field)
    }

    fn aggregate_value<'a>(
        &'a self,
        request: &'a Request,
        (foreign_key, kind): PointsBack,
        function: Function,
        column: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr> {
        Box::pin(async move {
            use laravel::db::{self, col};
            let scoped = R::scoped(request).await?;
            let mut rows = db::table(db::sub(scoped.clone(), RELATED))
                .filter(col(format!("{RELATED}.{foreign_key}")).eq(col(outer)));
            if let Some((column, kind)) = kind {
                rows = rows.filter(col(format!("{RELATED}.{column}")).eq(kind));
            }
            let value = col(format!("{RELATED}.{column}"));
            let value = match function {
                // A row without related records shows a total of 0, so it sorts as 0: the sum
                // runs over its values and one 0, from any row of the related records (when
                // there are none at all, every row is empty alike).
                Function::Sum => {
                    let values = rows.select([value.alias(SUMMED)]);
                    let zero = db::table(db::sub(scoped, RELATED))
                        .select([db::raw!("0").alias(SUMMED)])
                        .limit(1);
                    return Ok(db::expr(db::union_all([values, zero]).select([col(SUMMED).sum()])));
                }
                Function::Max => value.max(),
                Function::Min => value.min(),
                Function::Avg => value.avg(),
            };
            Ok(db::expr(rows.select([value])))
        })
    }

    fn seen_keys<'a>(&'a self, request: &'a Request) -> Boxed<'a, Builder> {
        Box::pin(async move {
            let key = <R::Model as Model>::META.key.name();
            Ok(R::scoped(request).await?.select_column(key))
        })
    }

    fn found<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: Option<&'static str>,
        term: &'a str,
        names: &'a crate::i18n::Names<'a>,
    ) -> Boxed<'a, Builder> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let conditions = match show {
                Some(column) => shape.search_column(column, term, names),
                None => shape.search(term, names),
            };
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            // `db::any` of nothing matches no row: nothing is found.
            Ok(R::scoped(request)
                .await?
                .filter(laravel::db::any(conditions))
                .select_column(by))
        })
    }

    fn picked<'a>(&'a self, request: &'a Request, owner: Option<Owner>, keys: &'a [String]) -> Boxed<'a, Builder> {
        Box::pin(async move {
            let by = owner.map_or(<R::Model as Model>::META.key.name(), |owner| owner.name);
            Ok(self.among(R::scoped(request).await?, owner, keys).select_column(by))
        })
    }

    fn picked_records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<Owner>,
        keys: &'a [String],
    ) -> Boxed<'a, Vec<Offered>> {
        Box::pin(async move {
            let rows = self.among(R::scoped(request).await?, owner, keys).get().await?;
            let by = owner.map(|owner| owner.name);
            Ok(rows.iter().map(|row| offered::<R>(row, by, None)).collect())
        })
    }

    fn sort_value<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr> {
        Box::pin(async move {
            use laravel::db::{self, col};
            let by = owner.unwrap_or(<R::Model as Model>::META.key.name());
            // Under a name of its own, so a relation to the same table compares the right rows.
            let rows = db::table(db::sub(R::scoped(request).await?, RELATED));
            Ok(db::expr(
                rows.filter(col(format!("{RELATED}.{by}")).eq(col(outer)))
                    .select([col(format!("{RELATED}.{show}"))])
                    .limit(1),
            ))
        })
    }

    fn place(&self, editing: bool) -> Place {
        self.form.as_ref().map_or(Place::Page, |form| form.place(editing))
    }

    fn window(&self, of: WindowOf) -> Option<&crate::Window> {
        match of {
            WindowOf::Form => self.form.as_ref().and_then(FormSpec::window_asked),
            WindowOf::Record => self.view_window.as_ref(),
        }
    }

    fn form_guards(&self) -> (Option<bool>, Option<bool>) {
        self.form.as_ref().map(FormSpec::guards).unwrap_or_default()
    }

    fn after_save(&self, editing: bool) -> Option<form::AfterSave> {
        self.form.as_ref().and_then(|form| form.after_save(editing))
    }

    fn creates_another(&self) -> bool {
        self.form.as_ref().is_some_and(FormSpec::creates_another)
    }

    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, Answer> {
        Box::pin(async move {
            if !self.creates {
                return Ok(refusal::no());
            }
            self.answer(request, Operation::Create).await
        })
    }

    fn has_screen(&self, which: crate::screen::Which) -> bool {
        !self.screens.of(which).is_empty()
    }

    fn screen<'a>(
        &'a self,
        which: crate::screen::Which,
        record: Option<&'a Record>,
        request: &'a Request,
    ) -> Boxed<'a, Option<crate::screen::Placed>> {
        Box::pin(async move {
            let screen = self.screens.of(which);
            if screen.is_empty() {
                return Ok(None);
            }
            // The blocks' closures take their arguments as a page does, from the request's parts
            // with the visit's context.
            let page = ErasedPage::current(request)?;
            let Some(crate::page::KeptParts(parts)) = request.extension::<crate::page::KeptParts>() else {
                return Err(laravel::Error::msg(
                    "Navis: a resource's screen is drawn only from the panel's routes",
                ));
            };
            let record = record.and_then(|record| record.downcast_ref::<R::Model>());
            // Each closure gets the request's parts with the page's context, about a copy of the
            // record of its own, which a `RecordContext` takes.
            let placed = screen
                .placed(|| {
                    let mut parts = parts.clone();
                    let page = match record {
                        Some(record) => page.clone().about(Box::new(record.clone())),
                        None => page.clone(),
                    };
                    parts.extensions.insert(page);
                    parts
                })
                .await?;
            Ok(Some(placed))
        })
    }

    fn badge(&self, cx: &ErasedPage) -> Boxed<'static, Option<crate::block::Badge>> {
        Box::pin(R::menu_badge(cx))
    }

    fn record_actions<'a>(
        &'a self,
        request: &'a Request,
        record: &'a Record,
        may_delete: bool,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<ActionButton>> {
        Box::pin(async move {
            let offered = |spec: &&Spec<R::Model>| spec.on_record && !is_delete(spec) && (may_delete || !deletes(spec));
            let Some(record) = record.downcast_ref::<R::Model>() else {
                return Ok(Vec::new());
            };
            let title = R::title(record);
            let mut buttons = Vec::new();
            for spec in self.actions.row.iter().filter(offered) {
                let answer = self.may_run(request, spec, record).await?;
                if !refusal::is_plain(&answer) {
                    buttons.push(self.button(Kind::Row, spec, Some(&title), &answer, cx));
                }
            }
            Ok(buttons)
        })
    }

    fn may_run_on<'a>(&'a self, request: &'a Request, asked: &'a [(String, String)]) -> Boxed<'a, Vec<Answer>> {
        Box::pin(async move {
            let mut keys: Vec<String> = asked.iter().map(|(_, key)| key.clone()).collect();
            keys.sort();
            keys.dedup();
            let records: HashMap<String, R::Model> = self.records(request, &keys).await?.0.into_iter().collect();
            let mut answers = Vec::with_capacity(asked.len());
            for (slug, key) in asked {
                answers.push(match (self.spec(Kind::Row, slug), records.get(key)) {
                    (Some(spec), Some(record)) => self.may_run(request, spec, record).await?,
                    _ => refusal::no(),
                });
            }
            Ok(answers)
        })
    }

    fn sees<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move { Ok(self.find(request, key).await?.is_some()) })
    }

    fn record_rights<'a>(&'a self, request: &'a Request, record: &'a Record) -> Boxed<'a, (Answer, Answer)> {
        Box::pin(async move {
            let Some(record) = record.downcast_ref::<R::Model>() else {
                return Ok((refusal::no(), refusal::no()));
            };
            Ok((
                self.may_edit(request, record).await?,
                self.may_delete(request, record).await?,
            ))
        })
    }

    fn any_record(&self, record: &(dyn Any + Send + Sync)) -> Option<crate::AnyRecord> {
        let record = record.downcast_ref::<R::Model>()?;
        Some(crate::AnyRecord {
            resource: self.info.slug.clone(),
            key: list::key_of(record),
            title: R::title(record),
            morph: self.info.morph,
            record: Arc::new(record.clone()),
        })
    }

    fn record_for_page<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Option<(Record, String)>> {
        Box::pin(async move {
            let Some(record) = self.find(request, key).await? else {
                return Ok(None);
            };
            let answer = self.answer(request, Operation::View(&record)).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            let title = R::title(&record);
            Ok(Some((Box::new(record) as Record, title)))
        })
    }

    fn may_update<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            if !self.edits {
                return Ok(false);
            }
            match self.find(request, key).await? {
                Some(record) => self.allows(request, Operation::Update(&record)).await,
                None => Ok(false),
            }
        })
    }

    fn may_view_record<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            if !self.actions.view {
                return Ok(false);
            }
            match self.find(request, key).await? {
                Some(record) => self.allows(request, Operation::View(&record)).await,
                None => Ok(false),
            }
        })
    }

    fn picker(
        &self,
        request: &Request,
        field: &str,
        defaults: form::PickerDefaults,
        given: Option<&str>,
    ) -> laravel::Result<Option<form::Picker>> {
        let Some(form) = self.form.as_ref() else {
            return Ok(None);
        };
        let withheld = form.withheld(request)?;
        Ok(form.picker(field, defaults, given).filter(|_| !withheld.has(field)))
    }

    fn waits(&self, request: &Request, editing: bool) -> laravel::Result<Vec<form::Wait>> {
        let Some(form) = self.form.as_ref() else {
            return Ok(Vec::new());
        };
        Ok(form.waits(editing, &form.withheld(request)?))
    }

    fn action_waits(&self, kind: Kind, slug: &str) -> Vec<form::Wait> {
        self.spec(kind, slug)
            .and_then(|spec| spec.form.as_ref())
            .map(|form| form.waits(false, &WithheldFields::default()))
            .unwrap_or_default()
    }

    fn picker_fields(&self, request: &Request) -> laravel::Result<Vec<&'static str>> {
        let Some(form) = self.form.as_ref() else {
            return Ok(Vec::new());
        };
        let withheld = form.withheld(request)?;
        let mut fields = form.picker_fields();
        fields.retain(|field| !withheld.has(field));
        Ok(fields)
    }

    fn records_filter(&self, request: &Request, name: &str) -> laravel::Result<Option<(TypeId, Option<Owner>)>> {
        let withheld = self.withheld(request, &self.table)?;
        let filter = self.table.filters.iter().find(|filter| filter.name == name);
        let Some(filter) = filter.filter(|filter| !withheld.has_filter(filter)) else {
            return Ok(None);
        };
        if !matches!(filter.shape, FilterShape::Records) {
            return Ok(None);
        }
        Ok(filter.relation.as_ref().and_then(|relation| match relation {
            FilterRelation::BelongsTo { related, owner, .. } => Some((*related, *owner)),
            FilterRelation::Many { related, .. } => Some((*related, None)),
            FilterRelation::Morph { .. } => None,
        }))
    }

    fn pick<'a>(&'a self, request: &'a Request, asked: Pick<'a>) -> Boxed<'a, Picked> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let mut query = R::scoped(request).await?;
            if let Some(narrow) = asked.narrowing.and_then(form::Narrowing::of::<R::Model>) {
                query = narrow(query);
            }
            if !asked.search.is_empty() {
                // `db::any` of nothing matches no row: a table that searches nothing finds nothing.
                query = query.filter(laravel::db::any(shape.search(asked.search, &asked.names)));
            }
            let query = list::ordered(&shape, &ListState::default(), query);
            let offset = asked.page.saturating_sub(1).saturating_mul(PICK_PAGE);
            let mut rows = query.offset(offset).limit(PICK_PAGE + 1).get().await?;
            let more = rows.len() as u64 > PICK_PAGE;
            rows.truncate(PICK_PAGE as usize);
            let mut records = Vec::with_capacity(rows.len());
            for record in &rows {
                records.push(
                    self.offered_record(request, record, asked.owner, asked.title, asked.editable)
                        .await?,
                );
            }
            Ok(Picked { records, more })
        })
    }

    fn offer<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        current: Option<&'a str>,
    ) -> Boxed<'a, Offering> {
        Box::pin(async move {
            let query = self.offered(request, picker).await?;
            if query.clone().count().await? <= PRELOAD {
                let shape = self.shape(request, &self.table).await?;
                let rows = list::ordered(&shape, &ListState::default(), query).get().await?;
                let mut all = Vec::with_capacity(rows.len());
                for record in &rows {
                    all.push(self.offered_as(request, record, picker).await?);
                }
                return Ok(Offering {
                    current: current
                        .and_then(|value| all.iter().find(|record| record.key == value))
                        .map(|record| Offered {
                            key: record.key.clone(),
                            title: record.title.clone(),
                            edit: record.edit.clone(),
                        }),
                    all: Some(all),
                });
            }
            let current = match current {
                Some(value) => match self.with_value(query, picker.owner, value).first().await? {
                    Some(record) => Some(self.offered_as(request, &record, picker).await?),
                    None => None,
                },
                None => None,
            };
            Ok(Offering { all: None, current })
        })
    }

    fn offers<'a>(&'a self, request: &'a Request, picker: &'a form::Picker, value: &'a str) -> Boxed<'a, bool> {
        Box::pin(async move {
            let offered = self.offered(request, picker).await?;
            Ok(self.with_value(offered, picker.owner, value).count().await? > 0)
        })
    }

    fn offers_all<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, bool> {
        Box::pin(async move {
            let distinct: HashSet<&String> = values.iter().collect();
            let offered = self.offered(request, picker).await?;
            Ok(self.among(offered, None, values).count().await? == distinct.len() as u64)
        })
    }

    fn offered_among<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, Vec<Offered>> {
        Box::pin(async move {
            let rows = self
                .among(self.offered(request, picker).await?, picker.owner, values)
                .get()
                .await?;
            let (owner, title) = (picker.owner.map(|owner| owner.name), picker.title.as_ref());
            Ok(rows.iter().map(|row| offered::<R>(row, owner, title)).collect())
        })
    }

    fn stored<'a>(&'a self, request: &'a Request, key: &'a str, column: &'a str) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            Ok(self
                .find(request, key)
                .await?
                .map(|record| value_of(&record, Some(column))))
        })
    }

    fn shown_value<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        field: &'a str,
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            let (Some(form), Some(record)) = (&self.form, self.find(request, key).await?) else {
                return Ok(None);
            };
            let withheld = form.withheld(request)?;
            let sections = form::starting(form, &withheld, Some(&record), None, &reader.names(), reader.zone);
            let mut fields = form::every_field(&sections);
            Ok(fields.find(|view| view.name == field).map(|view| view.value.clone()))
        })
    }

    fn exact_times<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        action: Option<&'a str>,
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<form::ExactTime>> {
        Box::pin(async move {
            let form = match action {
                Some(action) => self.spec(Kind::Row, action).and_then(|spec| spec.form.as_ref()),
                None => self.form.as_ref(),
            };
            let Some(form) = form.filter(|form| form.edits_times()) else {
                return Ok(Vec::new());
            };
            let Some(record) = self.find(request, key).await? else {
                return Ok(Vec::new());
            };
            // Nothing sent is compared with a time the user isn't allowed, whose box was empty or
            // not there.
            let withheld = match action {
                Some(_) => self.columns_withheld(request).await?,
                None => self.withheld_fields(request)?,
            };
            let mut times = form::exact_times(form, &record, &reader.names(), reader.zone);
            times.retain(|time| !withheld.contains(&time.field));
            Ok(times)
        })
    }

    fn new_form<'a>(&'a self, request: &'a Request, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>> {
        Box::pin(async move {
            let Some(form) = &self.form else {
                return Ok(Vec::new());
            };
            let names = reader.names();
            let start = R::create_values(request).await?;
            let withheld = form.withheld(request)?;
            let mut sections = form::starting(form, &withheld, None, start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, None, &mut sections, reader).await?;
            self.fill_pickers(request, form, None, None, &mut sections, reader)
                .await?;
            self.fill_rows(request, RowsFrom::Nothing, &mut sections, reader)
                .await?;
            Ok(sections)
        })
    }

    fn original_of<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, crate::parent::FoundOriginal> {
        Box::pin(async move {
            let (Some(_), true) = (&self.form, self.creates) else {
                return Err(laravel::abort(404));
            };
            let Some(source) = self.find(request, key).await? else {
                return Err(laravel::abort(404));
            };
            let answer = self.may_copy(request, &source).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            Ok(crate::parent::FoundOriginal(Arc::new(source)))
        })
    }

    fn replica_form<'a>(
        &'a self,
        request: &'a Request,
        source: &'a crate::parent::FoundOriginal,
        except: &'a [&'a str],
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<SectionView>> {
        Box::pin(async move {
            let (Some(form), Some(source)) = (&self.form, source.0.downcast_ref::<R::Model>()) else {
                return Err(laravel::abort(404));
            };
            // The model's columns the address names: only a rule of what starts empty.
            // Who may not change the record doesn't read its encrypted values in a copy either.
            let secrets = self.kept_back(request, source).await?;
            let except: Vec<&'static str> = R::Model::META
                .columns
                .iter()
                .map(|column| column.name)
                .filter(|name| except.contains(name) || secrets.contains_key(*name))
                .collect();
            let except = &except;
            let names = reader.names();
            let start = R::create_values(request).await?;
            let withheld = form.withheld(request)?;
            let mut sections = form::replica(form, &withheld, source, except, start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, None, &mut sections, reader).await?;
            self.fill_pickers(request, form, None, Some((source, except)), &mut sections, reader)
                .await?;
            self.fill_rows(request, RowsFrom::Copied(source), &mut sections, reader)
                .await?;
            Ok(sections)
        })
    }

    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>> {
        Box::pin(async move {
            let (Some(form), Some(record)) = (&self.form, self.editable(request, key).await?) else {
                return Ok(None);
            };
            let names = reader.names();
            let start = R::edit_values(request, &record).await?;
            let withheld = form.withheld(request)?;
            let mut sections = form::starting(form, &withheld, Some(&record), start.as_ref(), &names, reader.zone);
            self.affix_buttons(request, form, Some(&record), &mut sections, reader)
                .await?;
            self.fill_pickers(request, form, Some(&record), None, &mut sections, reader)
                .await?;
            self.fill_rows(request, RowsFrom::Edited(&record), &mut sections, reader)
                .await?;
            self.stored_files(form, sections.iter_mut().flat_map(|section| section.fields.iter_mut()))
                .await;
            Ok(Some(EditForm {
                title: R::title(&record),
                sections,
                deletable: self.may_delete(request, &record).await?,
                viewable: self.actions.view && self.allows(request, Operation::View(&record)).await?,
                lists: self.bases(request, &record, &reader.panel.resources)?,
                record: Box::new(record),
            }))
        })
    }

    fn view_place(&self) -> Option<Option<Place>> {
        self.actions.view.then_some(self.view_place)
    }

    fn record_page<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<RecordPage>> {
        Box::pin(self.record_page(request, key, cx))
    }

    fn neighbours<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, (list::Neighbours, ListState)> {
        Box::pin(async move {
            let shape = self.shape(request, &self.table).await?;
            let state = &seen_filters(&shape, shape.clean(state, cx), cx);
            let parent = (&self.info, self.relations.as_slice());
            let related = relation_query::<R::Model>(request, &shape, state, parent, false, cx).await?;
            let scoped = shape.in_tab(R::scoped(request).await?, state, request).await?;
            let found = list::neighbours(scoped, &shape, state, related, cx, key).await?;
            Ok((found, state.clone()))
        })
    }

    fn field_kinds(&self) -> Vec<(&'static str, crate::kind::Fills)> {
        self.form.as_ref().map(FormSpec::kinds).unwrap_or_default()
    }

    fn typed(
        &self,
        field: &str,
        value: &serde_json::Value,
        names: &crate::i18n::Names<'_>,
        zone: &TimeZone,
    ) -> Vec<(String, String)> {
        match &self.form {
            Some(form) => form::typed(form, field, value, names, zone),
            None => Vec::new(),
        }
    }

    fn narrowed(
        &self,
        tab: Option<&str>,
        filters: &[(&'static str, Starts)],
        today: Date,
    ) -> Result<ListState, String> {
        self.table.narrowed(tab, filters, today)
    }

    fn money_fields(&self) -> Vec<Money> {
        self.form.as_ref().map(FormSpec::money_fields).unwrap_or_default()
    }

    fn field_labels(
        &self,
        names: &crate::i18n::Names<'_>,
    ) -> Vec<(std::borrow::Cow<'static, str>, crate::i18n::Label)> {
        self.form.as_ref().map(|form| form.labels(names)).unwrap_or_default()
    }

    fn list_shapes(&self) -> Vec<(&'static str, ListShape)> {
        self.form.as_ref().map(FormSpec::list_shapes).unwrap_or_default()
    }

    fn file_lists(&self) -> Vec<&'static str> {
        self.form.as_ref().map(FormSpec::file_lists).unwrap_or_default()
    }

    fn row_fields(&self) -> Vec<&'static str> {
        let fields = self.form.iter().flat_map(FormSpec::row_fields);
        fields.map(|(name, _)| name).collect()
    }

    fn read_rows<'a>(
        &'a self,
        request: &'a Request,
        sent: &'a serde_json::Map<String, serde_json::Value>,
        keys: (Option<&'a str>, Option<&'a str>),
        left_out: &'a [&'static str],
        reader: Reader<'a>,
    ) -> Boxed<'a, ReadRows> {
        Box::pin(self.rows_read(request, sent, keys, left_out, reader))
    }

    fn row_picker<'a>(
        &'a self,
        request: &'a Request,
        field: form::RowField<'a>,
        of: (Option<&'a str>, Option<&'a str>),
        reader: Reader<'a>,
    ) -> Boxed<'a, form::Picker> {
        Box::pin(self.picker_in_rows(request, field, of, reader))
    }

    fn lines<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        asked: LinesAsked,
    ) -> Boxed<'a, Vec<Record>> {
        Box::pin(self.lines_of(request, base, asked))
    }

    fn may_of_line<'a>(&'a self, request: &'a Request, of: OfLine<'a>) -> Boxed<'a, Answer> {
        Box::pin(self.line_answer(request, of))
    }

    fn line_key(&self, line: &Record) -> String {
        line.downcast_ref::<R::Model>().map(list::key_of).unwrap_or_default()
    }

    fn line_title(&self, line: &Record) -> String {
        line.downcast_ref::<R::Model>().map(R::title).unwrap_or_default()
    }

    fn line_number(&self, line: &Record, column: &str) -> Option<i64> {
        number_of::<R::Model>(line, column)
    }

    fn delete_lines<'a>(
        &'a self,
        request: &'a Request,
        parent: crate::parent::FoundParent,
        lines: Vec<Record>,
    ) -> Boxed<'a, LineFiles> {
        Box::pin(self.lines_deleted(request, parent, lines))
    }

    fn forget_line_files(&self, files: LineFiles) -> Boxed<'_, ()> {
        let shelves = self.form.as_ref().map(|form| form.shelves(&self.info.slug));
        Box::pin(forget_files_of_gone::<R>(shelves.unwrap_or_default(), files))
    }

    fn unkept_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(FormSpec::unkept_fields).unwrap_or_default()
    }

    fn encrypted_values<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Vec<(&'static str, String)>> {
        Box::pin(async move {
            let record = self.find(request, key).await?;
            Ok(record
                .map(|record| crate::encrypted::values(&record))
                .unwrap_or_default())
        })
    }

    fn password_fields(&self) -> Vec<&'static str> {
        self.form.as_ref().map(FormSpec::password_fields).unwrap_or_default()
    }

    fn unsent_fields(&self, request: &Request, editing: bool) -> laravel::Result<Vec<&'static str>> {
        let Some(form) = &self.form else {
            return Ok(Vec::new());
        };
        Ok(form.unsent(editing, &form.withheld(request)?))
    }

    fn conditions(&self, request: &Request, editing: bool) -> laravel::Result<Vec<Condition>> {
        let Some(form) = &self.form else {
            return Ok(Vec::new());
        };
        Ok(form.conditions(editing, &form.withheld(request)?))
    }

    fn precognition<'a>(
        &'a self,
        request: &'a Request,
        errors: Option<InvalidInput>,
        only: &'a [String],
    ) -> Boxed<'a, Option<InvalidInput>> {
        Box::pin(async move {
            let Some(form) = &self.form else {
                return Err(laravel::abort(404));
            };
            let answer = self.may_create(request).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            // A field the user isn't allowed is in no step of theirs.
            let withheld = form.withheld(request)?;
            let mut only: Vec<String> = only.iter().filter(|name| !withheld.has(name)).cloned().collect();
            // A step names a morph-to by the field that draws both of its own.
            let kinds = form
                .morph_fields()
                .into_iter()
                .filter(|(_, key)| only.iter().any(|name| name == key));
            let kinds: Vec<String> = kinds.map(|(kind, _)| kind.to_owned()).collect();
            only.extend(kinds);
            let errors = form.validate_only(&form::with_kinds(errors, R::check(request).await?), &only);
            Ok((!errors.is_empty()).then_some(errors))
        })
    }

    fn store<'a>(
        &'a self,
        request: &'a Request,
        (hidden, rows): (Vec<&'static str>, SentRows),
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        via: Option<Via>,
    ) -> Boxed<'a, Saved> {
        Box::pin(async move {
            if !self.creates {
                return Err(laravel::abort(404));
            }
            let answer = self.may_create(request).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            let (within, foreign_key, attach) = match via {
                Some(via) => match via.query.downcast::<Builder<R::Model>>() {
                    Ok(query) => (Some(*query), via.foreign_key, via.attach),
                    Err(_) => return Err(laravel::abort(404)),
                },
                None => (None, "", None),
            };
            let outside = std::sync::atomic::AtomicBool::new(false);
            let uploads = self.uploads(
                Removed {
                    hidden,
                    ..Removed::default()
                },
                false,
                &self.fields_withheld(request)?,
            );
            let links = Links::default();
            // The record and its links together, or neither; and, from a related list, only
            // when the list's relation holds it.
            let saved = laravel::db::transaction(async |_| match R::create(request, &uploads, &links).await? {
                Ok(record) => {
                    self.write_links(request, &record, links.take(), seen, true).await?;
                    self.write_rows(request, &record, links.take_rows(), &rows, seen)
                        .await?;
                    // From a many-to-many's list: linked to the list's record, after the form's
                    // own links, which would otherwise replace it.
                    if let Some(attach) = &attach {
                        let linked = match &within {
                            Some(within) => self.holds(within.clone(), &record).await?,
                            None => false,
                        };
                        if !linked {
                            attach(vec![list::key_of(&record)]).await?;
                        }
                    }
                    if let Some(within) = within
                        && !self.holds(within, &record).await?
                    {
                        outside.store(true, std::sync::atomic::Ordering::Relaxed);
                        return Err(laravel::Error::msg("Navis: the related list doesn't hold the record"));
                    }
                    Ok(Ok(record))
                }
                Err(errors) => Ok(Err(errors)),
            })
            .await;
            match saved {
                Ok(Ok(record)) => self.saved_for(request, &record, picking).await,
                Ok(Err(errors)) => Ok(Saved::Invalid(errors)),
                Err(error) => {
                    uploads.undo().await;
                    if let Some(errors) = error.downcast_ref::<InvalidInput>() {
                        return Ok(Saved::Invalid(errors.clone()));
                    }
                    if outside.load(std::sync::atomic::Ordering::Relaxed) {
                        tracing::debug!(
                            resource = %self.info.plural,
                            "Navis: a record created from a related list isn't one of the list's records, so it wasn't kept; \
                             a list whose relation can't be written that way takes `.read_only()` or `.without_create()`"
                        );
                        return Ok(Saved::Outside(foreign_key));
                    }
                    Err(error)
                }
            }
        })
    }

    fn update<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        removed: Removed,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        only: &'a [&'static str],
    ) -> Boxed<'a, Saved> {
        Box::pin(async move {
            let Some(record) = self.editable(request, key).await? else {
                return Ok(Saved::Missing);
            };
            let mut removed = removed;
            let rows = std::mem::take(&mut removed.rows);
            let uploads = self
                .uploads(removed, true, &self.fields_withheld(request)?)
                .of_only(only);
            let links = Links::default();
            // The record and its links together, or neither.
            let saved =
                laravel::db::transaction(async |_| match R::update(request, record, &uploads, &links).await? {
                    Ok(record) => {
                        let mut gone = Vec::new();
                        if only.is_empty() {
                            self.write_links(request, &record, links.take(), seen, false).await?;
                            gone = self
                                .write_rows(request, &record, links.take_rows(), &rows, seen)
                                .await?;
                        }
                        Ok(Ok((record, gone)))
                    }
                    Err(errors) => Ok(Err(errors)),
                })
                .await;
            match saved {
                Ok(Ok((record, gone))) => {
                    // Only now that nothing can take the record back: the files it replaced, and
                    // those of its rows' records.
                    uploads.forget_gone().await;
                    for (slug, files) in gone {
                        if let Some(child) = seen.resources.get(&slug) {
                            child.forget_line_files(files).await?;
                        }
                    }
                    self.saved_for(request, &record, picking).await
                }
                Ok(Err(errors)) => Ok(Saved::Invalid(errors)),
                Err(error) => {
                    uploads.undo().await;
                    // What the resource's `update` found wrong, as its validation would say it.
                    match error.downcast_ref::<InvalidInput>() {
                        Some(errors) => Ok(Saved::Invalid(errors.clone())),
                        None => Err(error),
                    }
                }
            }
        })
    }

    fn action(&self, kind: Kind, slug: &str) -> Option<ActionInfo> {
        self.spec(kind, slug).map(|spec| ActionInfo {
            label: spec.label.clone(),
            color: spec.color,
            confirm: spec.confirm.clone(),
            explain: spec.explain.clone(),
            window: spec.window.clone(),
            place: spec.place,
            asks: spec.form.is_some(),
            guards: spec.form.as_ref().map(FormSpec::guards).unwrap_or_default(),
            replicate: match &spec.run {
                Run::Replicate(except) => Some(except.clone()),
                _ => None,
            },
            deletes: deletes(spec),
        })
    }

    fn action_shapes(&self, kind: Kind, slug: &str) -> Shapes {
        self.spec(kind, slug)
            .and_then(|spec| spec.form.as_ref())
            .map(FormSpec::shapes)
            .unwrap_or_default()
    }

    fn action_conditions(&self, kind: Kind, slug: &str) -> Vec<Condition> {
        self.spec(kind, slug)
            .and_then(|spec| spec.form.as_ref())
            .map(|form| form.conditions(false, &WithheldFields::default()))
            .unwrap_or_default()
    }

    fn action_page<'a>(
        &'a self,
        request: &'a Request,
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<ActionPage>> {
        Box::pin(async move {
            let Some(spec) = self.spec(kind, slug) else {
                return Ok(None);
            };
            let (records, gone) = self.records(request, keys).await?;
            let mut page = ActionPage {
                titles: Vec::new(),
                keys: Vec::new(),
                sections: Vec::new(),
                refused: Refusals::default(),
                gone,
            };
            let mut first = None;
            for (key, record) in records {
                let answer = self.may_run(request, spec, &record).await?;
                if answer.allowed() {
                    page.titles.push(R::title(&record));
                    page.keys.push(key);
                    first.get_or_insert(record);
                } else {
                    page.refused.add(&answer);
                }
            }
            if page.keys.is_empty() {
                return Ok(Some(page));
            }
            if let Some(form) = &spec.form {
                // A row action's fields start with its record's values.
                let record = first.as_ref().filter(|_| kind == Kind::Row);
                let start = match record {
                    Some(record) => Some(self.kept_from_action(request, form, record).await?),
                    None => None,
                };
                let all = WithheldFields::default();
                page.sections = form::starting(form, &all, record, start.as_ref(), &reader.names(), reader.zone);
                Waiting::of((form, &all), record, &page.sections, None, request, reader)
                    .await?
                    .offer_values(&mut page.sections, request, reader);
            }
            Ok(Some(page))
        })
    }

    fn field_action<'a>(
        &'a self,
        (request, parts): (&'a Request, Parts),
        key: Option<&'a str>,
        field: &'a str,
        slug: &'a str,
        sent: FieldSent,
    ) -> Boxed<'a, FieldRan> {
        Box::pin(async move {
            let Some(spec) = self.form.as_ref().and_then(|form| form.affix_of(field, slug)) else {
                return Err(laravel::abort(404));
            };
            // Who isn't allowed the field has neither it nor its button.
            if self.fields_withheld(request)?.has(field) {
                return Err(laravel::abort(404));
            }
            let record = match key {
                Some(key) => {
                    let Some(record) = self.find(request, key).await? else {
                        return Err(laravel::abort(404));
                    };
                    Some(record)
                }
                None => None,
            };
            let answer = self.may_run_in_form(request, spec, record.as_ref()).await?;
            if !answer.allowed() {
                return Err(refusal::error(&answer));
            }
            if let Some(question) = spec.confirm.as_deref().filter(|_| !sent.confirmed) {
                return Ok(FieldRan::Asks {
                    question: question.to_owned(),
                    explain: spec.explain.clone(),
                    label: spec.label.clone(),
                    color: spec.color.as_str(),
                    title: record.as_ref().map(R::title),
                });
            }
            let Run::Form(run) = &spec.run else {
                return Err(laravel::abort(404));
            };
            Ok(FieldRan::Done(
                run(parts, record, action::Values::new(sent.values)).await?,
            ))
        })
    }

    fn bulk_limit(&self) -> usize {
        self.actions.bulk_limit
    }

    fn action_precognition<'a>(
        &'a self,
        request: &'a Request,
        (kind, slug): (Kind, &'a str),
        keys: &'a [String],
        errors: Option<InvalidInput>,
        only: &'a [String],
    ) -> Boxed<'a, Option<InvalidInput>> {
        Box::pin(async move {
            let Some((spec, form)) = self.spec(kind, slug).and_then(|spec| Some((spec, spec.form.as_ref()?))) else {
                return Err(laravel::abort(404));
            };
            let (records, _) = self.records(request, keys).await?;
            let mut allowed = false;
            let mut refused = Refusals::default();
            for (_, record) in records {
                let answer = self.may_run(request, spec, &record).await?;
                if answer.allowed() {
                    allowed = true;
                    break;
                }
                refused.add(&answer);
            }
            if !allowed {
                return Err(refused.error());
            }
            let read = (spec.read)(request).await?.err();
            let errors = form.validate_only(&form::with_kinds(errors, read), only);
            Ok((!errors.is_empty()).then_some(errors))
        })
    }

    fn run_action<'a>(
        &'a self,
        (request, parts): (&'a Request, Parts),
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
    ) -> Boxed<'a, Ran> {
        Box::pin(async move {
            let Some(spec) = self.spec(kind, slug) else {
                return Err(laravel::abort(404));
            };
            let (records, gone) = self.records(request, keys).await?;
            let mut allowed = Vec::new();
            let mut refused = Refusals::default();
            for (_, record) in records {
                let answer = self.may_run(request, spec, &record).await?;
                if answer.allowed() {
                    allowed.push(record);
                } else {
                    refused.add(&answer);
                }
            }
            if allowed.is_empty() {
                return Ok(Ran::Done {
                    done: Done::default(),
                    ran: 0,
                    refused,
                    gone,
                });
            }
            let input = match (spec.read)(request).await? {
                Ok(input) => input,
                Err(errors) => return Ok(Ran::Invalid(errors)),
            };
            let ran = allowed.len() as u64;
            let done = match &spec.run {
                Run::One(run) => {
                    // A row action runs on its one record, doing to it what it is allowed as.
                    let mut parts = parts;
                    ErasedPage::put_doing(&mut parts, spec.doing())?;
                    let mut allowed = allowed;
                    allowed.truncate(1);
                    match allowed.pop() {
                        Some(record) => run(parts, record, input).await?,
                        None => Done::default(),
                    }
                }
                Run::Many(run) => run(parts, allowed, input).await?,
                Run::Link(link) => allowed
                    .first()
                    .map(|record| Done::redirect(link(record)))
                    .unwrap_or_default(),
                Run::Missing | Run::Form(_) | Run::Replicate(_) => return Err(laravel::abort(404)),
            };
            Ok(Ran::Done {
                done,
                ran,
                refused,
                gone,
            })
        })
    }
}
