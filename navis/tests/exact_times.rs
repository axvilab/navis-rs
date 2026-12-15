//! Times in forms: a box goes to the minute, so a time nobody changed is saved as the record
//! keeps it, to the microsecond, and one the user changed as typed.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use laravel::time::civil::{DateTime, Time};
use navis::{Action, Actions, Done, RecordContext, Resource};
use support::{User, app, on_each_database};

#[model]
pub struct Shift {
    pub id: i64,
    pub title: String,
    pub starts_at: Timestamp,
    pub ends_at: Option<Timestamp>,
    pub planned: DateTime,
    pub done: Option<DateTime>,
    pub opens: Time,
    pub closes: Option<Time>,
}

#[laravel::input(fills = Shift)]
#[validate(anyone)]
pub struct ShiftInput {
    #[validate(required)]
    pub title: String,
    pub starts_at: Timestamp,
    #[validate(after(starts_at))]
    pub ends_at: Option<Timestamp>,
    pub planned: DateTime,
    pub done: Option<DateTime>,
    pub opens: Time,
    pub closes: Option<Time>,
}

/// What the row action asks: the record's own times.
#[laravel::input(fills = Shift)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Move {
    #[validate(required)]
    pub title: String,
    pub starts_at: Timestamp,
    pub done: Option<DateTime>,
    pub opens: Time,
}

pub struct Shifts;

#[navis::resource(input = ShiftInput)]
impl Resource for Shifts {
    type Model = Shift;

    fn actions(actions: Actions<Shift>) -> Actions<Shift> {
        actions
            .row(Action::replicate().except([Shift::closes]))
            .row(
                Action::new("Move").run(async |cx: RecordContext<User, Shift>, input: Move| {
                    let mut shift = cx.into_record();
                    laravel::model::update!(shift {
                        title: input.title,
                        starts_at: input.starts_at,
                        done: input.done,
                        opens: input.opens,
                    })
                    .await?;
                    Ok(Done::default())
                }),
            )
    }
}

const FIELDS: [&str; 7] = ["title", "starts_at", "ends_at", "planned", "done", "opens", "closes"];

type Sent = Vec<(&'static str, String)>;

/// The application with three shifts: one with every time, one with only those it must have, and
/// one in the hour Kyiv's clocks show twice, the second time round.
async fn shifts(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("shifts", |table| {
                    table.id();
                    table.string("title");
                    table.timestamp("starts_at");
                    table.timestamp("ends_at").nullable();
                    table.date_time("planned");
                    table.date_time("done").nullable();
                    table.time("opens");
                    table.time("closes").nullable();
                })
                .await
        })
        .await?;
        create!(Shift {
            title: "Full",
            starts_at: "2026-12-04T08:30:15.123456Z".parse::<Timestamp>()?,
            ends_at: "2026-12-04T08:30:45.000001Z".parse::<Timestamp>()?,
            planned: "2026-12-04T08:30:59.999999".parse::<DateTime>()?,
            done: "2026-12-04T09:00:01".parse::<DateTime>()?,
            opens: "08:30:07.654321".parse::<Time>()?,
            closes: "17:45:30".parse::<Time>()?,
        })
        .await?;
        create!(Shift {
            title: "Open",
            starts_at: "2026-12-04T08:30:15.123456Z".parse::<Timestamp>()?,
            planned: "2026-12-04T08:30:59.999999".parse::<DateTime>()?,
            opens: "08:30:07.654321".parse::<Time>()?,
        })
        .await?;
        create!(Shift {
            title: "Night",
            starts_at: "2026-10-25T01:30:00Z".parse::<Timestamp>()?,
            planned: "2026-10-25T03:30:00".parse::<DateTime>()?,
            opens: "03:30:00".parse::<Time>()?,
        })
        .await
    })
    .await?;
    Ok((app, admin))
}

async fn shift(app: &Application, id: i64) -> laravel::Result<Shift> {
    app.scope(async || Shift::find_or_fail(id).await).await
}

fn assert_same_times(after: &Shift, before: &Shift) {
    assert_eq!(after.starts_at, before.starts_at);
    assert_eq!(after.ends_at, before.ends_at);
    assert_eq!(after.planned, before.planned);
    assert_eq!(after.done, before.done);
    assert_eq!(after.opens, before.opens);
    assert_eq!(after.closes, before.closes);
}

