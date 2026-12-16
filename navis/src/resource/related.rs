//! Relation columns and filters on a table: their queries, the related rows and their titles.

use super::*;

/// The name a related table goes by in a query that sorts another table by its values.
pub(super) const RELATED: &str = "navis_related";

/// The name of the values a sort by a sum adds up.
pub(super) const SUMMED: &str = "navis_summed";

/// The resource a relation's column shows, when the user sees it.
fn seen_related<'a>(cx: &ViewContext<'a>, relation: &RelationColumn) -> Option<&'a Arc<dyn AnyResource>> {
    let related = of_model(&cx.panel.resources, relation.related).ok().flatten()?;
    cx.visible.contains(&related.info().slug).then_some(related)
}

/// What the table's columns of relations add to its query for `state`: rows whose related
/// records the search finds, the related value the rows are sorted by, and what loads the
/// to-many columns' values with the rows, for a `page` or a download. A related resource the user doesn't see isn't searched or loaded, and a
/// belongs-to to it sorts by the key the rows hold.
pub(super) async fn relation_query<M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    state: &ListState,
    parent: (&Info, &[RelationSpec]),
    page: bool,
    cx: &ViewContext<'_>,
) -> laravel::Result<RelationQuery<M>> {
    let mut query = RelationQuery::default();
    let names = cx.names();
    let sorted = shape.sorted_relation(state).map(|column| column.name.as_ref());
    // The relations' filters, through the records the user sees in their related resource.
    for (filter, chosen) in shape.chosen(state) {
        let Some(by) = &filter.relation else {
            continue;
        };
        if let (
            FilterRelation::Morph {
                type_column, id_column, ..
            },
            Chosen::Kinds(kinds),
        ) = (by, &chosen)
        {
            let held = |column: &str| laravel::db::col(format!("{}.{column}", M::META.table));
            // A record out of the user's sight isn't found by what it is either.
            let mut any = Vec::new();
            for kind in kinds {
                if let Some(related) = seen_morph(cx, kind) {
                    let seen = held(id_column).is_in(related.seen_keys(request).await?);
                    any.push(held(type_column).eq(kind.clone()) & seen);
                }
            }
            query.filters.push(laravel::db::any(any));
            continue;
        }
        let Some(related) = by.related().and_then(|model| seen_model(cx, model)) else {
            continue;
        };
        match (by, chosen) {
            (FilterRelation::BelongsTo { foreign_key, owner, .. }, Chosen::Records(keys)) => {
                let kept = related.picked(request, *owner, &keys).await?;
                let held = laravel::db::col(format!("{}.{foreign_key}", M::META.table));
                query.filters.push(held.is_in(kept));
            }
            (FilterRelation::Many { exists_where, .. }, Chosen::Records(keys)) => {
                query
                    .filters
                    .push(exists_where(related.keeps_picked(request, &keys).await?));
            }
            (FilterRelation::Many { exists_where, .. }, Chosen::Flag(some)) => {
                let any = exists_where(related.keeps(request, None).await?);
                query.filters.push(if some { any } else { !any });
            }
            (FilterRelation::Many { count_where, .. }, Chosen::AtLeast(count)) => {
                query
                    .filters
                    .push(count_where(related.keeps(request, None).await?).ge(count));
            }
            _ => {}
        }
    }
    for column in shape.columns() {
        if let Some(many) = &column.many {
            let Some(related) = seen_model(cx, many.related) else {
                // Not loaded, so the rows don't hold the value: sorted by the key instead.
                if sorted == Some(column.name.as_ref()) {
                    query.sort = Some(laravel::db::col(format!("{}.{}", M::META.table, M::META.key.name())));
                }
                continue;
            };
            let kept = related.keeps(request, None).await?;
            if let Some(load) = many.loader(page) {
                query.loads.push((load, kept.clone()));
            }
            if matches!(many.shows, Many::Titles(_)) && !state.search.is_empty() && shape.is_searched(column) {
                let found = related.keeps(request, Some((&state.search, &names))).await?;
                query.search.push((many.exists_where)(found));
            }
            if sorted == Some(column.name.as_ref()) {
                query.sort = Some(match many.shows {
                    Many::Titles(_) | Many::Count => (many.count_expr)(kept),
                    Many::Exists => laravel::db::expr((many.exists_where)(kept)),
                    Many::Of(function, of) => {
                        let (back, outer) = pointing_back::<M>(cx, parent, many.relation, related)?;
                        related.aggregate_value(request, back, function, of, outer).await?
                    }
                });
            }
            continue;
        }
        let Some(relation) = &column.relation else {
            continue;
        };
        let key = format!("{}.{}", M::META.table, relation.foreign_key);
        let related = seen_related(cx, relation);
        if let Some(related) = related
            && !state.search.is_empty()
            && shape.is_searched(column)
        {
            let found = related
                .found(request, relation.owner, relation.show, &state.search, &names)
                .await?;
            query.search.push(laravel::db::col(&key).is_in(found));
        }
        if sorted == Some(column.name.as_ref()) {
            query.sort = Some(match (related, relation.show) {
                (Some(related), Some(show)) => related.sort_value(request, relation.owner, show, key).await?,
                _ => laravel::db::col(&key),
            });
        }
    }
    Ok(query)
}

