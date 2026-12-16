//! "All 12 matching" in the bar of the selected rows: the records are read on the server from the
//! list's own address, for each thing that narrows a list; whatever is wrong with that address
//! runs nothing; what is left out is said in one notice; and the selected rows as CSV.

mod support;

use laravel::auth::Access;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder};
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Action, Actions, Direction, Done, Notice, PageContext, PageSize, Parent, Relations, Resource, Table};
use support::{User, app_with, on_each_database};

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
    pub state: String,
    pub region: String,
    pub note: String,
    #[default]
    pub hidden: bool,
    pub client_id: i64,
    #[belongs_to]
    pub client: BelongsTo<Client>,
}

/// The tickets again, not counted.
#[model(table = "tickets")]
pub struct Loose {
    pub id: i64,
    pub code: String,
}

/// The tickets again, whose list starts narrowed.
#[model(table = "tickets")]
pub struct Urgent {
    pub id: i64,
    pub code: String,
    pub state: String,
    pub note: String,
}

pub struct TicketPolicy;

#[laravel::auth::policy]
impl TicketPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _ticket: &Ticket) -> bool {
        true
    }
    pub fn update(_user: &User, ticket: &Ticket) -> Access {
        match ticket.state.as_str() {
            "locked" => Access::deny("It is locked"),
            "secret" => false.into(),
            _ => Access::allow(),
        }
    }
    pub fn delete(_user: &User, _ticket: &Ticket) -> bool {
        true
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct Remark {
    #[validate(required)]
    pub remark: String,
}

pub struct Tickets;

#[navis::resource(policy = TicketPolicy, relations(client))]
impl Resource for Tickets {
    type Model = Ticket;

    fn query(query: Builder<Ticket>, _user: &User) -> Builder<Ticket> {
        query.filter(Ticket::hidden.eq(false))
    }

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table
            .column(Ticket::code)
            .searchable()
            .sortable()
            .column(Ticket::state)
            .filter(Ticket::state)
            .filter(Ticket::client)
            .filter(Ticket::region)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .tab("Open", Ticket::state.eq("open"))
            .default_sort(Ticket::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2)])
            .per_page(PageSize::Rows(2))
            .export_csv()
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions
            .bulk_limit(8)
            .bulk(Action::new("Touch").run_many(async |tickets: Vec<Ticket>| {
                let count = tickets.len();
                for mut ticket in tickets {
                    ticket.update().note("touched").await?;
                }
                Ok(Done::notice(format!("Touched {count}")))
            }))
            .bulk(
                Action::new("Close")
                    .confirm("Close the ticket?|Close :count tickets?")
                    .run_many(async |tickets: Vec<Ticket>| {
                        for mut ticket in tickets {
                            ticket.update().note("closed").await?;
                        }
                        Ok(Done::default())
                    }),
            )
            .bulk(
                Action::new("Remark").run_many(async |tickets: Vec<Ticket>, input: Remark| {
                    for mut ticket in tickets {
                        ticket.update().note(input.remark.clone()).await?;
                    }
                    Ok(Done::notice(Notice::new("Remarked").body("Everyone sees it.")))
                }),
            )
            .bulk(
                Action::new("Bill").run_many(async |client: Parent<Client>, tickets: Vec<Ticket>| {
                    Ok(Done::notice(format!("{} billed to {}", tickets.len(), client.name)))
                }),
            )
    }
}

pub struct Looses;

#[navis::resource]
impl Resource for Looses {
    type Model = Loose;

    fn table(table: Table<Loose>) -> Table<Loose> {
        table
            .column(Loose::code)
            .page_sizes([PageSize::Rows(2)])
            .per_page(PageSize::Rows(2))
            .without_count()
    }
}

pub struct Urgents;

#[navis::resource]
impl Resource for Urgents {
    type Model = Urgent;

    fn table(table: Table<Urgent>) -> Table<Urgent> {
        table
            .column(Urgent::code)
            .filter(Urgent::state)
            .default_value("open")
            .page_sizes([PageSize::Rows(2)])
            .per_page(PageSize::Rows(2))
    }

    fn actions(actions: Actions<Urgent>) -> Actions<Urgent> {
        actions
            .without_delete()
            .bulk(Action::new("Touch").run_many(async |tickets: Vec<Urgent>| {
                for mut ticket in tickets {
                    ticket.update().note("touched").await?;
                }
                Ok(Done::default())
            }))
    }
}

pub struct Clients;

#[navis::resource(relations(tickets))]
impl Resource for Clients {
    type Model = Client;

