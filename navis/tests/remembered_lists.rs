//! Lists that open as their user left them: what is kept and what isn't, that it is the user's
//! alone, and that nothing the table doesn't have for them any more comes back.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::config::session::Driver;
use laravel::db;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::block::{Live, RecordList, Stat};
use navis::{
    Action, Actions, Direction, Done, Page, PageContext, PageSize, Panel, RecordContext, Relations, Resource, Screens,
    Table,
};
use serde_json::{Value, json};
use support::{User, app_configured, app_with, on_each_database};

/// The session key the states are kept under.
const KEPT: &str = "navis.lists";

#[model]
pub struct Client {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tickets: HasMany<Ticket>,
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub code: String,
    pub is_open: bool,
    pub cost_cents: i64,
    pub client_id: i64,
    #[belongs_to]
    pub client: BelongsTo<Client>,
}

#[model(table = "tickets")]
pub struct Note {
    pub id: i64,
    pub code: String,
    pub is_open: bool,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct TicketInput {
    #[validate(required)]
    pub code: String,
    pub client_id: i64,
}

pub struct Tickets;

#[navis::resource(input = TicketInput, relations(client))]
impl Resource for Tickets {
    type Model = Ticket;

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table
            .column(Ticket::code)
            .searchable()
            .sortable()
            .column(Ticket::cost_cents)
            .sortable()
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .filter(Ticket::is_open)
            .default_value(true)
            .filter(Ticket::cost_cents)
            .filter(Ticket::client)
            .tab("Dear", Ticket::cost_cents.ge(300))
            .default_sort(Ticket::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(50)])
            .per_page(PageSize::Rows(50))
            .export_csv()
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions.row(Action::new("Close").run(async |cx: RecordContext<User, Ticket>| {
            let mut ticket = cx.into_record();
            ticket.update().is_open(false).await?;
            Ok(Done::notice("Closed for good"))
        }))
    }

    fn screens(screens: Screens<Ticket>) -> Screens<Ticket> {
        screens.list(|list| list.above(Live::new(open_tickets)))
    }
}

async fn open_tickets() -> navis::Result<Stat> {
    Ok(Stat::new("Open", Ticket::query().count().await?.to_string()))
}

/// The tickets again, which never remember.
pub struct Notes;

#[navis::resource]
impl Resource for Notes {
    type Model = Note;

    fn table(table: Table<Note>) -> Table<Note> {
        table
            .column(Note::code)
            .searchable()
            .filter(Note::is_open)
            .remember(false)
    }
}

pub struct Clients;

#[navis::resource(relations(tickets))]
impl Resource for Clients {
    type Model = Client;

    fn relations(relations: Relations<Client>) -> Relations<Client> {
        relations.list(Client::tickets)
    }
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Home").add(RecordList::<Tickets>::new()))
}

async fn desk(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app_with(connection, change).await?;
    seed(&app).await?;
    Ok((app, admin))
}

/// Tickets T-1 to T-4 of 100 to 400 cents, the last closed.
async fn seed(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        db::transaction(async |tx| {
            tx.schema()
                .create("clients", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("tickets", |table| {
                    table.id();
                    table.string("code");
                    table.boolean("is_open");
                    table.big_integer("cost_cents");
                    table.big_integer("client_id");
                })
                .await
        })
        .await?;
        let client = create!(Client { name: "Alder" }).await?;
        for number in 1..=4 {
            create!(Ticket {
                code: format!("T-{number}"),
                is_open: number < 4,
                cost_cents: number * 100,
                client_id: client.id,
            })
            .await?;
        }
        Ok(())
    })
    .await
}

/// `address` opened by `user` in the session `before` left.
async fn open(app: &Application, user: &User, before: &TestResponse, address: &str) -> TestResponse {
    app.get(address).acting_as(user).with_cookies_from(before).await
}

/// The codes `page` shows, each once, in its order.
fn codes(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("T-") {
        let code: String = text[at..].chars().take(3).collect();
        if code.ends_with(|ch: char| ch.is_ascii_digit()) && !found.contains(&code) {
            found.push(code);
        }
    }
    found
}