/// Whether the user sees the related resource whose records `group` gathers the rows by, when it is a
/// belongs-to.
pub(super) fn seen_group(group: &GroupSpec, cx: &ViewContext<'_>) -> bool {
    let relation = group.relation.as_ref();
    relation.is_none_or(|relation| seen_related(cx, relation).is_some())
}

/// The titles of the related records the rows are grouped by in `state`, by the value the rows hold:
/// none where they aren't grouped by a belongs-to.
pub(super) async fn group_titles<M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    rows: &[M],
    state: &ListState,
    cx: &ViewContext<'_>,
) -> laravel::Result<HashMap<String, String>> {
    let relation = shape.group(state).and_then(|group| group.relation.as_ref());
    let Some((relation, related)) = relation.and_then(|relation| Some((relation, seen_related(cx, relation)?))) else {
        return Ok(HashMap::new());
    };
    let field = M::META.columns.iter().find(|field| field.name == relation.foreign_key);
    let values = field.map(|field| rows.iter().map(|row| (field.value)(row).into_owned()).collect());
    let records = related
        .records(request, relation.owner, &[], values.unwrap_or_default())
        .await?;
    Ok(records.into_iter().map(|(key, record)| (key, record.title)).collect())
}

/// `state` without the filters and the group of relations whose related resource the user doesn't
/// see: the table neither draws nor keeps them.
pub(super) fn seen_filters<M: Model>(shape: &Shape<'_, M>, mut state: ListState, cx: &ViewContext<'_>) -> ListState {
    if shape.group(&state).is_some_and(|group| !seen_group(group, cx)) {
        state.group = None;
    }
    let filters = &shape.table().filters;
    let relation = |name: &str| filters.iter().find(|filter| filter.name == name)?.relation.as_ref();
    state.filters.retain_mut(|(name, text)| match relation(name) {
        None => true,
        Some(FilterRelation::Morph { .. }) => {
            let seen: Vec<&str> = text.split(',').filter(|kind| seen_morph(cx, kind).is_some()).collect();
            *text = seen.join(",");
            !text.is_empty()
        }
        Some(by) => by.related().is_some_and(|model| seen_model(cx, model).is_some()),
    });
    state
}

/// What the table's relation filters offer on a page, by the filter's name, for those whose
/// related resource the user sees: every record a filter by records offers when they are few
/// (a count and a query), else where its select asks for them; and the records picked now,
/// with their titles (one query when they weren't all read).
/// The header a filter's form sends with the name of its filter, so the list that comes back
/// has that filter's records to pick from.
pub(crate) const FILTER_HEADER: &str = "navis-filter";

/// The header the script sends, with a filter's name, when it fetches the records that filter
/// offers as its form opens: the list stays at its address.
pub(crate) const OPTIONS_HEADER: &str = "navis-filter-options";

