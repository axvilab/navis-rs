//! Filters that start set: what a list opens with when its address says nothing, that a filter
//! taken off stays off wherever the list's address goes, and what is left alone.

mod support;

use laravel::Enum;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::prelude::ToSpan;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use navis::block::RecordList;
use navis::{
    Action, Actions, Currency, Direction, Done, Page, PageContext, PageSize, RecordContext, Relations, Resource, Table,
};
use serde::{Deserialize, Serialize};
use support::{User, app_with, on_each_database};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Placed,
    Paid,
    Shipped,
}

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
    pub state: State,
    pub client_id: i64,
    #[belongs_to]
    pub client: BelongsTo<Client>,
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub code: String,
    pub is_open: bool,
    pub carrier: Option<String>,
    pub sent_on: Option<Date>,
    pub placed_at: Timestamp,
    pub cost_cents: i64,
    pub weight: f64,
}

/// The parcels again, each with other filters that start set.
#[model(table = "parcels")]
pub struct Costly {
    pub id: i64,
    pub code: String,
    pub cost_cents: i64,
    pub weight: f64,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct TicketInput {
    #[validate(required)]
    pub code: String,
    pub state: State,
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
            .column(Ticket::state)
            .filter(Ticket::state)
            .default_value(State::Placed)
            .default_value(State::Paid)
            .default_sort(Ticket::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(50)])
            .per_page(PageSize::Rows(50))
            .export_csv()
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions.row(Action::new("Ship").run(async |cx: RecordContext<User, Ticket>| {
            let mut ticket = cx.into_record();
            ticket.update().state(State::Shipped).await?;
            Ok(Done::notice("Shipped"))
        }))
    }
}

pub struct Parcels;

#[navis::resource]
impl Resource for Parcels {
    type Model = Parcel;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table
            .column(Parcel::code)
            .column(Parcel::is_open)
            .column(Parcel::carrier)
            .filter(Parcel::is_open)
            .default_value(true)
            .filter(Parcel::carrier)
            .default_value("sea & air")
            .filter(Parcel::placed_at)
            .default_range(|today| today.saturating_sub(2.days())..=today)
            .filter(Parcel::sent_on)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .default_range(|today| ..=today)
            .default_sort(Parcel::id, Direction::Ascending)
    }
}

pub struct Costlies;

#[navis::resource]
impl Resource for Costlies {
    type Model = Costly;
    const SLUG: Option<&'static str> = Some("costly");

    fn table(table: Table<Costly>) -> Table<Costly> {
        table
            .column(Costly::code)
            .column(Costly::cost_cents)
            .money_minor(Currency::USD)
            .filter(Costly::cost_cents)
            .default_range(|_| 1_999..)
            .filter(Costly::weight)
            .default_range(|_| 0.5..=2.5)
            .default_sort(Costly::id, Direction::Ascending)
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

/// Tickets T-1 placed, T-2 paid, T-3 and T-4 shipped, all of one client but T-4; and the parcels,
/// placed around noon of 2026-03-10, P-1 the day before.
async fn desk(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(connection, |panel| panel).await?;
    let clerk = app
        .scope(async || {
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
                        table.string("state");
                        table.big_integer("client_id");
                    })
                    .await?;
                tx.schema()
                    .create("parcels", |table| {
                        table.id();
                        table.string("code");
                        table.boolean("is_open");
                        table.string("carrier").nullable();
                        table.date("sent_on").nullable();
                        table.timestamp("placed_at");
                        table.big_integer("cost_cents");
                        table.double("weight");
                    })
                    .await
            })
            .await?;
            let one = create!(Client { name: "Alder" }).await?;
            let two = create!(Client { name: "Birch" }).await?;
            for (code, state, client_id) in [
                ("T-1", State::Placed, one.id),
                ("T-2", State::Paid, one.id),
                ("T-3", State::Shipped, one.id),
                ("T-4", State::Shipped, two.id),
            ] {
                create!(Ticket { code, state, client_id }).await?;
            }
            for (code, is_open, carrier, placed_at, cost_cents, weight) in [
                ("P-1", true, "By sea & air", "2026-03-09T12:00:00Z", 1_998, 1.0),
                ("P-2", true, "By sea & air", "2026-03-10T12:00:00Z", 1_999, 0.5),
                ("P-3", false, "By sea & air", "2026-03-10T12:00:00Z", 5_000, 2.6),
                ("P-4", true, "By road", "2026-03-10T12:00:00Z", 5_000, 2.5),
            ] {
                create!(Parcel {
                    code,
                    is_open,
                    carrier: carrier.to_owned(),
                    sent_on: Date::constant(2026, 3, 9),
                    placed_at: placed_at.parse::<Timestamp>().expect("a moment"),
                    cost_cents,
                    weight,
                })
                .await?;
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "clerk-password",
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

/// The codes `page` shows, such as `T-1`, each once, in its order.
fn codes(page: &TestResponse, letter: char) -> Vec<String> {
    let text = page.text();
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices(&format!("{letter}-")) {
        let code: String = text[at..].chars().take(3).collect();
        if code.ends_with(|ch: char| ch.is_ascii_digit()) && !found.contains(&code) {
            found.push(code);
        }
    }
    found
}

/// The names of the filters set on `page`, as its chips say.
fn chips(page: &TestResponse) -> Vec<String> {
    page.text()
        .split("data-filter-chip=\"")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once('"')?.0.to_owned()))
        .collect()
}