/// The value of the form's field `name`, as a browser sends it back.
fn shown(page: &TestResponse, name: &str) -> String {
    let text = page.text();
    let at = text
        .find(&format!("id=\"nv-field-{name}\""))
        .unwrap_or_else(|| panic!("the form has no field `{name}`"));
    let start = text[..at].rfind('<').unwrap();
    let tag = &text[start..start + text[start..].find('>').unwrap()];
    tag.split_once(" value=\"")
        .map(|(_, value)| value.split('"').next().unwrap().to_owned())
        .unwrap_or_default()
}

/// What the form sends when nobody changes anything in `fields`.
fn unchanged(page: &TestResponse, fields: &[&'static str]) -> Sent {
    fields.iter().map(|name| (*name, shown(page, name))).collect()
}

/// `sent` with another value for `name`.
fn with(mut sent: Sent, name: &'static str, value: &str) -> Sent {
    sent.retain(|(field, _)| *field != name);
    sent.push((name, value.to_owned()));
    sent
}

/// A request as the script sends a form from its page.
fn by_script(request: TestRequest) -> TestRequest {
    request.header("hx-request", "true").header("hx-target", "nv-page-form")
}

async fn an_unchanged_save_keeps_every_digit(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    for id in [1, 2, 3] {
        let before = shift(&app, id).await?;
        let page = app.get(format!("/admin/shifts/{id}/edit")).acting_as(&admin).await;
        page.assert_ok();
        let sent = with(unchanged(&page, &FIELDS), "title", "Renamed");
        app.post(format!("/admin/shifts/{id}"))
            .acting_as(&admin)
            .form(sent.clone())
            .await
            .assert_redirect_to("/admin/shifts");
        let after = shift(&app, id).await?;
        assert_eq!(after.title, "Renamed");
        assert_same_times(&after, &before);
        by_script(app.post(format!("/admin/shifts/{id}")).acting_as(&admin))
            .form(with(sent, "title", "By script"))
            .await
            .assert_ok();
        let after = shift(&app, id).await?;
        assert_eq!(after.title, "By script");
        assert_same_times(&after, &before);
    }
    // The boxes still go to the minute.
    let page = app.get("/admin/shifts/1/edit").acting_as(&admin).await;
    assert_eq!(shown(&page, "starts_at"), "2026-12-04T10:30");
    assert_eq!(shown(&page, "planned"), "2026-12-04T08:30");
    assert_eq!(shown(&page, "opens"), "08:30");
    Ok(())
}

async fn a_changed_time_is_saved_as_typed(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    let page = app.get("/admin/shifts/1/edit").acting_as(&admin).await;
    let mut sent = unchanged(&page, &FIELDS);
    for (name, value) in [
        ("ends_at", "2026-12-04T10:31"),
        ("planned", "2026-12-04T08:31"),
        ("done", ""),
        ("opens", "08:31"),
        ("closes", ""),
    ] {
        sent = with(sent, name, value);
    }
    app.post("/admin/shifts/1")
        .acting_as(&admin)
        .form(sent)
        .await
        .assert_redirect_to("/admin/shifts");
    let after = shift(&app, 1).await?;
    assert_eq!(after.starts_at, "2026-12-04T08:30:15.123456Z".parse()?, "left alone");
    assert_eq!(after.ends_at, Some("2026-12-04T08:31:00Z".parse()?));
    assert_eq!(after.planned, "2026-12-04T08:31:00".parse()?);
    assert_eq!(after.done, None);
    assert_eq!(after.opens, "08:31:00".parse()?);
    assert_eq!(after.closes, None);
    Ok(())
}

/// The form is compared with the record as it is when it is saved.
async fn a_record_changed_meanwhile_takes_what_the_form_sent(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    let page = app.get("/admin/shifts/1/edit").acting_as(&admin).await;
    app.scope(async || {
        let mut shift = Shift::find_or_fail(1_i64).await?;
        laravel::model::update!(shift {
            planned: "2026-12-05T12:00:33".parse::<DateTime>()?,
            opens: "08:30:50".parse::<Time>()?,
        })
        .await
    })
    .await?;
    app.post("/admin/shifts/1")
        .acting_as(&admin)
        .form(unchanged(&page, &FIELDS))
        .await
        .assert_redirect_to("/admin/shifts");
    let after = shift(&app, 1).await?;
    // Another time than the record has now: the form's wins, as any field's does.
    assert_eq!(after.planned, "2026-12-04T08:30:00".parse()?);
    // The same minute: the record keeps its newer seconds.
    assert_eq!(after.opens, "08:30:50".parse()?);
    Ok(())
}

async fn a_form_sent_back_shows_what_was_sent(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    let before = shift(&app, 1).await?;
    let page = app.get("/admin/shifts/1/edit").acting_as(&admin).await;
    let wrong = with(unchanged(&page, &FIELDS), "title", "");
    let in_place = by_script(app.post("/admin/shifts/1").acting_as(&admin))
        .form(wrong.clone())
        .await;
    in_place.assert_unprocessable();
    let sent = app
        .post("/admin/shifts/1")
        .acting_as(&admin)
        .from("/admin/shifts/1/edit")
        .form(wrong.clone())
        .await;
    sent.assert_redirect_back_with_errors(&["title"]);
    let again = app
        .get("/admin/shifts/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    for page in [&in_place, &again] {
        assert_eq!(unchanged(page, &FIELDS), in_the_forms_order(&wrong));
        app.post("/admin/shifts/1")
            .acting_as(&admin)
            .form(with(unchanged(page, &FIELDS), "title", "Right"))
            .await
            .assert_redirect_to("/admin/shifts");
        assert_same_times(&shift(&app, 1).await?, &before);
    }
    Ok(())
}

/// `sent` in the order of the form's fields.
fn in_the_forms_order(sent: &Sent) -> Sent {
    FIELDS
        .iter()
        .filter_map(|name| sent.iter().find(|(field, _)| field == name).cloned())
        .collect()
}

async fn a_row_action_gets_the_records_times(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    let asked = ["title", "starts_at", "done", "opens"];
    for id in [1, 2, 3] {
        let before = shift(&app, id).await?;
        let key = ("records[]", id.to_string());
        let page = app
            .post("/admin/shifts/actions/move")
            .acting_as(&admin)
            .form([key.clone()])
            .await;
        page.assert_ok();
        let mut sent = unchanged(&page, &asked);
        sent.extend([key, ("_run", "1".to_owned())]);
        app.post("/admin/shifts/actions/move")
            .acting_as(&admin)
            .form(with(sent.clone(), "title", "Moved"))
            .await
            .assert_redirect_to("/admin/shifts");
        let after = shift(&app, id).await?;
        assert_eq!(after.title, "Moved");
        assert_same_times(&after, &before);
        by_script(app.post("/admin/shifts/actions/move").acting_as(&admin))
            .form(with(sent.clone(), "title", ""))
            .await
            .assert_unprocessable()
            .assert_see(&format!("value=\"{}\"", shown(&page, "opens")));
        by_script(app.post("/admin/shifts/actions/move").acting_as(&admin))
            .form(with(sent, "opens", "09:15"))
            .await
            .assert_ok();
        let after = shift(&app, id).await?;
        assert_eq!(after.starts_at, before.starts_at);
        assert_eq!(after.opens, "09:15:00".parse()?);
    }
    Ok(())
}

async fn a_copy_keeps_every_digit(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shifts(connection).await?;
    let before = shift(&app, 1).await?;
    let page = app
        .get("/admin/shifts/create?replicate=1&except=closes")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("name=\"_replicate\" value=\"1\"")
        .assert_see("name=\"_except\" value=\"closes\"");
    let mut sent = unchanged(&page, &FIELDS);
    sent.extend([("_replicate", "1".to_owned()), ("_except", "closes".to_owned())]);
    app.post("/admin/shifts")
        .acting_as(&admin)
        .form(sent.clone())
        .await
        .assert_redirect_to("/admin/shifts");
    let copy = shift(&app, 4).await?;
    assert_eq!(copy.closes, None);
    assert_same_times(
        &Shift {
            closes: before.closes,
            ..copy
        },
        &before,
    );
    // Left out of the copy, the time was typed, though the record copied has the same minute.
    let refused = by_script(app.post("/admin/shifts").acting_as(&admin))
        .form(with(with(sent.clone(), "closes", "17:45"), "title", ""))
        .await;
    refused
        .assert_unprocessable()
        .assert_see("name=\"_except\" value=\"closes\"");
    by_script(app.post("/admin/shifts").acting_as(&admin))
        .form(with(sent, "closes", "17:45"))
        .await
        .assert_ok();
    let copy = shift(&app, 5).await?;
    assert_eq!(copy.closes, Some("17:45:00".parse()?));
    assert_same_times(
        &Shift {
            closes: before.closes,
            ..copy
        },
        &before,
    );
    Ok(())
}

on_each_database! {
    an_unchanged_save_keeps_every_digit => "navis_exact_times_1",
    a_changed_time_is_saved_as_typed => "navis_exact_times_2",
    a_record_changed_meanwhile_takes_what_the_form_sent => "navis_exact_times_3",
    a_form_sent_back_shows_what_was_sent => "navis_exact_times_4",
    a_row_action_gets_the_records_times => "navis_exact_times_5",
    a_copy_keeps_every_digit => "navis_exact_times_6",
}