pub(super) async fn relation_filters<M: Model>(
    request: &Request,
    shape: &Shape<'_, M>,
    state: &ListState,
    slug: &str,
    cx: &ViewContext<'_>,
) -> laravel::Result<HashMap<&'static str, list::RelationFilter>> {
    let mut filters = HashMap::new();
    let chosen = shape.chosen(state);
    // A list the script swaps in leaves a filter's records out until its form opens, which asks
    // for them by name; a whole page has them all, so the filters work without the script.
    let swapped = request.header("hx-request") == Some("true");
    let wanted = request.header(FILTER_HEADER).or_else(|| request.header(OPTIONS_HEADER));
    for filter in shape.filters() {
        let Some(by) = &filter.relation else {
            continue;
        };
        if let FilterRelation::Morph { parses, .. } = by {
            let kinds: Vec<_> = seen_kinds(cx, *parses)
                .map(|related| (related.info().morph, related.info().plural(cx.i18n, cx.lang)))
                .collect();
            if !kinds.is_empty() {
                let view = list::RelationFilter {
                    kinds,
                    ..Default::default()
                };
                filters.insert(filter.name, view);
            }
            continue;
        }
        let Some((model, related)) = by.related().and_then(|model| Some((model, seen_model(cx, model)?))) else {
            continue;
        };
        let mut view = list::RelationFilter::default();
        if matches!(filter.shape, FilterShape::Records) {
            let owner = match by {
                FilterRelation::BelongsTo { owner, .. } => *owner,
                _ => None,
            };
            let picker = form::Picker {
                related: model,
                narrowing: None,
                owner,
                title: None,
                creatable: false,
                editable: false,
                many: false,
            };
            let keys = chosen
                .iter()
                .find(|(spec, _)| spec.name == filter.name)
                .and_then(|(_, chosen)| match chosen {
                    Chosen::Records(keys) => Some(keys.as_slice()),
                    _ => None,
                });
            if swapped && wanted != Some(filter.name) {
                view.later = true;
                if let Some(keys) = keys {
                    view.picked = related.picked_records(request, owner, keys).await?;
                }
                filters.insert(filter.name, view);
                continue;
            }
            view.all = related.offer(request, &picker, None).await?.all;
            if let Some(keys) = keys {
                view.picked = match &view.all {
                    Some(all) => all
                        .iter()
                        .filter(|record| keys.contains(&record.key))
                        .cloned()
                        .collect(),
                    None => related.picked_records(request, owner, keys).await?,
                };
            }
            if view.all.is_none() {
                let url = cx.panel.url(&format!("/pick/{slug}/filters/{}", filter.name));
                let back = state.with_page(1).url(cx.here);
                view.pick = Some(list::FilterPick {
                    choose: format!("{url}?back={}", list::encode(&back)),
                    url,
                });
            }
        }
        filters.insert(filter.name, view);
    }
    Ok(filters)
}

/// The column of related records that points back to other rows, and, when a morph-to does, the
/// column that says what they are with the name it holds for them.
pub(super) type PointsBack = (&'static str, Option<(&'static str, &'static str)>);

/// The related records' column that points back to the rows of `parent`'s relation `name`, with
/// the column and the name that say what the rows are when a morph-to points back; and the rows'
/// column it holds the value of, named with the rows' table.
fn pointing_back<M: Model>(
    cx: &ViewContext<'_>,
    (info, relations): (&Info, &[RelationSpec]),
    name: &str,
    related: &Arc<dyn AnyResource>,
) -> laravel::Result<(PointsBack, String)> {
    let back = relations
        .iter()
        .find(|relation| relation.name == name)
        .and_then(|relation| {
            crate::relation::inverse(&cx.panel.resources, info, relation)
                .ok()
                .flatten()
        })
        .and_then(|back| related.relations().iter().find(|relation| relation.name == back));
    match back.map(|relation| &relation.kind) {
        Some(RelationKind::BelongsTo { foreign_key, owner }) => {
            let held = owner.map_or(M::META.key.name(), |owner| owner.name);
            Ok(((foreign_key, None), format!("{}.{held}", M::META.table)))
        }
        Some(RelationKind::MorphTo { type_column, id_column }) => Ok((
            (id_column, Some((type_column, info.morph))),
            format!("{}.{}", M::META.table, M::META.key.name()),
        )),
        _ => Err(laravel::Error::msg(format!(
            "Navis: `{}::{name}` has no relation back that a sort could follow",
            M::META.name
        ))),
    }
}

/// The resource of the model `model`, when the user sees it.
pub(super) fn seen_model<'a>(cx: &ViewContext<'a>, model: TypeId) -> Option<&'a Arc<dyn AnyResource>> {
    let related = of_model(&cx.panel.resources, model).ok().flatten()?;
    cx.visible.contains(&related.info().slug).then_some(related)
}

/// The resource of the model a morph-to names `morph`, when the user sees it.
fn seen_morph<'a>(cx: &ViewContext<'a>, morph: &str) -> Option<&'a dyn AnyResource> {
    let seen = Seen {
        resources: &cx.panel.resources,
        visible: cx.visible,
    };
    seen.of_morph(morph)
}