async fn a_filter_starts_set_and_is_taken_off(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let page = app.get("/admin/tickets").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(codes(&page, 'T'), ["T-1", "T-2"]);
    // A chip like any other: it says the values, and its cross leads to the plain table, which is
    // written out.
    assert_eq!(chips(&page), ["state"]);
    page.assert_see("<a class=\"nv-filter-clear\" href=\"/admin/tickets?page=1\"")
        .assert_see("href=\"/admin/tickets/export?state=placed,paid\"")
        .assert_see("name=\"back\" value=\"/admin/tickets?state=placed,paid\"");

    let all = app.get("/admin/tickets?page=1").acting_as(&admin).await;
    assert_eq!(codes(&all, 'T').len(), 4);
    assert!(chips(&all).is_empty());
    // What leads on from it doesn't bring the filter back.
    all.assert_see("href=\"/admin/tickets/export?page=1\"")
        .assert_see("name=\"back\" value=\"/admin/tickets?page=1\"")
        .assert_see("<input type=\"hidden\" name=\"page\" value=\"1\">");
    let swapped = app
        .get("/admin/tickets?page=1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    assert_eq!(swapped.header("HX-Push-Url"), Some("/admin/tickets?page=1"));
    let unsorted = app.get("/admin/tickets?sort=-code").acting_as(&admin).await;
    assert_eq!(codes(&unsorted, 'T'), ["T-4", "T-3", "T-2", "T-1"]);
    unsorted.assert_see("href=\"/admin/tickets?page=1\"");
    Ok(())
}

/// Any parameter of the table says all of it, also one with nothing in it, as a form with
/// nothing ticked or typed sends; one that isn't the table's says nothing of it.
async fn an_address_that_says_anything_wins(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    for query in [
        "search=",
        "per_page=50",
        "state=",
        "state=nope",
        "sort=code",
        "page=2",
        "tab=x",
    ] {
        let page = app.get(format!("/admin/tickets?{query}")).acting_as(&admin).await;
        assert_eq!(codes(&page, 'T').len(), 4, "{query}");
        assert!(chips(&page).is_empty(), "{query}");
    }
    for query in ["from=news", "colour=red", "client=1"] {
        let page = app.get(format!("/admin/tickets?{query}")).acting_as(&admin).await;
        assert_eq!(chips(&page), ["state"], "{query}");
    }
    let csv = async |address: &str| codes(&app.get(address).acting_as(&admin).await, 'T');
    assert_eq!(csv("/admin/tickets/export").await, ["T-1", "T-2"]);
    assert_eq!(csv("/admin/tickets/export?page=1").await.len(), 4);
    Ok(())
}

async fn a_record_and_an_action_come_back_to_the_plain_table(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let plain = "/admin/tickets?page=1";
    // The record's neighbours are those of the list it was opened from, and lead back to it.
    let record = app.get("/admin/tickets/2").acting_as(&admin).from(plain).await;
    record
        .assert_ok()
        .assert_see("href=\"/admin/tickets?page=1\"")
        .assert_see("/admin/tickets/3?back=%2Fadmin%2Ftickets%3Fpage%3D1\"");
    let record = app
        .get("/admin/tickets/2")
        .acting_as(&admin)
        .from("/admin/tickets")
        .await;
    record
        .assert_dont_see("/admin/tickets/3?back=")
        .assert_see("/admin/tickets/1?back=%2Fadmin%2Ftickets%3Fstate%3Dplaced,paid\"");
    let done = app
        .post("/admin/tickets/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", plain)])
        .await;
    done.assert_redirect_to(plain);
    let saved = app
        .post("/admin/tickets/2")
        .acting_as(&admin)
        .form([("code", "T-2"), ("state", "paid"), ("client_id", "1"), ("back", plain)])
        .await;
    saved.assert_redirect_to(plain);
    Ok(())
}

