//! Tabs over a list: what each shows and counts, that none shows a record its user wouldn't see
//! without it, and that a tab, the search, the filters, the sort and the page keep to each other
//! wherever the list's address goes.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder};
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::block::RecordList;
use navis::{
    Action, Actions, Direction, Done, Language, Page, PageContext, PageSize, RecordContext, RelatedLayout, Relations,
    Resource, Table,
};
use support::{QueryLog, User, app_with, on_each_database};

#[model]
pub struct Client {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tickets: HasMany<Ticket>,
    #[has_many]
    pub parcels: HasMany<Parcel>,
    #[has_many]
    pub crated: HasMany<Crated>,
}

/// Its tickets come joined with its own table, which has an `id` and a `state` too.
#[model]
pub struct Topic {
    pub id: i64,
    pub name: String,
    pub state: String,
    #[belongs_to_many(table = "ticket_topic")]
    pub tickets: BelongsToMany<Ticket>,
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub code: String,
    pub state: String,
    pub owner_id: i64,
    pub client_id: i64,
    pub cost_cents: i64,
    /// Seen only by admins.
    #[default]
    pub is_secret: bool,
    #[belongs_to]
    pub client: BelongsTo<Client>,
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub code: String,
    pub state: String,
    pub client_id: i64,
    #[belongs_to]
    pub client: BelongsTo<Client>,
}

#[model(table = "parcels")]
pub struct Crated {
    pub id: i64,
    pub code: String,
    pub state: String,
    pub client_id: i64,
}

#[model(table = "topics")]
pub struct Subject {
    pub id: i64,
    pub name: String,
    pub state: Option<String>,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct TicketInput {
    #[validate(required)]
    pub code: String,
    pub state: String,
    pub client_id: i64,
}

pub struct Tickets;

#[navis::resource(input = TicketInput, relations(client))]
impl Resource for Tickets {
    type Model = Ticket;

    fn query(query: Builder<Ticket>, user: &User) -> Builder<Ticket> {
        if user.is_admin {
            query
        } else {
            query.filter(Ticket::is_secret.eq(false))
        }
    }

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table
            .column(Ticket::code)
            .searchable()
            .sortable()
            .column(Ticket::state)
            .column(Ticket::client)
            .column(Ticket::cost_cents)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .filter(Ticket::state)
            .filter(Ticket::client)
            .tab("Open", Ticket::state.eq("open"))
            // An `or`, as the builder writes it and as the application does.
            .tab("Open or lost", Ticket::state.eq("open") | Ticket::state.eq("lost"))
            .tab("By hand", db::raw!("tickets.state = 'open' or tickets.state = 'lost'"))
            .tab("Dear", Ticket::cost_cents.ge(500))
            .tab_using("Mine", async |cx: PageContext<User>| {
                Ok(Ticket::owner_id.eq(cx.user().id))
            })
            .default_sort(Ticket::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(50)])
            .per_page(PageSize::Rows(50))
            .export_csv()
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions
            .row(Action::new("Close").run(async |cx: RecordContext<User, Ticket>| {
                let mut ticket = cx.into_record();
                ticket.update().state("done").await?;
                Ok(Done::notice("Closed"))
            }))
            .bulk(
                Action::new("Touch")
                    .run_many(async |tickets: Vec<Ticket>| Ok(Done::notice(format!("Touched {}", tickets.len())))),
            )
    }
}

pub struct Parcels;

#[navis::resource(relations(client))]
impl Resource for Parcels {
    type Model = Parcel;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table
            .column(Parcel::code)
            .searchable()
            .tab("On its way", Parcel::state.eq("sent"))
            .tab("Delivered", Parcel::state.eq("delivered"))
            .tab("Returned", Parcel::state.eq("returned"))
            .without_all_tab()
    }
}

/// The parcels again, not counted.
pub struct Uncounted;

#[navis::resource]
impl Resource for Uncounted {
    type Model = Crated;
    const SLUG: Option<&'static str> = Some("uncounted");

    fn table(table: Table<Crated>) -> Table<Crated> {
        table
            .column(Crated::code)
            .tab("On its way", Crated::state.eq("sent"))
            .tab("Delivered", Crated::state.eq("delivered"))
            .without_count()
    }
}

/// The topics again, with a tab about another model's column.
pub struct Mistaken;

#[navis::resource]
impl Resource for Mistaken {
    type Model = Subject;
    const SLUG: Option<&'static str> = Some("mistaken");