async fn a_list_opens_as_it_was_left(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let first = app.get("/admin/tickets").acting_as(&admin).await;
    first.assert_ok().assert_session_missing(KEPT);
    assert_eq!(codes(&first), ["T-1", "T-2", "T-3"], "what it opens with by itself");

    // Everything but the page; the plain address leads to it, and that shows it.
    let left = "/admin/tickets?tab=dear&search=T&is_open=no&cost_cents=1..500&client=1&sort=-code&per_page=2";
    let page = open(&app, &admin, &first, &format!("{left}&page=7")).await;
    page.assert_ok();
    let again = open(&app, &admin, &page, "/admin/tickets").await;
    again.assert_redirect_to(left);
    let shown = open(&app, &admin, &again, left).await;
    assert_eq!(codes(&shown), ["T-4"]);

    // With every filter taken off it opens so, not with the filter it starts with.
    let plain = open(&app, &admin, &shown, "/admin/tickets?page=1").await;
    assert_eq!(codes(&plain).len(), 4);
    let again = open(&app, &admin, &plain, "/admin/tickets").await;
    again.assert_redirect_to("/admin/tickets?page=1");
    // Left as it opens by itself, there is nothing to keep.
    let back = open(&app, &admin, &plain, "/admin/tickets?is_open=yes").await;
    back.assert_session_missing(KEPT);
    open(&app, &admin, &back, "/admin/tickets").await.assert_ok();

    let plain = open(&app, &admin, &back, "/admin/tickets?page=1").await;
    // The menu's link as the script follows it: the address of what it shows goes to the bar.
    let boosted = async |address: &str| {
        app.get(address)
            .acting_as(&admin)
            .with_cookies_from(&plain)
            .header("HX-Request", "true")
            .header("HX-Boosted", "true")
            .await
    };
    boosted("/admin/tickets")
        .await
        .assert_redirect_to("/admin/tickets?page=1");
    let landed = boosted("/admin/tickets?page=1").await;
    assert_eq!(landed.header("HX-Push-Url"), Some("/admin/tickets?page=1"));

    // What else the address says goes along.
    let own = open(&app, &admin, &plain, "/admin/tickets?period=30").await;
    own.assert_redirect_to("/admin/tickets?page=1&period=30");
    // A link to a search is the list's last state as any other.
    let found = open(&app, &admin, &plain, "/admin/tickets?search=T-4").await;
    assert_eq!(codes(&found), ["T-4"]);
    open(&app, &admin, &found, "/admin/tickets")
        .await
        .assert_redirect_to("/admin/tickets?search=T-4");
    Ok(())
}

/// What an action says is for the page after the redirect, which must not swallow it.
async fn a_notice_waits_for_the_list(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let plain = app.get("/admin/tickets?page=1").acting_as(&admin).await;
    let done = app
        .post("/admin/tickets/actions/close")
        .acting_as(&admin)
        .with_cookies_from(&plain)
        .form([("records[]", "1")])
        .await;
    done.assert_redirect_to("/admin/tickets");
    let on_the_way = open(&app, &admin, &done, "/admin/tickets").await;
    on_the_way.assert_redirect_to("/admin/tickets?page=1");
    let list = open(&app, &admin, &on_the_way, "/admin/tickets?page=1").await;
    list.assert_ok().assert_see("Closed for good");
    assert_eq!(codes(&list).len(), 4);
    Ok(())
}

async fn nothing_is_kept_where_it_is_off(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let notes = app.get("/admin/notes?search=T-2").acting_as(&admin).await;
    notes.assert_ok().assert_session_missing(KEPT);
    // Nor of a list under a record or on a page, which belong to those.
    for address in [
        "/admin/related/clients/1/tickets?search=T-2",
        "/admin/clients/1",
        "/admin",
    ] {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok().assert_session_missing(KEPT);
    }
    let kept = app.get("/admin/tickets?search=T-2").acting_as(&admin).await;
    let related = open(&app, &admin, &kept, "/admin/related/clients/1/tickets").await;
    related.assert_ok().assert_dont_see("value=\"T-2\"");
    Ok(())
}

async fn it_is_off_by_default(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel).await?;
    let page = app.get("/admin/tickets?search=T-2").acting_as(&admin).await;
    page.assert_ok().assert_session_missing(KEPT);
    // Switched off since: what the session still holds isn't used, and goes.
    let state = json!({ KEPT: { "/admin/tickets": [admin.id, "search=T-2"] } });
    let page = app.get("/admin/tickets").acting_as(&admin).with_session(state).await;
    page.assert_ok().assert_session_missing(KEPT);
    assert_eq!(codes(&page), ["T-1", "T-2", "T-3"]);
    Ok(())
}

/// The state may hold a customer's name, so it never goes to the browser.
async fn a_session_in_a_cookie_keeps_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_configured(
        connection,
        |panel| panel.remember_lists(true),
        |_| {},
        |config| config.session.driver = Driver::Cookie,
    )
    .await?;
    seed(&app).await?;
    let page = app.get("/admin/tickets?search=T-2").acting_as(&admin).await;
    page.assert_ok().assert_session_missing(KEPT);
    let again = open(&app, &admin, &page, "/admin/tickets").await;
    again.assert_ok();
    assert_eq!(codes(&again), ["T-1", "T-2", "T-3"]);
    Ok(())
}