/// The resources the user sees of the models a morph-to leads to: those whose morph name `parses`
/// knows.
fn seen_kinds<'a>(
    cx: &ViewContext<'a>,
    parses: fn(&str) -> bool,
) -> impl Iterator<Item = &'a Arc<dyn AnyResource>> + use<'a> {
    let (resources, visible) = (&cx.panel.resources, cx.visible);
    let of_kind = move |related: &&Arc<dyn AnyResource>| {
        let info = related.info();
        parses(info.morph) && visible.contains(&info.slug)
    };
    resources.values().filter(of_kind)
}

/// Columns of relations that lead to one related resource and read one of its columns, the key
/// or `owner`: their records are read with one query.
pub(super) struct RelatedGroup<'a, 'c, M> {
    pub(super) resource: &'a Arc<dyn AnyResource>,
    pub(super) owner: Option<&'static str>,
    pub(super) columns: Vec<&'c ColumnSpec<M>>,
    /// The morph-to columns some of whose rows may lead to the resource.
    pub(super) morphs: Vec<&'c ColumnSpec<M>>,
}

impl<M: std::fmt::Debug> RelatedGroup<'_, '_, M> {
    /// The values of the rows that lead to the group's records: what the belongs-to columns'
    /// rows hold, and the keys the to-many columns loaded (`many`, by column, by row).
    fn values(&self, rows: &[M], many: &HashMap<String, Vec<ManyCell>>) -> Vec<laravel::db::Value<'static>> {
        let mut values = Vec::new();
        for column in &self.columns {
            match many.get(column.name.as_ref()) {
                Some(cells) => {
                    for cell in cells {
                        if let ManyCell::Titles { keys, .. } = cell {
                            values.extend(keys.iter().map(ManyCell::value));
                        }
                    }
                }
                None => values.extend(rows.iter().map(|row| column.read.value(row).into_owned())),
            }
        }
        let kind = self.resource.info().morph;
        for column in &self.morphs {
            let Some(morph) = &column.morph else {
                continue;
            };
            let of_kind = rows.iter().filter(|row| morph.kind(row).as_deref() == Some(kind));
            values.extend(of_kind.map(|row| column.read.value(row).into_owned()));
        }
        values
    }
}

/// The table's columns of relations that show related records' titles or values, of related
/// resources the user sees, grouped by that resource and the related column the rows hold.
pub(super) fn related_groups<'a, 'c, M: Model>(
    shape: &Shape<'c, M>,
    cx: &ViewContext<'a>,
) -> Vec<RelatedGroup<'a, 'c, M>> {
    let mut groups: Vec<RelatedGroup<'a, 'c, M>> = Vec::new();
    for column in shape.columns() {
        if let Some(morph) = &column.morph {
            for resource in seen_kinds(cx, morph.parses) {
                group_of(&mut groups, resource, None).morphs.push(column);
            }
            continue;
        }
        let (resource, owner) = match (&column.relation, &column.many) {
            (Some(relation), _) => (seen_related(cx, relation), relation.owner),
            (None, Some(many)) if matches!(many.shows, Many::Titles(_)) => (seen_model(cx, many.related), None),
            _ => continue,
        };
        let Some(resource) = resource else {
            continue;
        };
        group_of(&mut groups, resource, owner).columns.push(column);
    }
    groups
}

/// The group of `groups` that reads `resource`'s records by `owner`, added when there is none.
fn group_of<'g, 'a, 'c, M>(
    groups: &'g mut Vec<RelatedGroup<'a, 'c, M>>,
    resource: &'a Arc<dyn AnyResource>,
    owner: Option<&'static str>,
) -> &'g mut RelatedGroup<'a, 'c, M> {
    let found = groups
        .iter()
        .position(|group| group.resource.info().slug == resource.info().slug && group.owner == owner);
    let at = found.unwrap_or(groups.len());
    if found.is_none() {
        groups.push(RelatedGroup {
            resource,
            owner,
            columns: Vec::new(),
            morphs: Vec::new(),
        });
    }
    &mut groups[at]
}

/// The columns of related models `columns` show.
pub(super) fn shows_of<M>(columns: &[&ColumnSpec<M>]) -> Vec<&'static str> {
    let mut shows = Vec::new();
    for column in columns {
        if let Some(show) = column.relation.as_ref().and_then(|relation| relation.show)
            && !shows.contains(&show)
        {
            shows.push(show);
        }
    }
    shows
}

