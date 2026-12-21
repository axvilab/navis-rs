//! Pages whose address ends in a key, for rows of the application's own that aren't records: the
//! key from the framework's `Params`, links built from types, no entry in the menu, forms.

mod support;

use std::sync::Mutex;

use laravel::routing::Params;
use laravel::testing::prelude::*;
use navis::block::Text;
use navis::{Done, InputForm, Page, PageContext};
use support::{User, app_with, sqlite};

/// The notes written on traces, by the trace's id.
static NOTES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

#[laravel::input]
#[validate(anyone)]
pub struct TraceNote {
    #[validate(required)]
    pub note: String,
}

/// One trace, at `/admin/trace/{id}`.
#[navis::page(label = "Trace")]
async fn trace(_cx: PageContext<User>, Params(id): Params<String>) -> navis::Result<Page> {
    Ok(Page::new(format!("Trace {id}"))
        .add(Text::new(format!("Spans of {id}")))
        .add(InputForm::new().run(write_note)))
}

async fn write_note(_cx: PageContext<User>, Params(id): Params<String>, input: TraceNote) -> navis::Result<Done> {
    NOTES.lock().expect("the notes").push((id, input.note));
    Ok(Done::notice("Noted"))
}

/// One job, by its number, at `/admin/jobs/{number}`.
#[navis::page(slug = "jobs")]
async fn job(_cx: PageContext<User>, Params(number): Params<u64>) -> navis::Result<Page> {
    Ok(Page::new(format!("Job {number}")))
}

#[tokio::test]
async fn a_page_takes_the_key_at_the_end_of_its_address() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    app.get("/admin/trace/4bf92f35")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Trace 4bf92f35")
        .assert_see("Spans of 4bf92f35");
    // Without its key there is no such page, and a key of another type is none either.
    app.get("/admin/trace").acting_as(&admin).await.assert_not_found();
    app.get("/admin/jobs/7")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Job 7");
    app.get("/admin/jobs/seven").acting_as(&admin).await.assert_not_found();
}

#[tokio::test]
async fn its_address_is_built_from_its_type_and_it_isn_t_in_the_menu() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let (trace, job) = app
        .scope(async || {
            Ok::<_, laravel::Error>((
                navis::url::page_for::<trace>("a b/c").to_string(),
                navis::url::page_for::<job>(7_u64).to_string(),
            ))
        })
        .await
        .unwrap();
    assert_eq!(trace, "/admin/trace/a%20b%2Fc");
    assert_eq!(job, "/admin/jobs/7");
    app.get(&trace)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Trace a b/c");
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("href=\"/admin/trace")
        .assert_dont_see("href=\"/admin/jobs");
}

#[tokio::test]
async fn its_form_is_sent_to_its_address() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    app.get("/admin/trace/t1")
        .acting_as(&admin)
        .await
        .assert_see("action=\"/admin/trace/t1\"");
    app.post("/admin/trace/t1")
        .acting_as(&admin)
        .form([("_form", "write_note"), ("note", "slow query")])
        .await
        .assert_redirect_to("/admin/trace/t1");
    assert_eq!(
        *NOTES.lock().expect("the notes"),
        [("t1".to_owned(), "slow query".to_owned())]
    );
}
