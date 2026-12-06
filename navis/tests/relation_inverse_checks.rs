//! A relation whose records have two relations back to the parent doesn't say which one makes
//! a record the parent's, so the application stops at start and asks for `by`. In a binary of
//! its own: the resources below break every app built here.

mod support;

use laravel::model::{BelongsTo, HasMany, model};
use navis::Resource;
use support::sqlite;

#[model]
pub struct Topic {
    pub id: i64,
    pub title: String,
    #[has_many]
    pub replies: HasMany<Reply>,
}

/// A reply belongs to its topic and may quote another: two relations back to `Topic`.
#[model]
pub struct Reply {
    pub id: i64,
    pub topic_id: i64,
    pub quoted_topic_id: Option<i64>,
    #[belongs_to]
    pub topic: BelongsTo<Topic>,
    #[belongs_to(foreign_key = "quoted_topic_id")]
    pub quoted: BelongsTo<Option<Topic>>,
}

pub struct Topics;

#[navis::resource(relations(replies))]
impl Resource for Topics {
    type Model = Topic;
}

pub struct Replies;

#[navis::resource(relations(topic, quoted))]
impl Resource for Replies {
    type Model = Reply;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `Topic::replies` of `Topics`: `Reply` has 2 relations back to `Topic` (`topic`, `quoted`); say which: `replies(by = Reply::topic)`"
)]
async fn two_relations_back_stop_the_application() {
    let _ = support::app(sqlite()).await;
}