    fn table(table: Table<Subject>) -> Table<Subject> {
        table
            .column(Subject::name)
            .tab("Fine", Subject::state.eq("open"))
            .tab("Wrong", Ticket::state.eq("open"))
    }
}

pub struct Clients;

#[navis::resource(relations(tickets, parcels, crated))]
impl Resource for Clients {
    type Model = Client;

    fn relations(relations: Relations<Client>) -> Relations<Client> {
        relations
            .list(Client::tickets)
            .list(Client::parcels)
            .list(Client::crated)
            .layout(RelatedLayout::Tabs)
    }
}

pub struct Topics;

#[navis::resource(relations(tickets))]
impl Resource for Topics {
    type Model = Topic;
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Home")
        .add(RecordList::<Tickets>::new())
        .add(RecordList::<Parcels>::new()))
}

/// The tickets: T-1 to T-6. The clerk doesn't see T-5, and the admin owns T-1 and T-2.
async fn desk(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(connection, |panel| {
        panel.translations(Language::Uk, r#"{ "Open": "Відкриті", "All": "Геть усі" }"#)
    })
    .await?;
    let (admin_id, clerk) = (admin.id, async || {
        create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "clerk-password",
        })
        .await
    });
    let clerk = app
        .scope(async || {
            db::transaction(async |tx| {
                for name in ["clients", "topics"] {
                    tx.schema()
                        .create(name, |table| {
                            table.id();
                            table.string("name");
                            table.string("state").nullable();
                        })
                        .await?;
                }
                tx.schema()
                    .create("tickets", |table| {
                        table.id();
                        table.string("code");
                        table.string("state");
                        table.big_integer("owner_id");
                        table.big_integer("client_id");
                        table.big_integer("cost_cents");
                        table.boolean("is_secret").default(false);
                    })
                    .await?;
                tx.schema()
                    .create("parcels", |table| {
                        table.id();
                        table.string("code");
                        table.string("state");
                        table.big_integer("client_id");
                    })
                    .await?;
                tx.schema()
                    .create("ticket_topic", |table| {
                        table.big_integer("topic_id");
                        table.big_integer("ticket_id");
                    })
                    .await
            })
            .await?;
            let clerk = clerk().await?;
            let one = create!(Client { name: "Alder" }).await?;
            let two = create!(Client { name: "Birch" }).await?;
            let topic = create!(Topic {
                name: "Sails",
                state: "open"
            })
            .await?;
            for (number, state, owner_id, client_id, is_secret) in [
                (1, "open", admin_id, one.id, false),
                (2, "lost", admin_id, one.id, false),
                (3, "done", clerk.id, one.id, false),
                (4, "open", clerk.id, two.id, false),
                (5, "open", clerk.id, one.id, true),
                (6, "open", clerk.id, two.id, false),
            ] {
                let ticket = create!(Ticket {
                    code: format!("T-{number}"),
                    state,
                    owner_id,
                    client_id,
                    cost_cents: number * 100,
                    is_secret,
                })
                .await?;
                if number <= 3 {
                    topic.tickets().attach(ticket.id).await?;
                }
            }
            for (code, state, client_id) in [
                ("P-1", "sent", one.id),
                ("P-2", "delivered", one.id),
                ("P-3", "delivered", one.id),
                ("P-4", "sent", two.id),
            ] {
                create!(Parcel { code, state, client_id }).await?;
            }
            Ok::<_, laravel::Error>(clerk)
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

/// The tabs `page` draws: the words, with the number after them, and the open one in brackets.
fn tabs(page: &TestResponse) -> String {
    let text = page.text();
    let Some((_, nav)) = text.split_once("<nav class=\"nv-tabs nv-list-tabs\"") else {
        return String::new();
    };
    let nav = nav.split("</nav>").next().unwrap_or_default();
    nav.split("<a ")
        .skip(1)
        .map(|link| {
            let (head, body) = link.split_once('>').expect("a link");
            let mut words = Vec::new();
            for part in body.split('>') {
                let word = part.split('<').next().unwrap_or_default().trim();
                if !word.is_empty() {
                    words.push(word);
                }
            }
            let words = words.join(" ");
            if head.contains("aria-current=\"page\"") {
                format!("[{words}]")
            } else {
                words
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

async fn a_tab_shows_its_records_and_every_tab_its_number(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection).await?;
    let page = app.get("/admin/tickets").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(
        tabs(&page),
        "[All 6], Open 4, Open or lost 5, By hand 5, Dear 2, Mine 2"
    );
    assert_eq!(codes(&page, 'T').len(), 6);
    // Links to the list, for a page without the script as well; none poses as a tab's widget.
    page.assert_see("<nav class=\"nv-tabs nv-list-tabs\" id=\"nv-tabs\" aria-label=\"Tabs\">")
        .assert_see("id=\"nv-tab-all\" href=\"/admin/tickets\" hx-get=\"/admin/tickets\" aria-current=\"page\"")
        .assert_see("href=\"/admin/tickets?tab=open-or-lost\"")
        .assert_dont_see("role=\"tablist\"");

    for (tab, shown) in [
        ("open", vec!["T-1", "T-4", "T-5", "T-6"]),
        ("open-or-lost", vec!["T-1", "T-2", "T-4", "T-5", "T-6"]),
        ("by-hand", vec!["T-1", "T-2", "T-4", "T-5", "T-6"]),
        ("dear", vec!["T-5", "T-6"]),
        ("mine", vec!["T-1", "T-2"]),
    ] {
        let page = app.get(format!("/admin/tickets?tab={tab}")).acting_as(&admin).await;
        page.assert_ok();
        assert_eq!(codes(&page, 'T'), shown, "{tab}");
        assert!(tabs(&page).starts_with("All 6, "), "{}", tabs(&page));
        assert!(tabs(&page).contains(&format!(" {}]", shown.len())), "{}", tabs(&page));
    }

    // Who sees what stays `fn query`, also where the tab says `or`; and the condition on a column
    // the clerk doesn't get is the application's word.
    let page = app.get("/admin/tickets").acting_as(&clerk).await;
    assert_eq!(
        tabs(&page),
        "[All 5], Open 3, Open or lost 4, By hand 4, Dear 1, Mine 3"
    );
    for (tab, shown) in [
        ("open-or-lost", vec!["T-1", "T-2", "T-4", "T-6"]),
        ("by-hand", vec!["T-1", "T-2", "T-4", "T-6"]),
        ("dear", vec!["T-6"]),
        ("mine", vec!["T-3", "T-4", "T-6"]),
    ] {
        let page = app.get(format!("/admin/tickets?tab={tab}")).acting_as(&clerk).await;
        assert_eq!(codes(&page, 'T'), shown, "{tab}");
        page.assert_dont_see("cost_cents").assert_dont_see("Cost cents");
    }
    Ok(())
}

async fn an_unknown_tab_opens_the_first(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    for address in ["?tab=nothing", "?tab=", "?tab=Open", "?tab=all", "?tab=%D1%8F%27%22--"] {
        let page = app.get(format!("/admin/tickets{address}")).acting_as(&admin).await;
        page.assert_ok().assert_dont_see("tab=nothing");
        assert!(tabs(&page).starts_with("[All 6]"), "{address}: {}", tabs(&page));
        let csv = app
            .get(format!("/admin/tickets/export{address}"))
            .acting_as(&admin)
            .await;
        csv.assert_ok();
        assert_eq!(codes(&csv, 'T').len(), 6, "{address}");
    }
    // Without "All" the list opens with its first tab, and that is where an unknown name leads.
    for address in ["", "?tab=nothing", "?tab=all", "?search=P"] {
        let page = app.get(format!("/admin/parcels{address}")).acting_as(&admin).await;
        page.assert_ok();
        assert_eq!(tabs(&page), "[On its way 2], Delivered 2, Returned 0", "{address}");
        assert_eq!(codes(&page, 'P'), ["P-4", "P-1"], "{address}");
    }
    Ok(())
}

/// The numbers are of what a click gives: under the search and the filters set.
async fn tabs_search_filters_sort_and_pages_keep_to_each_other(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection).await?;
    let page = app
        .get("/admin/tickets?client=1&tab=open-or-lost&sort=-code&per_page=2&search=T-")
        .acting_as(&admin)
        .await;
    page.assert_ok();
    assert_eq!(
        tabs(&page),
        "All 4, Open 2, [Open or lost 3], By hand 3, Dear 1, Mine 2"
    );
    assert_eq!(codes(&page, 'T'), ["T-5", "T-2"]);
    // Another tab keeps all but the page; so do the search, a filter, a sort and the page size.
    page.assert_see("href=\"/admin/tickets?tab=open&amp;search=T-&amp;client=1&amp;sort=-code&amp;per_page=2\"")
        .assert_see("href=\"/admin/tickets?search=T-&amp;client=1&amp;sort=-code&amp;per_page=2\"")
        .assert_see("href=\"/admin/tickets?tab=open-or-lost&amp;search=T-&amp;client=1&amp;sort=-code&amp;per_page=2&amp;page=2\"")
        .assert_see("<input type=\"hidden\" name=\"tab\" value=\"open-or-lost\">")
        .assert_see("href=\"/admin/tickets/export?tab=open-or-lost&amp;search=T-&amp;client=1&amp;sort=-code\"")
        // Where an action on these rows comes back to.
        .assert_see("name=\"back\" value=\"/admin/tickets?tab=open-or-lost&amp;search=T-&amp;client=1&amp;sort=-code&amp;per_page=2\"");
    let hidden = page.text().matches("name=\"tab\" value=\"open-or-lost\"").count();
    assert!(
        hidden >= 4,
        "the search, two filters and the page size keep the tab: {hidden}"
    );
    let page = app
        .get("/admin/tickets?client=1&tab=open-or-lost&sort=-code&per_page=2&page=2")
        .acting_as(&admin)
        .await;
    assert_eq!(codes(&page, 'T'), ["T-1"]);
    page.assert_see("href=\"/admin/tickets?tab=open&amp;client=1&amp;sort=-code&amp;per_page=2\"");

    // The script's answer names the same address, for the address bar and the back button.
    let part = app
        .get("/admin/tickets?tab=mine&search=T-1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .await;
    part.assert_header("HX-Push-Url", "/admin/tickets?tab=mine&search=T-1");

    // A download has the open tab's rows.
    let csv = app
        .get("/admin/tickets/export?tab=by-hand&sort=-code&client=1")
        .acting_as(&clerk)
        .await;
    csv.assert_ok();
    assert_eq!(codes(&csv, 'T'), ["T-2", "T-1"]);
    let mine = app.get("/admin/tickets/export?tab=mine").acting_as(&clerk).await;
    assert_eq!(codes(&mine, 'T'), ["T-3", "T-4", "T-6"]);
    Ok(())
}

async fn a_record_and_an_action_come_back_to_the_tab(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let list = "/admin/tickets?tab=mine&sort=-code";
    // The record's neighbours are those of the tab.
    let record = app.get("/admin/tickets/2").acting_as(&admin).from(list).await;
    record
        .assert_ok()
        .assert_see("href=\"/admin/tickets?tab=mine&amp;sort=-code\"");
    assert!(
        record.text().contains("/admin/tickets/1?back="),
        "the next one of the tab"
    );
    assert!(!record.text().contains("/admin/tickets/3?back="), "T-3 isn't mine");

    let done = app
        .post("/admin/tickets/actions/close")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", list)])
        .await;
    done.assert_redirect_to(list);
    let touched = app
        .post("/admin/tickets/bulk/touch")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("records[]", "2"),
            ("back", "/admin/tickets?tab=open"),
        ])
        .await;
    touched.assert_redirect_to("/admin/tickets?tab=open");
    // T-1 is closed: the tab counts as it is now.
    let page = app.get("/admin/tickets?tab=open").acting_as(&admin).await;
    assert_eq!(codes(&page, 'T'), ["T-4", "T-5", "T-6"]);
    assert!(tabs(&page).starts_with("All 6, [Open 3]"), "{}", tabs(&page));
    let saved = app
        .post("/admin/tickets/4")
        .acting_as(&admin)
        .form([
            ("code", "T-4"),
            ("state", "open"),
            ("client_id", "2"),
            ("back", "/admin/tickets?tab=open"),
        ])
        .await;
    saved.assert_redirect_to("/admin/tickets?tab=open");
    Ok(())
}

/// A related list shows its resource's tabs over the record's own records, and no others, also
/// joined with another table that has a column of the same name.
async fn a_related_list_has_the_tabs_over_its_own_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection).await?;
    let list = "/admin/related/clients/1/tickets";
    let page = app.get(list).acting_as(&clerk).await;
    page.assert_ok();
    assert_eq!(
        tabs(&page),
        "[All 3], Open 1, Open or lost 2, By hand 2, Dear 0, Mine 1"
    );
    page.assert_see(&format!("href=\"{list}?tab=by-hand\""));
    for tab in ["open-or-lost", "by-hand"] {
        let page = app.get(format!("{list}?tab={tab}")).acting_as(&clerk).await;
        assert_eq!(codes(&page, 'T'), ["T-1", "T-2"], "{tab}");
        let joined = format!("/admin/related/topics/1/tickets?tab={tab}");
        let page = app.get(joined).acting_as(&admin).await;
        page.assert_ok();
        assert_eq!(codes(&page, 'T'), ["T-1", "T-2"], "{tab}");
        assert!(tabs(&page).starts_with("All 3, Open 1, "), "{}", tabs(&page));
    }

    // Under the record, the tab over the list says how many records there are, whichever of them
    // the list opens on.
    let page = app.get("/admin/clients/1?related=parcels").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(tabs(&page), "[On its way 1], Delivered 2, Returned 0");
    assert_eq!(codes(&page, 'P'), ["P-1"]);
    page.assert_see("id=\"nv-related-parcels-count\" data-related-count>3<");
    let page = app.get("/admin/clients/1?related=tickets").acting_as(&admin).await;
    page.assert_see("id=\"nv-related-tickets-count\" data-related-count>4<")
        .assert_see("id=\"nv-related-parcels-count\" data-related-count>3<");
    assert!(tabs(&page).starts_with("[All 4]"), "{}", tabs(&page));

    // A table that doesn't count its rows has no number there, open or not.
    for open in ["tickets", "crated"] {
        let page = app
            .get(format!("/admin/clients/1?related={open}"))
            .acting_as(&admin)
            .await;
        page.assert_see("id=\"nv-related-parcels-count\"")
            .assert_see("<span>Crated</span>")
            .assert_dont_see("nv-related-crated-count");
    }
    Ok(())
}

async fn a_list_on_a_page_has_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let page = app.get("/admin?tab=open").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(tabs(&page), "");
    assert_eq!(codes(&page, 'T').len(), 6);
    assert_eq!(codes(&page, 'P').len(), 4);
    // Nor does the panel's search look in one tab only.
    let found = app.get("/admin/_search?q=P-2").acting_as(&admin).await;
    found.assert_see("href=\"/admin/parcels/2\"");
    Ok(())
}

