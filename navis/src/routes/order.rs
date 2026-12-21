//! A row of a list taken to another place, in the order users give the rows.

use super::*;
use crate::resource::{Moved, RowPlace};

/// Where the row goes, the page to come back to, and the related list it is in.
#[laravel::input]
#[validate(anyone)]
struct MoveSent {
    /// The key of the record it comes to stand before, or after.
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
    /// Past the one above or below it: `up` or `down`.
    #[serde(default)]
    way: Option<String>,
    #[serde(default)]
    back: Option<String>,
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

impl MoveSent {
    fn place(&self) -> Option<RowPlace> {
        match (&self.before, &self.after, self.way.as_deref()) {
            (Some(key), None, None) => Some(RowPlace::Before(key.clone())),
            (None, Some(key), None) => Some(RowPlace::After(key.clone())),
            (None, None, Some("up")) => Some(RowPlace::Up),
            (None, None, Some("down")) => Some(RowPlace::Down),
            _ => None,
        }
    }
}

/// Whether the related list `list` of `parent` lets its rows be put in another order: one of a
/// has-many that opens its records to change. Through a join table or other records the order would
/// be the one the records have everywhere, not the list's.
pub(super) fn orders_rows(parent: &dyn AnyResource, list: &crate::relation::ListSpec) -> bool {
    let mut relations = parent.relations().iter();
    let direct = relations.any(|relation| relation.name == list.relation && relation.is_direct());
    direct && list.edit && !list.card
}

/// `POST {panel}/{resource}/{key}/_move`: takes the record to another place in the resource's list, or
/// in the related list `_via` names. The place is one in the whole list, whatever part of it the page
/// showed.
pub(crate) async fn move_row<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, key)): Address<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?.as_ref();
    let sent: MoveSent = request.validate().await?;
    let place = sent.place().ok_or_else(|| laravel::abort(422))?;
    let base = match sent_via(&state, sent.via.as_deref(), sent.back.as_deref()) {
        None => None,
        Some(via) => {
            let list = via_list(&state, &visit, &request, resource, &via).await?;
            if !orders_rows(list.parent.as_ref(), &list.base.list) {
                return Err(laravel::abort(403));
            }
            Some(list.base.query)
        }
    };
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let notice = match resource.move_row(&request, base, &key, &place).await {
        Ok(Moved::Done) => None,
        Ok(Moved::Missing) => return Err(laravel::abort(404)),
        Ok(Moved::Changed) => Some(Notice::new(
            Color::Warning,
            text("Nothing was moved: the list has changed."),
        )),
        Err(error) => match error.downcast_ref::<InvalidInput>() {
            // What the model's hook found wrong.
            Some(errors) => {
                let mut notice = Notice::new(Color::Danger, text("Not saved"));
                let said: Vec<&str> = errors.errors().values().flatten().map(String::as_str).collect();
                notice.body = Some(said.join(" "));
                Some(notice)
            }
            None => return Err(error),
        },
    };
    let notices: Vec<Notice> = notice.into_iter().collect();
    if request.header("hx-request") == Some("true") {
        // The script asks for the list again, as it is shown by then.
        let notices = sent_notices(&state.0, &request, notices);
        return with_notices(&state.0, &request, StatusCode::NO_CONTENT.into_response(), notices).await;
    }
    let back = back_on(&state, resource, &request, sent.back.as_deref());
    back_with(&state.0, &request, notices, back).await
}