    fn relations(relations: Relations<Client>) -> Relations<Client> {
        relations.list(Client::tickets).without_delete()
    }
}

/// Tickets 1 to 6: open, of the north, of client 1 but for the last two; 7 locked and 8 secret, of
/// the south and of client 2; 9, open and hidden from everyone.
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
                        table.string("region");
                        table.string("note");
                        table.boolean("hidden").default(false);
                        table.big_integer("client_id");
                    })
                    .await
            })
            .await?;
            for name in ["Alder", "Birch"] {
                create!(Client { name }).await?;
            }
            for id in 1..=6 {
                ticket(id, "open", "north", if id < 5 { 1 } else { 2 }).await?;
            }
            ticket(7, "locked", "south", 2).await?;
            ticket(8, "secret", "south", 2).await?;
            let mut hidden = ticket(9, "open", "north", 1).await?;
            hidden.update().hidden(true).await?;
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

async fn ticket(id: i64, state: &str, region: &str, client_id: i64) -> laravel::Result<Ticket> {
    create!(Ticket {
        code: format!("T-{id}"),
        state: state.to_owned(),
        region: region.to_owned(),
        note: "",
        client_id,
    })
    .await
}

/// The tickets whose note is `note`.
async fn noted(app: &Application, note: &str) -> laravel::Result<Vec<i64>> {
    let note = note.to_owned();
    app.scope(async || {
        let found = Ticket::query()
            .filter(Ticket::note.eq(note))
            .order_by(Ticket::id)
            .get()
            .await?;
        Ok(found.into_iter().map(|ticket| ticket.id).collect())
    })
    .await
}

async fn forget(app: &Application) -> laravel::Result<()> {
    app.scope(async || Ticket::query().update().note("").await.map(|_| ()))
        .await
}

/// `action` of the tickets sent for all that `list` matches, `shown` of them.
async fn run(app: &Application, user: &User, action: &str, shown: &str, list: &str) -> TestResponse {
    app.post(format!("/admin/tickets/bulk/{action}"))
        .acting_as(user)
        .form([
            ("records[]", "1"),
            ("_all", shown),
            ("_list", list),
            ("back", "/admin/tickets"),
        ])
        .await
}

/// The page the answer leads to, with its notice.
async fn after(app: &Application, user: &User, answer: &TestResponse) -> TestResponse {
    app.get("/admin/tickets")
        .acting_as(user)
        .with_cookies_from(answer)
        .await
}

/// The bar of the selected rows on `page`.
fn bar(page: &TestResponse) -> String {
    let text = page.text();
    let bar = text.split("data-bulk>").nth(1).unwrap_or_default();
    bar.split("</form>").next().unwrap_or_default().to_owned()
}

async fn the_bar_offers_all_that_match(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let page = app.get("/admin/tickets?tab=open&search=T").acting_as(&admin).await;
    page.assert_ok();
    let found = bar(&page);
    assert!(
        found.contains("name=\"_all\" id=\"nv-all-matching\" value=\"6\""),
        "{found}"
    );
    assert!(found.contains("All 6 matching"), "{found}");
    assert!(
        found.contains("name=\"_list\" value=\"/admin/tickets?tab=open&amp;search=T\""),
        "{found}"
    );
    // All of them are on the page: nothing more to offer.
    let one = app.get("/admin/tickets?search=T-3").acting_as(&admin).await;
    assert!(!bar(&one).contains("_all"), "{}", bar(&one));

    // More than an action takes.
    app.scope(async || ticket(10, "open", "north", 1).await).await?;
    let found = bar(&app.get("/admin/tickets").acting_as(&admin).await);
    assert!(
        found.contains("At most 8 at a time") && !found.contains("_all"),
        "{found}"
    );
    // A table that doesn't count has no number to show.
    let found = bar(&app.get("/admin/looses").acting_as(&admin).await);
    assert!(found.contains("Delete") && !found.contains("_all"), "{found}");
    app.post("/admin/looses/bulk/delete")
        .acting_as(&admin)
        .form([("_all", "10"), ("_list", "/admin/looses"), ("_confirmed", "1")])
        .await
        .assert_status(422);
    Ok(())
}