async fn a_range_is_worked_out_from_the_panels_day(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection).await?;
    // Still the 10th in UTC, the 11th on the panel's clock in Kyiv.
    app.travel_to("2026-03-10T23:30:00Z".parse::<Timestamp>().expect("a moment"));
    let page = app.get("/admin/parcels").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(codes(&page, 'P'), ["P-1", "P-2"]);
    assert_eq!(chips(&page), ["is_open", "carrier", "placed_at", "sent_on"]);
    page.assert_see(
        "/admin/parcels?is_open=yes&amp;carrier=sea+%26+air&amp;placed_at=2026-03-09..2026-03-11&amp;sent_on=..2026-03-11\"",
    );
    app.travel(1.days());
    let page = app.get("/admin/parcels").acting_as(&admin).await;
    assert_eq!(codes(&page, 'P'), ["P-2"]);

    // A filter the user doesn't get doesn't start either, and nothing names it; its name in the
    // address says nothing.
    for address in ["/admin/parcels", "/admin/parcels?sent_on=..2026-01-01"] {
        let page = app.get(address).acting_as(&clerk).await;
        assert_eq!(chips(&page), ["is_open", "carrier", "placed_at"], "{address}");
        assert_eq!(codes(&page, 'P'), ["P-2"], "{address}");
        page.assert_dont_see("sent_on");
    }
    Ok(())
}

async fn money_in_cents_starts_in_whole_units(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let page = app.get("/admin/costly").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("/admin/costly?cost_cents=19.99..&amp;weight=0.5..2.5\"")
        .assert_see("From $19.99");
    assert_eq!(codes(&page, 'P'), ["P-2", "P-4"]);
    Ok(())
}

/// A related list opens with its resource's filters set; a list on a page and the panel's search
/// don't, as nothing there would say so.
async fn a_related_list_starts_with_them_and_others_do_not(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let list = "/admin/related/clients/1/tickets";
    for address in ["/admin/clients/1", list] {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok()
            .assert_see(&format!("<a class=\"nv-filter-clear\" href=\"{list}?page=1\""));
        assert_eq!(codes(&page, 'T'), ["T-1", "T-2"], "{address}");
    }
    let page = app.get(format!("{list}?page=1")).acting_as(&admin).await;
    assert_eq!(codes(&page, 'T'), ["T-1", "T-2", "T-3"]);
    page.assert_see(&format!("name=\"back\" value=\"{list}?page=1\""));

    let page = app.get("/admin").acting_as(&admin).await;
    assert_eq!(codes(&page, 'T').len(), 4);
    let found = app.get("/admin/_search?q=T-3").acting_as(&admin).await;
    found
        .assert_see("href=\"/admin/tickets/3\"")
        .assert_see("href=\"/admin/tickets?search=T-3\"");
    let all = app.get("/admin/tickets?search=T-3").acting_as(&admin).await;
    all.assert_see("href=\"/admin/tickets/3\"");
    Ok(())
}

on_each_database! {
    a_filter_starts_set_and_is_taken_off => "navis_starts_set",
    an_address_that_says_anything_wins => "navis_starts_said",
    a_record_and_an_action_come_back_to_the_plain_table => "navis_starts_back",
    a_range_is_worked_out_from_the_panels_day => "navis_starts_range",
    money_in_cents_starts_in_whole_units => "navis_starts_money",
    a_related_list_starts_with_them_and_others_do_not => "navis_starts_related",
}