/// The to-many columns' values in `rows`, by column, by row; written by the framework beside
/// each row's columns, read through its JSON. A column whose related resource the user doesn't
/// see has none.
pub(crate) fn many_values<M: Model + serde::Serialize>(
    shape: &Shape<'_, M>,
    rows: &[M],
    cx: &ViewContext<'_>,
) -> HashMap<String, Vec<ManyCell>> {
    let columns: Vec<_> = shape
        .columns()
        .into_iter()
        .filter_map(|column| column.many.as_ref().map(|many| (column.name.to_string(), many)))
        .filter_map(|(name, many)| seen_model(cx, many.related).map(|related| (name, many, related.key_field())))
        .collect();
    if columns.is_empty() {
        return HashMap::new();
    }
    let rows: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| serde_json::to_value(row).unwrap_or_default())
        .collect();
    columns
        .into_iter()
        .map(|(name, many, key)| {
            let reader = many.reader();
            (name, rows.iter().map(|row| reader.read(row, key)).collect())
        })
        .collect()
}

/// What the columns of relations show for `rows`, whose to-many columns hold `many`: one query
/// for each related resource.
pub(super) async fn page_titles<'a, M: Model + std::fmt::Debug>(
    request: &Request,
    shape: &Shape<'_, M>,
    rows: &[M],
    many: &HashMap<String, Vec<ManyCell>>,
    cx: &ViewContext<'a>,
) -> laravel::Result<HashMap<String, ColumnTitles<'a>>> {
    let mut titles = HashMap::new();
    for column in shape.columns() {
        if column.relation.is_some() || column.many.is_some() {
            titles.insert(column.name.to_string(), ColumnTitles::Hidden);
        } else if column.morph.is_some() {
            titles.insert(column.name.to_string(), ColumnTitles::Kinds(HashMap::new()));
        }
    }
    for group in related_groups(shape, cx) {
        let shows = shows_of(&group.columns);
        let values = group.values(rows, many);
        let related = group.resource;
        let records = Arc::new(related.records(request, group.owner, &shows, values).await?);
        let link = cx.panel.url(&format!("/{}", related.info().slug));
        for column in group.morphs {
            if let Some(ColumnTitles::Kinds(kinds)) = titles.get_mut(column.name.as_ref()) {
                let titles = KindTitles {
                    label: related.info().label(cx.i18n, cx.lang),
                    link: link.clone(),
                    records: Arc::clone(&records),
                };
                kinds.insert(related.info().morph, titles);
            }
        }
        for column in group.columns {
            let show = column.relation.as_ref().and_then(|relation| relation.show);
            titles.insert(
                column.name.to_string(),
                ColumnTitles::Shown {
                    records: Arc::clone(&records),
                    link: link.clone(),
                    look: show.and_then(|show| related.look(show)),
                },
            );
        }
    }
    Ok(titles)
}

/// The records of `query` whose column `by` holds one of `values`: each value asked once, and
/// no query without any.
pub(super) async fn related_rows<M: Model>(
    query: Builder<M>,
    by: &'static str,
    values: Vec<laravel::db::Value<'static>>,
) -> laravel::Result<Vec<M>> {
    let mut seen = HashSet::new();
    let values: Vec<_> = values
        .into_iter()
        .filter(|value| {
            cell::read(value.clone())
                .1
                .is_some_and(|value| seen.insert(value.plain()))
        })
        .collect();
    if values.is_empty() {
        return Ok(Vec::new());
    }
    query.filter(laravel::db::col(by).is_in(values)).get().await
}

/// A related record as a relation's column shows it: titled by its resource, with the values of
/// its columns `shows`.
pub(super) fn titled<R: Resource>(row: &R::Model, shows: &[&'static str], edit: bool, view: bool) -> Titled {
    let values = shows
        .iter()
        .filter_map(|show| {
            let field = <R::Model as Model>::META
                .columns
                .iter()
                .find(|field| field.name == *show)?;
            Some((
                *show,
                crate::encrypted::shown(row, field.field, (field.value)(row)).into_owned(),
            ))
        })
        .collect();
    Titled {
        title: R::title(row),
        key: list::key_of(row),
        values,
        edit,
        view,
    }
}

/// A record offered, as a select's option.
/// A value a form sent for one field, as text.
pub(super) fn text_of(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}