async fn each_thing_that_narrows_the_list_holds(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let related = "/admin/related/clients/2/tickets";
    for (list, shown, ran) in [
        // The scope: never the hidden one.
        ("/admin/tickets", "8", vec![1, 2, 3, 4, 5, 6]),
        ("/admin/tickets?tab=open", "6", vec![1, 2, 3, 4, 5, 6]),
        ("/admin/tickets?search=T-3", "1", vec![3]),
        ("/admin/tickets?client=2", "4", vec![5, 6]),
        (
            "/admin/tickets?tab=open&client=1&sort=-code&page=2",
            "4",
            vec![1, 2, 3, 4],
        ),
        ("/admin/tickets?region=north", "6", vec![1, 2, 3, 4, 5, 6]),
        (related, "4", vec![5, 6]),
        (&format!("{related}?search=T-6"), "1", vec![6]),
    ] {
        let answer = run(&app, &admin, "touch", shown, list).await;
        answer.assert_redirect_to("/admin/tickets");
        assert_eq!(noted(&app, "touched").await?, ran, "{list}");
        // Once, with all of them.
        after(&app, &admin, &answer)
            .await
            .assert_see(&format!("Touched {}", ran.len()));
        forget(&app).await?;
    }
    // A record that left the filter since the page was drawn isn't touched, and nothing is asked.
    app.scope(async || {
        let mut ticket = Ticket::query().find_or_fail(3).await?;
        ticket.update().state("done").await
    })
    .await?;
    run(&app, &admin, "touch", "6", "/admin/tickets?tab=open")
        .await
        .assert_redirect_to("/admin/tickets");
    assert_eq!(noted(&app, "touched").await?, [1, 2, 4, 5, 6]);
    Ok(())
}

async fn a_wrong_list_runs_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection).await?;
    let long = format!("/admin/tickets?state={}", "x".repeat(5000));
    for list in [
        "",
        "/admin",
        "/admin/clients",
        "/admin/tickets/1",
        "/admin/tickets/export",
        "//evil.example/admin/tickets",
        "http://localhost/admin/tickets",
        "/other/tickets",
        // Not as the panel writes it: a filter or a tab the table doesn't have, or can't read.
        "/admin/tickets?colour=red",
        "/admin/tickets?tab=lost",
        "/admin/tickets?tab=",
        "/admin/tickets?state=",
        "/admin/tickets?client=,",
        "/admin/tickets?page=0",
        &long,
        "/admin/tickets#state=open",
        // Related lists: no such record, list, or parent, or one of other records.
        "/admin/related/clients/99/tickets",
        "/admin/related/clients/1/orders",
        "/admin/related/nothing/1/tickets",
        "/admin/related/clients/1",
        "/admin/related/clients/1/tickets/2",
        "/admin/related/clients/1/tickets?client=2",
        "/admin/related/tickets/1/client",
    ] {
        run(&app, &admin, "touch", "9000", list).await.assert_status(422);
        assert!(noted(&app, "touched").await?.is_empty(), "{list}");
    }
    // The page says why, with the script in a notice.
    let wrong = || {
        app.post("/admin/tickets/bulk/touch")
            .acting_as(&admin)
            .form([("_all", "8"), ("_list", "/admin/tickets?tab=lost")])
    };
    wrong()
        .await
        .assert_see("Nothing was done")
        .assert_see("The list has changed.");
    let answer = wrong().header("HX-Request", "true").await;
    answer.assert_status(422);
    assert_eq!(answer.header("HX-Reswap"), Some("none"));
    assert!(
        answer
            .header("HX-Trigger")
            .is_some_and(|shown| shown.contains("The list has changed.")),
        "{:?}",
        answer.header("HX-Trigger")
    );
    // Without one, and with something else than a number.
    app.post("/admin/tickets/bulk/touch")
        .acting_as(&admin)
        .form([("_all", "8"), ("back", "/admin/tickets")])
        .await
        .assert_status(422);
    for all in ["-1", "all", "8.0", "99999999999999999999999"] {
        run(&app, &admin, "touch", all, "/admin/tickets")
            .await
            .assert_status(422);
    }
    // A filter this user doesn't get is none of theirs, not every record.
    run(&app, &clerk, "touch", "8", "/admin/tickets?region=south")
        .await
        .assert_status(422);
    assert!(noted(&app, "touched").await?.is_empty());

    // Where the plain address opens narrowed, the panel never writes it for a list.
    let urgent = async |list: &'static str, shown: &'static str| {
        app.post("/admin/urgents/bulk/touch")
            .acting_as(&admin)
            .form([("_all", shown), ("_list", list)])
            .await
    };
    urgent("/admin/urgents", "9").await.assert_status(422);
    assert!(noted(&app, "touched").await?.is_empty());
    let page = app.get("/admin/urgents").acting_as(&admin).await;
    page.assert_see("name=\"_list\" value=\"/admin/urgents?state=open\"");
    urgent("/admin/urgents?state=open", "7").await;
    assert_eq!(noted(&app, "touched").await?, [1, 2, 3, 4, 5, 6, 9]);
    Ok(())
}

