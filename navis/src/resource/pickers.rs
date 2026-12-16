//! What a resource's form offers in its pickers and link fields, and the records they pick.

use super::*;

impl<R: Queries + Access + Writes + Relating> Handle<R> {
    /// The records a picker offers: those the user of `request` sees, narrowed as the field
    /// asks.
    pub(super) async fn offered(&self, request: &Request, picker: &form::Picker) -> laravel::Result<Builder<R::Model>> {
        let query = R::scoped(request).await?;
        Ok(
            match picker.narrowing.as_ref().and_then(form::Narrowing::of::<R::Model>) {
                Some(narrow) => narrow(query),
                None => query,
            },
        )
    }

    /// The records of `query` whose value in `owner` (the key by default) is one of `values`, as
    /// an address writes them; a value that can't be one of the column's matches none.
    pub(super) fn among(&self, query: Builder<R::Model>, owner: Option<Owner>, values: &[String]) -> Builder<R::Model> {
        let conditions: Vec<laravel::db::Condition> = match owner {
            Some(owner) => {
                let typed: Vec<_> = values.iter().filter_map(|value| (owner.value)(value)).collect();
                if typed.is_empty() {
                    Vec::new()
                } else {
                    vec![laravel::db::col(owner.name).is_in(typed)]
                }
            }
            None => {
                let name = <R::Model as Model>::META.key.name();
                let keys: Vec<_> = values.iter().filter_map(|value| R::parse_key(value)).collect();
                if keys.is_empty() {
                    Vec::new()
                } else {
                    vec![laravel::db::col(name).is_in(keys)]
                }
            }
        };
        // `db::any` of nothing matches no row.
        query.filter(laravel::db::any(conditions))
    }

    /// `query` narrowed to the record whose value in `owner` (the key by default) is `value`;
    /// to none when `value` can't be one of the column's.
    pub(super) fn with_value(&self, query: Builder<R::Model>, owner: Option<Owner>, value: &str) -> Builder<R::Model> {
        match owner {
            Some(owner) => match (owner.value)(value) {
                Some(typed) => query.filter(laravel::db::col(owner.name).eq(typed)),
                // `db::any` of nothing matches no row.
                None => query.filter(laravel::db::any(Vec::<laravel::db::Condition>::new())),
            },
            None => {
                let name = <R::Model as Model>::META.key.name();
                match R::parse_key(value) {
                    Some(key) => query.filter(laravel::db::col(name).eq(key)),
                    // `db::any` of nothing matches no row.
                    None => query.filter(laravel::db::any(Vec::<laravel::db::Condition>::new())),
                }
            }
        }
    }