async fn the_numbers_cost_one_query(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    let log = QueryLog::listen(&app).await;
    let counts = |queries: &[String]| queries.iter().filter(|sql| sql.contains("count(")).count();
    for address in ["/admin/tickets", "/admin/tickets?tab=mine&search=T"] {
        let (page, queries) = log.count(app.get(address).acting_as(&admin)).await;
        page.assert_ok();
        // The table's own, the client filter's of its records, and one for all the other tabs.
        assert_eq!(counts(&queries), 3, "{address}: {queries:#?}");
    }
    let (page, queries) = log.count(app.get("/admin/uncounted").acting_as(&admin)).await;
    page.assert_ok();
    assert_eq!(tabs(&page), "[All], On its way, Delivered");
    assert_eq!(counts(&queries), 0, "{queries:#?}");
    let page = app.get("/admin/uncounted?tab=delivered").acting_as(&admin).await;
    assert_eq!(tabs(&page), "All, On its way, [Delivered]");
    assert_eq!(codes(&page, 'P'), ["P-3", "P-2"]);
    Ok(())
}

async fn an_empty_tab_says_so(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    app.get("/admin/parcels?tab=returned")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Nothing in “Returned”")
        .assert_see("Records show here once they fit this tab.")
        .assert_dont_see("No parcels yet");
    let page = app
        .get("/admin/tickets")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    assert!(tabs(&page).starts_with("[Геть усі 6], Відкриті 4"), "{}", tabs(&page));
    page.assert_see("?tab=open\"");
    Ok(())
}

/// A condition of another model's column compiles; the list then says which tab is at fault.
async fn a_tab_about_another_model_is_named(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection).await?;
    for address in [
        "/admin/mistaken",
        "/admin/mistaken?tab=fine",
        "/admin/mistaken?tab=wrong",
    ] {
        app.get(address)
            .acting_as(&admin)
            .await
            .assert_status(500)
            .assert_see("the tab “Wrong” of the table of `Subject`");
    }
    Ok(())
}

on_each_database! {
    a_tab_shows_its_records_and_every_tab_its_number => "navis_tabs_shown",
    an_unknown_tab_opens_the_first => "navis_tabs_unknown",
    tabs_search_filters_sort_and_pages_keep_to_each_other => "navis_tabs_together",
    a_record_and_an_action_come_back_to_the_tab => "navis_tabs_back",
    a_related_list_has_the_tabs_over_its_own_records => "navis_tabs_related",
    a_list_on_a_page_has_none => "navis_tabs_page",
    the_numbers_cost_one_query => "navis_tabs_queries",
    an_empty_tab_says_so => "navis_tabs_empty",
    a_tab_about_another_model_is_named => "navis_tabs_mistaken",
}