async fn more_than_was_shown_asks_again(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let list = "/admin/tickets?tab=open";
    // An action without a question, and one whose question was answered.
    for (action, confirmed) in [("touch", false), ("close", true)] {
        let mut form = vec![("_all", "5"), ("_list", list), ("back", "/admin/tickets")];
        if confirmed {
            form.push(("_confirmed", "1"));
        }
        let asked = app
            .post(format!("/admin/tickets/bulk/{action}"))
            .acting_as(&admin)
            .form(form)
            .await;
        asked
            .assert_ok()
            .assert_see("The list has grown: 6 records match now.")
            .assert_see("name=\"_all\" value=\"6\"")
            .assert_see("name=\"_list\" value=\"/admin/tickets?tab=open\"")
            .assert_dont_see("name=\"records[]\"");
    }
    // A form comes back as it was filled in.
    let form = |shown: &'static str| {
        [
            ("_all", shown),
            ("_list", list),
            ("_run", "1"),
            ("_confirmed", "1"),
            ("remark", "Call them"),
        ]
    };
    let post = || app.post("/admin/tickets/bulk/remark").acting_as(&admin);
    post()
        .form(form("5"))
        .await
        .assert_status(422)
        .assert_see("The list has grown: 6 records match now.")
        .assert_see("Call them")
        .assert_see("name=\"_all\" value=\"6\"");
    for note in ["touched", "closed", "Call them"] {
        assert!(noted(&app, note).await?.is_empty(), "{note}");
    }
    post().form(form("6")).await.assert_redirect_to("/admin/tickets");
    assert_eq!(noted(&app, "Call them").await?, [1, 2, 3, 4, 5, 6]);

    // Over the limit nothing is asked: the notice says how many it takes.
    for id in 10..=12 {
        app.scope(async || ticket(id, "open", "north", 1).await).await?;
    }
    for shown in ["6", "9000"] {
        let answer = run(&app, &admin, "touch", shown, list).await;
        after(&app, &admin, &answer)
            .await
            .assert_see("Nothing was done: select at most 8 records at a time.");
    }
    assert!(noted(&app, "touched").await?.is_empty());
    Ok(())
}

/// The question and the form name the list, not the records, on their way.
async fn a_question_and_a_form_keep_the_list(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let list = "/admin/tickets?tab=open";
    let asked = run(&app, &admin, "close", "6", list).await;
    asked
        .assert_ok()
        .assert_see("Close 6 tickets?")
        .assert_see("name=\"_all\" value=\"6\"")
        .assert_dont_see("has grown")
        .assert_dont_see("name=\"records[]\"");
    let asked = run(&app, &admin, "remark", "6", list).await;
    asked
        .assert_ok()
        .assert_see("6 records selected")
        .assert_dont_see("name=\"records[]\"");
    let wrong = app
        .post("/admin/tickets/bulk/remark")
        .acting_as(&admin)
        .form([("_all", "6"), ("_list", list), ("_run", "1"), ("remark", "")])
        .await;
    wrong
        .assert_status(422)
        .assert_see("name=\"_all\" value=\"6\"")
        .assert_dont_see("has grown");
    assert!(noted(&app, "").await?.len() == 9);
    Ok(())
}

async fn one_notice_says_what_was_left_out(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let answer = run(&app, &admin, "touch", "8", "/admin/tickets").await;
    let page = after(&app, &admin, &answer).await;
    page.assert_see("Touched 6")
        .assert_see("6 done. 2 left out: It is locked");
    // Drawn twice, for the script and without it, and nowhere apart from each other.
    let (text, count) = (page.text(), |of: &str| page.text().matches(of).count());
    assert_eq!(count("left out"), count("Touched 6"), "{text}");

    // Its own words stay first; without any, the count is the notice.
    let answer = app
        .post("/admin/tickets/bulk/remark")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("records[]", "8"),
            ("records[]", "99"),
            ("_run", "1"),
            ("remark", "Seen"),
        ])
        .await;
    after(&app, &admin, &answer).await.assert_see("Remarked").assert_see(
        "Everyone sees it. 1 done. 1 gone: someone may have deleted it. 1 left out: you may not do this with it.",
    );
    let close = async |records: &[&'static str]| {
        let mut form = vec![("_confirmed", "1")];
        form.extend(records.iter().map(|key| ("records[]", *key)));
        let answer = app.post("/admin/tickets/bulk/close").acting_as(&admin).form(form).await;
        after(&app, &admin, &answer).await
    };
    close(&["1", "2", "8"])
        .await
        .assert_see("2 done.")
        .assert_see("1 left out: you may not do this with it.");
    close(&["7"])
        .await
        .assert_see("Nothing was done")
        .assert_see("1 left out: It is locked");
    // Nothing left out, nothing to count.
    let answer = run(&app, &admin, "touch", "6", "/admin/tickets?tab=open").await;
    after(&app, &admin, &answer)
        .await
        .assert_see("Touched 6")
        .assert_dont_see("6 done");
    Ok(())
}