    /// The pickers of the form's fields: every record offered when they are few, or the one
    /// picked now; the picked one's title alone when the user doesn't see the related records.
    /// `copy` is the record the form for a new record copies, with the columns it leaves out: a
    /// field of many starts with its links.
    pub(super) async fn fill_pickers(
        &self,
        request: &Request,
        form: &FormSpec<R::Model>,
        record: Option<&R::Model>,
        copy: Option<(&R::Model, &[&'static str])>,
        sections: &mut [SectionView],
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let key = record.map(list::key_of);
        let key = key.as_deref();
        let withheld = form.withheld(request)?;
        let waiting = Waiting::of((form, &withheld), record, sections, Some((self, key)), request, reader).await?;
        waiting.offer_values(sections, request, reader);
        for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
            let other = waiting.other(field.name);
            let given = other.and_then(|(_, given)| given);
            let Some(picker) = form.picker(field.name, reader.panel.pickers, given) else {
                continue;
            };
            if picker.is_morph() {
                self.fill_morph(request, (form, &picker, &waiting), key, field, reader)
                    .await?;
                continue;
            }
            let Some(related) = picker.resource(&reader.panel.resources) else {
                continue;
            };
            if picker.many {
                let copied = copy
                    .filter(|(_, except)| !except.contains(&field.name))
                    .map(|(source, _)| source);
                let picking = (&picker, &waiting);
                self.fill_links(request, picking, related.as_ref(), (record, copied), field, reader)
                    .await?;
                continue;
            }
            // What was sent: by the form drawn again with what is wrong in it, else as the
            // session keeps it, such as a pick made on the picker's own page; else the record's.
            let sent = sent_for(field.name, request, reader);
            let current = sent
                .as_deref()
                .or(Some(field.value.as_str()))
                .filter(|value| !value.is_empty());
            let slug = &self.info.slug;
            let mut view = self.picker_view(field.name, key, &waiting, reader);
            let sees = reader.visible.contains(&related.info().slug);
            if sees && picker.creatable && related.has_form() && related.may_create(request).await?.allowed() {
                let info = related.info();
                let form = match key {
                    Some(key) => format!("/{slug}/{}/edit", list::encode_segment(key)),
                    None => format!("/{slug}/create"),
                };
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("pick_for", &reader.panel.url(&form));
                query.append_pair("pick_field", field.name);
                view.create = Some(form::PickCreate {
                    url: reader.panel.url(&format!("/{}/create?{}", info.slug, query.finish())),
                    choose: format!("{}?new=1", view.choose),
                    label: info.create_label(reader.i18n, reader.lang),
                });
            }
            if sees && picker.editable && related.has_form() {
                let info = related.info();
                let form = match key {
                    Some(key) => format!("/{slug}/{}/edit", list::encode_segment(key)),
                    None => format!("/{slug}/create"),
                };
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("pick_for", &reader.panel.url(&form));
                query.append_pair("pick_field", field.name);
                view.edit = Some(form::PickEdit {
                    url: reader
                        .panel
                        .url(&format!("/{}/{{key}}/edit?{}", info.slug, query.finish())),
                    choose: format!("{}?edit=1", view.choose),
                    label: info.edit_label(reader.i18n, reader.lang),
                    key: None,
                });
            }
            if sees {
                let offering = related.offer(request, &picker, current).await?;
                let lost = offering.current.is_none() && sent.as_deref().is_some_and(|sent| !sent.is_empty());
                field.waits = waiting.view(field.name, lost, reader);
                if let Some(edit) = &mut view.edit {
                    edit.key = offering.current.as_ref().and_then(|record| record.edit.clone());
                }
                match offering.all {
                    Some(all) => field.options = all.into_iter().map(choice).collect(),
                    None => {
                        view.remote = true;
                        field.options = offering.current.into_iter().map(choice).collect();
                    }
                }
            } else {
                // Shown, not chosen: only the record's own pick, never one the request names,
                // which would tell the title of any record; what the user may not see is "Hidden".
                // One that doesn't fit the other field's value any more goes.
                let lost = other.is_some()
                    && key.is_some()
                    && !field.value.is_empty()
                    && !may_pick((self, key), field.name, &picker, other, &field.value, request, reader).await?;
                if lost {
                    field.value.clear();
                }
                field.waits = waiting.view(field.name, lost, reader);
                let stored = Some(field.value.as_str()).filter(|value| !value.is_empty());
                let title = match stored {
                    Some(value) => related
                        .offer(request, &picker, Some(value))
                        .await?
                        .current
                        .map(|record| record.title),
                    None => None,
                };
                view.read_only = Some(title.unwrap_or_else(|| {
                    if stored.is_some() {
                        reader.i18n.get(reader.lang, "Hidden", &[])
                    } else {
                        "—".to_owned()
                    }
                }));
            }
            field.control = "picker";
            field.searchable = field.searchable || view.remote || field.options.len() > form::SEARCH_ABOVE;
            field.picker = Some(view);
        }
        Ok(())
    }

    /// The picker of the field `name` of the form for the record with the key `key`, or for a new
    /// one: where it asks for its records, and where the form goes to choose one without the script.
    fn picker_view(&self, name: &str, key: Option<&str>, waiting: &Waiting, reader: Reader<'_>) -> form::PickerView {
        let slug = &self.info.slug;
        let pick = reader.panel.url(&format!("/pick/{slug}/{name}"));
        let (url, address) = match key.map(list::encode_segment) {
            Some(key) => (format!("{pick}?key={key}"), format!("/{slug}/{key}/fields/{name}/pick")),
            None => (pick, format!("/{slug}/fields/{name}/pick")),
        };
        form::PickerView {
            url: waiting.address(name, url),
            choose: reader.panel.url(&address),
            remote: false,
            read_only: None,
            create: None,
            edit: None,
        }
    }

    /// The field of a morph-to: the kinds the user sees, and the picker of the one chosen. The
    /// record the form edits may hold one the user doesn't see: it is a choice of its own,
    /// "Hidden", which keeps it and says neither what it is nor its key.
    async fn fill_morph(
        &self,
        request: &Request,
        (form, picker, waiting): (&FormSpec<R::Model>, &form::Picker, &Waiting),
        key: Option<&str>,
        field: &mut form::FieldView,
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let Some(mut kind) = field.kind.take() else {
            return Ok(());
        };
        let sent = |name: &str, shown: &str| sent_for(name, request, reader).unwrap_or_else(|| shown.to_owned());
        let mut held = (sent(kind.name, &kind.value), sent(field.name, &field.value));
        let own = match key {
            Some(key) => {
                let kind = self.stored(request, key, kind.name).await?;
                kind.zip(self.stored(request, key, field.name).await?)
            }
            None => None,
        };
        // A copy doesn't say what its original holds out of the user's sight.
        if key.is_none() && sent_for(kind.name, request, reader).is_none() && !held.1.is_empty() {
            let offered = match reader.seen().of_morph(&held.0) {
                Some(related) => related.offers(request, picker, &held.1).await?,
                None => false,
            };
            if !offered {
                held = Default::default();
            }
        }
        let mut hides = false;
        if let Some((kind, value)) = own.as_ref().filter(|(kind, _)| !kind.is_empty()) {
            let related = reader.seen().of_morph(kind);
            hides = match related {
                Some(related) => !related.offers(request, picker, value).await?,
                None => true,
            };
        }
        let mut view = self.picker_view(field.name, key, waiting, reader);
        let hidden = || reader.i18n.get(reader.lang, "Hidden", &[]);
        let related = if hides && own.as_ref() == Some(&held) {
            held = (form::KEPT.to_owned(), String::new());
            view.read_only = Some(hidden());
            None
        } else {
            reader.seen().of_morph(&held.0)
        };
        kind.options = form
            .kinds_of(field.name)
            .into_iter()
            .flat_map(|parses| reader.seen().kinds(parses))
            .map(|related| list::Choice {
                value: related.info().morph.to_owned(),
                label: related.info().label(reader.i18n, reader.lang),
                icon: None,
                color: None,
                edit: None,
            })
            .collect();
        if hides {
            kind.options.insert(
                0,
                list::Choice {
                    value: form::KEPT.to_owned(),
                    label: hidden(),
                    icon: None,
                    color: None,
                    edit: None,
                },
            );
        }
        field.options = Vec::new();
        match related {
            Some(related) => {
                let current = Some(held.1.as_str()).filter(|value| !value.is_empty());
                let offering = related.offer(request, picker, current).await?;
                held.1 = offering
                    .current
                    .as_ref()
                    .map(|record| record.key.clone())
                    .unwrap_or_default();
                view.remote = offering.all.is_none();
                let records = offering.all.unwrap_or_else(|| offering.current.into_iter().collect());
                field.options = records.into_iter().map(choice).collect();
            }
            None if held.0 != form::KEPT => held = Default::default(),
            None => {}
        }
        (kind.value, field.value) = held;
        field.waits = waiting.view(field.name, false, reader).map(|wait| form::WaitView {
            given: kind.value.clone(),
            first: None,
            ..wait
        });
        field.searchable = view.remote || field.options.len() > form::SEARCH_ABOVE;
        field.control = "morph";
        field.picker = Some(view);
        field.kind = Some(kind);
        Ok(())
    }

    /// The field of a many-to-many in `sync(..)`: the records picked, which are those sent, else
    /// those `record` links to now, among all the records offered when they are few (a count
    /// and a query), else among those picked alone, the rest asked for as the user types. Who
    /// doesn't see the related records gets their titles as text. In the form for a new record,
    /// `copied` is the record it copies, whose links it starts with for a user who sees them.
    async fn fill_links(
        &self,
        request: &Request,
        (picker, waiting): (&form::Picker, &Waiting),
        related: &dyn AnyResource,
        (record, copied): (Option<&R::Model>, Option<&R::Model>),
        field: &mut form::FieldView,
        reader: Reader<'_>,
    ) -> laravel::Result<()> {
        let linker = self
            .relations
            .iter()
            .find(|relation| relation.name == field.name)
            .and_then(|relation| relation.linker.as_ref())
            .and_then(|linker| linker.downcast_ref::<Linker<R::Model>>());
        // The links the field shows: those to the records it offers, or, to a user who doesn't
        // see the related records, every one they may know of. The others stay on save.
        let sees = reader.visible.contains(&related.info().slug);
        let linked_from = record.or(copied.filter(|_| sees));
        let linked = match (linked_from, linker) {
            (Some(record), Some(linker)) => {
                let shown = if sees {
                    related.keeps_offered(request, picker).await?
                } else {
                    related.keeps(request, None).await?
                };
                (linker.linked)(record, shown).await?
            }
            _ => Vec::new(),
        };
        let key = record.map(list::key_of);
        let mut view = self.picker_view(field.name, key.as_deref(), waiting, reader);
        field.control = "choices";
        if !sees {
            let titles: Vec<String> = related
                .picked_records(request, None, &linked)
                .await?
                .into_iter()
                .map(|record| record.title)
                .collect();
            view.read_only = Some(if titles.is_empty() {
                "—".to_owned()
            } else {
                titles.join(", ")
            });
            field.picker = Some(view);
            return Ok(());
        }
        // What was sent: by the form drawn again with what is wrong in it, else as the session
        // keeps it, such as a pick made on the picker's own page; else the record's links.
        let sent = match reader.sent {
            Some(sent) => sent.get(field.name).cloned(),
            None => request
                .session()
                .ok()
                .and_then(|session| session.old::<serde_json::Value>(field.name)),
        };
        let was_sent = sent.is_some();
        let mut picked: Vec<String> = match sent {
            Some(serde_json::Value::Array(values)) => values.iter().filter_map(text_of).collect(),
            Some(value) => text_of(&value).into_iter().collect(),
            None => linked,
        };
        let all = related.offer(request, picker, None).await?.all;
        if waiting.other(field.name).is_some() {
            // Those that fit what the other field holds now.
            let before = picked.len();
            let fits: HashSet<String> = match &all {
                Some(all) => all.iter().map(|record| record.key.clone()).collect(),
                None => related
                    .offered_among(request, picker, &picked)
                    .await?
                    .into_iter()
                    .map(|record| record.key)
                    .collect(),
            };
            picked.retain(|key| fits.contains(key));
            field.waits = waiting.view(field.name, was_sent && picked.len() < before, reader);
        }
        match all {
            Some(all) => field.options = all.into_iter().map(choice).collect(),
            None => {
                view.remote = true;
                field.options = related
                    .picked_records(request, None, &picked)
                    .await?
                    .into_iter()
                    .map(choice)
                    .collect();
            }
        }
        field.items = serde_json::Value::from(picked);
        field.searchable = field.searchable || view.remote || field.options.len() > form::SEARCH_ABOVE;
        field.picker = Some(view);
        Ok(())
    }

    /// A record as a picker offers it: the user may change it when the picker changes records,
    /// the resource has a form, and its policy agrees.
    pub(super) async fn offered_record(
        &self,
        request: &Request,
        record: &R::Model,
        owner: Option<&str>,
        title: Option<&form::Titling>,
        editable: bool,
    ) -> laravel::Result<Offered> {
        let mut offered = offered::<R>(record, owner, title);
        if editable && self.edits && policy_allows::<R>(request, Operation::Update(record)).await? {
            offered.edit = Some(list::key_of(record));
        }
        Ok(offered)
    }

    /// A record as `picker` offers it.
    pub(super) async fn offered_as(
        &self,
        request: &Request,
        record: &R::Model,
        picker: &form::Picker,
    ) -> laravel::Result<Offered> {
        let owner = picker.owner.map(|owner| owner.name);
        self.offered_record(request, record, owner, picker.title.as_ref(), picker.editable)
            .await
    }

    /// Links `record` to the records the form's input picked for each relation in `sync(..)`,
    /// `sent` by the input struct. Links to records the user doesn't see stay; a `fresh` record
    /// has none. Who doesn't see the related resource changes none of its links.
    pub(super) async fn write_links(
        &self,
        request: &Request,
        record: &R::Model,
        sent: Vec<(&'static str, Vec<String>)>,
        seen: Seen<'_>,
        fresh: bool,
    ) -> laravel::Result<()> {
        let withheld = self.fields_withheld(request)?;
        for (name, mut keys) in sent {
            // The links of a field the user isn't allowed stay as they are.
            if withheld.has(name) {
                continue;
            }
            let Some(relation) = self.relations.iter().find(|relation| relation.name == name) else {
                continue;
            };
            let Some(linker) = relation
                .linker
                .as_ref()
                .and_then(|linker| linker.downcast_ref::<Linker<R::Model>>())
            else {
                continue;
            };
            let Related::Model { model, .. } = relation.related else {
                continue;
            };
            let Ok(Some(related)) = of_model(seen.resources, model) else {
                continue;
            };
            if !seen.visible.contains(&related.info().slug) {
                continue;
            }
            if !fresh {
                // The links the field doesn't offer stay: to records outside the user's scope or
                // the field's `.options(..)`. One that only doesn't fit the field it waits for goes.
                let kept = match self.form.as_ref().and_then(|form| form.picker_of_all(name)) {
                    Some(picker) => !related.keeps_offered(request, &picker).await?,
                    None => !related.keeps(request, None).await?,
                };
                keys.extend((linker.linked)(record, kept).await?);
            }
            (linker.sync)(record, keys).await?;
        }
        Ok(())
    }

    /// Whether `query`, a relation's own query of the model, holds `record`. One query.
    pub(super) async fn holds(&self, query: Builder<R::Model>, record: &R::Model) -> laravel::Result<bool> {
        let meta = <R::Model as Model>::META;
        let Some(key) = R::parse_key(&list::key_of(record)) else {
            return Ok(false);
        };
        // Named with its table, as the relation's query may join another.
        let key_column = format!("{}.{}", meta.table, meta.key.name());
        query.filter(laravel::db::col(key_column).eq(key)).exists().await
    }
}

/// What a many-to-many's list does with the links of `record`.
pub(super) fn bound_links<M: Model + Clone>(links: &Linking<M>, record: &M) -> LinkOps {
    let keys_do = |work: &crate::relation::WithKeys<M, ()>| -> KeysDo<()> {
        let (work, record) = (Arc::clone(work), record.clone());
        Arc::new(move |keys| work(&record, keys))
    };
    let detach: KeysDo<u64> = {
        let (work, record) = (Arc::clone(&links.detach), record.clone());
        Arc::new(move |keys| work(&record, keys))
    };
    let update = {
        let (work, record) = (Arc::clone(&links.update), record.clone());
        Arc::new(move |key: String, values: Box<dyn Any + Send>| work(&record, key, values))
    };
    let joins = links.joins.as_ref().map(|work| {
        let (work, record) = (Arc::clone(work), record.clone());
        Arc::new(move |keys: Vec<String>| work(&record, keys)) as KeysDo<HashMap<String, serde_json::Value>>
    });
    LinkOps {
        attach: keys_do(&links.attach),
        detach,
        update,
        joins,
        linked: (links.narrow)(record, true),
        unlinked: (links.narrow)(record, false),
    }
}

/// A record as a picker offers it: its value (the key, or the column `owner`) and its title, as
/// the field calls it or else the resource's.
pub(super) fn offered<R: Resource>(record: &R::Model, owner: Option<&str>, title: Option<&form::Titling>) -> Offered {
    Offered {
        key: value_of(record, owner),
        title: title
            .and_then(|title| title.of(record))
            .unwrap_or_else(|| R::title(record)),
        edit: None,
    }
}

/// The value of `record`'s column `column` (its key without one), as a form sends it.
pub(super) fn value_of<M: Model>(record: &M, column: Option<&str>) -> String {
    let Some(column) = column else {
        return list::key_of(record);
    };
    M::META
        .columns
        .iter()
        .find(|field| field.name == column)
        .and_then(|field| cell::read((field.value)(record)).1)
        .map(|value| value.plain())
        .unwrap_or_default()
}

pub(super) fn choice(record: Offered) -> list::Choice {
    list::Choice {
        value: record.key,
        label: record.title,
        icon: None,
        color: None,
        edit: record.edit,
    }
}