async fn it_is_the_users_until_they_sign_out(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let other = app
        .scope(async || {
            create!(User {
                name: "Second Admin",
                email: "second@example.com",
                is_admin: true,
                password: "demo-password",
            })
            .await
        })
        .await?;
    let page = app.get("/admin/tickets?search=T-2").acting_as(&admin).await;
    page.assert_session_present(KEPT);
    for (name, value) in page.headers() {
        let value = value.to_str().unwrap_or_default();
        assert!(!value.contains("T-2"), "{name}: {value}");
    }
    open(&app, &other, &page, "/admin/tickets")
        .await
        .assert_ok()
        .assert_dont_see("value=\"T-2\"");
    let out = app
        .post("/admin/logout")
        .acting_as(&admin)
        .with_cookies_from(&page)
        .await;
    out.assert_redirect_to("/admin/login").assert_session_missing(KEPT);
    open(&app, &admin, &out, "/admin/tickets").await.assert_ok();
    Ok(())
}

/// The state kept while the user had every right, opened when they have fewer.
async fn what_the_user_no_longer_gets_stays_out(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, mut admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let address = "/admin/tickets?is_open=no&cost_cents=1..500&sort=-cost_cents";
    let page = app.get(address).acting_as(&admin).await;
    let only = app
        .get("/admin/tickets?cost_cents=1..500&sort=cost_cents")
        .acting_as(&admin)
        .await;
    app.scope(async || admin.update().is_admin(false).is_clerk(true).await)
        .await?;
    open(&app, &admin, &page, "/admin/tickets")
        .await
        .assert_redirect_to("/admin/tickets?is_open=no");
    // Nothing of it is left: the list opens as it does by itself, and forgets it.
    let list = open(&app, &admin, &only, "/admin/tickets").await;
    list.assert_ok()
        .assert_dont_see("cost_cents")
        .assert_session_missing(KEPT);
    assert_eq!(codes(&list), ["T-1", "T-2", "T-3"]);
    // Nor is it kept from an address the user wrote.
    let typed = app.get(address).acting_as(&admin).await;
    typed.assert_session_where(KEPT, |kept: Value| kept["/admin/tickets"][1] == "is_open=no");
    Ok(())
}

async fn what_the_table_no_longer_has_is_dropped(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    for (left, opens) in [
        ("tab=gone&weight=1..2&is_open=no", Some("is_open=no")),
        ("sort=weight&per_page=25&search=T", Some("search=T")),
        ("is_open=maybe&tab=dear", Some("tab=dear")),
        ("page=1", Some("page=1")),
        ("tab=gone", None),
        ("weight=1..2", None),
        ("is_open=maybe&sort=-weight", None),
    ] {
        let list = app
            .get("/admin/tickets")
            .acting_as(&admin)
            .with_session(json!({ KEPT: { "/admin/tickets": [admin.id, left] } }))
            .await;
        match opens {
            Some(query) => {
                list.assert_redirect_to(format!("/admin/tickets?{query}"));
            }
            None => {
                list.assert_ok().assert_session_missing(KEPT);
                assert_eq!(codes(&list), ["T-1", "T-2", "T-3"], "{left}");
            }
        }
    }
    // Nor is a value of another shape, as another version of the panel may have kept.
    let list = app
        .get("/admin/tickets")
        .acting_as(&admin)
        .with_session(json!({ KEPT: ["tickets"] }))
        .await;
    list.assert_ok();
    Ok(())
}

/// A part of the page it asks for itself says nothing of where the user is; the back button shows
/// the page it goes back to.
async fn only_what_the_user_opens_counts(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection, |panel| panel.remember_lists(true)).await?;
    let kept = app.get("/admin/tickets?search=T-2").acting_as(&admin).await;
    let is_kept = |page: &TestResponse| {
        page.assert_ok()
            .assert_session_where(KEPT, |kept: Value| kept["/admin/tickets"][1] == "search=T-2");
    };
    for address in [
        "/admin/tickets?search=T-3&_part=open_tickets",
        "/admin/tickets?_part=open_tickets",
    ] {
        is_kept(&open(&app, &admin, &kept, address).await);
    }
    let offered = app
        .get("/admin/tickets?search=T-3")
        .acting_as(&admin)
        .with_cookies_from(&kept)
        .header("HX-Request", "true")
        .header("Navis-Filter-Options", "client")
        .await;
    is_kept(&offered);

    let restored = app
        .get("/admin/tickets")
        .acting_as(&admin)
        .with_cookies_from(&kept)
        .header("HX-Request", "true")
        .header("HX-History-Restore-Request", "true")
        .await;
    restored.assert_ok();
    assert_eq!(codes(&restored), ["T-1", "T-2", "T-3"]);
    Ok(())
}

on_each_database! {
    a_list_opens_as_it_was_left => "navis_remember_left",
    a_notice_waits_for_the_list => "navis_remember_notice",
    nothing_is_kept_where_it_is_off => "navis_remember_off",
    it_is_off_by_default => "navis_remember_default",
    a_session_in_a_cookie_keeps_none => "navis_remember_cookie",
    it_is_the_users_until_they_sign_out => "navis_remember_user",
    what_the_user_no_longer_gets_stays_out => "navis_remember_rights",
    what_the_table_no_longer_has_is_dropped => "navis_remember_gone",
    only_what_the_user_opens_counts => "navis_remember_background",
}
