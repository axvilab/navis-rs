//! The records a bulk action, a download or "Detach" is sent for: the selected rows, or every
//! record their list matches.

use super::*;

/// The records a request from the bar of the selected rows names.
#[derive(Default)]
pub(super) struct Selected {
    /// Their keys, each once.
    pub(super) keys: Vec<String>,
    /// They are more than an action takes at once.
    pub(super) too_many: bool,
    /// Sent for every record a list matches, not for these keys.
    pub(super) all: Option<AllMatching>,
}

/// Every record a list matches, as the request named them.
pub(super) struct AllMatching {
    /// The list's address, with its tab, search and filters.
    pub(super) list: String,
    /// How many there are now.
    pub(super) count: u64,
    /// There are more than the user was shown.
    pub(super) grown: bool,
    /// The related list it is, as a `via` names it; none for the resource's own.
    pub(super) via: Option<String>,
}

impl Selected {
    /// The rows `keys` names, at most `limit` of them.
    pub(super) fn rows(mut keys: Vec<String>, limit: usize) -> Self {
        let mut seen = std::collections::HashSet::new();
        keys.retain(|key| seen.insert(key.clone()));
        Self {
            too_many: keys.len() > limit,
            keys,
            all: None,
        }
    }

    /// Whether there are more records than the user was shown when they chose all of them.
    pub(super) fn grown(&self) -> bool {
        self.all.as_ref().is_some_and(|all| all.grown)
    }
}

/// What is wrong with a request for every record of a list whose address isn't the list's.
#[derive(Debug)]
pub(crate) struct WrongList;

impl WrongList {
    /// What the user reads of it.
    pub(crate) const TITLE: &str = "Nothing was done";
    pub(crate) const BODY: &str = "The list has changed. Open it again and select its records once more.";
}

impl std::fmt::Display for WrongList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::BODY)
    }
}

impl std::error::Error for WrongList {}

/// The records a request names: the rows `keys`, or, with `_all`, how many the user was shown,
/// every record of the list `_list` names, read anew here as its page reads it. A `_list` that is
/// missing or broken, another resource's, or not as the panel writes it now is a 422: never the
/// plain table, which would be every record.
pub(super) async fn selected<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    (keys, all, list): (Vec<String>, Option<&str>, Option<&str>),
) -> laravel::Result<Selected> {
    let Some(all) = all else {
        return Ok(Selected::rows(keys, resource.bulk_limit()));
    };
    let wrong = || laravel::Error::new(StatusCode::UNPROCESSABLE_ENTITY, WrongList);
    let shown: u64 = all.parse().map_err(|_| wrong())?;
    let list = list.ok_or_else(wrong)?;
    let path = list.split('?').next().unwrap_or(list);
    let url = state.0.url(&format!("/{}", resource.info().slug));
    let (here, via, related) = if path == url {
        (url.clone(), None, None)
    } else {
        let via = path.strip_prefix(&state.0.url("/related/")).ok_or_else(wrong)?;
        let found = match via_list(state, visit, request, resource, via).await {
            Err(error) if error.status() == StatusCode::NOT_FOUND => return Err(wrong()),
            found => found?,
        };
        if found.base.list.card {
            return Err(wrong());
        }
        let here = state.0.url(&format!("/related/{}", found.via));
        (here, Some(found.via), Some((found.base.query, found.base.left_out)))
    };
    let plural = resource.info().plural(&state.0.i18n, &visit.lang);
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &here,
        plural: &plural,
        columns: &Choices::default(),
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let found = resource
        .matching(request, related, list, &cx)
        .await?
        .ok_or_else(wrong)?;
    Ok(Selected {
        keys: found.keys,
        too_many: found.too_many,
        all: Some(AllMatching {
            list: list.to_owned(),
            count: found.count,
            grown: found.count > shown,
            via,
        }),
    })
}

/// What is said of more records than an action of `resource` takes at once.
pub(super) fn too_many(state: &State, lang: &str, resource: &dyn AnyResource) -> Notice {
    let limit = i64::try_from(resource.bulk_limit()).unwrap_or(i64::MAX);
    Notice::new(
        Color::Warning,
        state.0.i18n.choice(
            lang,
            "Nothing was done: select at most one record at a time.|Nothing was done: select at most :count records at a time.",
            limit,
            &[],
        ),
    )
}

/// What is said where more records match now than the user was shown.
pub(super) fn more_match(state: &State, lang: &str, count: u64) -> String {
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    let text = "The list has grown: :count record matches now.|The list has grown: :count records match now.";
    state.0.i18n.choice(lang, text, count, &[])
}

/// `POST {panel}/{resource}/export`: the selected records, or every record their list matches, as
/// CSV, for whoever may see the table, when it offers that. One that came to match since the page
/// was drawn is in the file.
pub(crate) async fn export_selected<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let sent: ActionSent = request.validate().await?;
    let named = (sent.records, sent.all.as_deref(), sent.list.as_deref());
    let selected = selected(&state, &visit, &request, resource.as_ref(), named).await?;
    if selected.too_many || selected.keys.is_empty() {
        let back = back_to(&state, resource.as_ref(), sent.back.as_deref());
        let notices = match selected.too_many {
            true => vec![too_many(&state, &visit.lang, resource.as_ref())],
            false => Vec::new(),
        };
        return back_with(&state.0, &request, notices, back).await;
    }
    let order = sent.list.as_deref().and_then(|list| list.split_once('?'));
    let order = ListState::from_query(order.map_or("", |(_, query)| query));
    csv_of(
        &state,
        &visit,
        &request,
        resource.as_ref(),
        &order,
        Some(&selected.keys),
    )
    .await
}