/// A related list's records know their parent, whichever page the list stood on.
async fn a_related_list_offers_its_own(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let list = "/admin/related/clients/1/tickets";
    for address in [list, "/admin/clients/1"] {
        let found = bar(&app.get(address).acting_as(&admin).await);
        assert!(found.contains("All 4 matching"), "{address}: {found}");
        assert!(found.contains(&format!("name=\"_list\" value=\"{list}\"")), "{address}");
        assert!(found.contains("formaction=\"/admin/tickets/export\""), "{address}");
    }
    let billed = app
        .post("/admin/tickets/bulk/bill")
        .acting_as(&admin)
        .form([("_all", "4"), ("_list", list), ("back", "/admin/clients/1")])
        .await;
    billed.assert_redirect_to("/admin/clients/1");
    after(&app, &admin, &billed).await.assert_see("4 billed to Alder");
    // What the list takes away stays away, whether the request says where it is from or not.
    app.post("/admin/tickets/bulk/delete")
        .acting_as(&admin)
        .form([("_all", "4"), ("_list", list), ("_confirmed", "1")])
        .await
        .assert_status(403);
    Ok(())
}

async fn the_selected_rows_download(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let page = app.get("/admin/tickets").acting_as(&admin).await;
    assert!(bar(&page).contains("formaction=\"/admin/tickets/export\""));
    // A row no action may run on has its box all the same: whoever sees it may download it.
    app.get("/admin/tickets?state=secret")
        .acting_as(&admin)
        .await
        .assert_see("data-select-row");

    let export = async |form: &[(&'static str, &'static str)]| {
        let form = form.to_vec();
        let answer = app.post("/admin/tickets/export").acting_as(&admin).form(form).await;
        answer.assert_ok();
        let text = answer.text();
        let rows = text.lines().skip(1).filter_map(|line| line.split(',').next());
        rows.map(str::to_owned).collect::<Vec<_>>()
    };
    let rows = export(&[("records[]", "2"), ("records[]", "8"), ("records[]", "5")]).await;
    assert_eq!(rows, ["T-2", "T-5", "T-8"], "in the list's order");
    let rows = export(&[
        ("records[]", "2"),
        ("records[]", "5"),
        ("records[]", "9"),
        ("records[]", "no"),
        ("_list", "/admin/tickets?state=locked&sort=-code"),
    ])
    .await;
    assert_eq!(rows, ["T-5", "T-2"], "not the hidden one; of the list only the order");
    let rows = export(&[("_all", "4"), ("_list", "/admin/tickets?client=2&sort=-code")]).await;
    assert_eq!(rows, ["T-8", "T-7", "T-6", "T-5"]);

    let post = |form: Vec<(&'static str, &'static str)>| app.post("/admin/tickets/export").acting_as(&admin).form(form);
    post(vec![("_all", "8"), ("_list", "/admin/tickets?colour=red")])
        .await
        .assert_status(422);
    post(vec![("back", "/admin/tickets?page=2")])
        .await
        .assert_redirect_to("/admin/tickets?page=2");
    // A table that isn't downloaded whole isn't in parts either.
    app.post("/admin/urgents/export")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_not_found();
    app.get("/admin/urgents")
        .acting_as(&admin)
        .await
        .assert_dont_see("urgents/export");
    Ok(())
}

on_each_database! {
    the_bar_offers_all_that_match => "navis_matching_bar",
    each_thing_that_narrows_the_list_holds => "navis_matching_narrowed",
    a_wrong_list_runs_nothing => "navis_matching_wrong",
    more_than_was_shown_asks_again => "navis_matching_grown",
    a_question_and_a_form_keep_the_list => "navis_matching_asks",
    one_notice_says_what_was_left_out => "navis_matching_notice",
    a_related_list_offers_its_own => "navis_matching_related",
    the_selected_rows_download => "navis_matching_export",
}
