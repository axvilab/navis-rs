//! A relation to a model without a resource can't show or pick its records, so the application
//! stops at start. In a binary of its own: the resource below breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::Resource;
use support::{User, sqlite};

#[model]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

pub struct Notes;

#[navis::resource(relations(author))]
impl Resource for Notes {
    type Model = Note;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `Note::author` of `Notes` leads to `User`, which has no resource; add one (`const IN_MENU: bool = false` keeps it out of the menu)"
)]
async fn a_relation_to_a_model_without_a_resource_stops_the_application() {
    let _ = support::app(sqlite()).await;
}
