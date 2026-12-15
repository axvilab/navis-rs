//! The search over the whole panel: each resource by its own searched columns, scope and policy,
//! the menu, and the application's own handlers; what a user may not see leaves no trace.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::block::{Badge, Text};
use navis::{Direction, Icon, Notice, Page, PageContext, Panel, Resource, SearchResult, SearchTerm, Table};
use support::{User, app_with, on_each_database};

#[model]
pub struct Desk {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tickets: HasMany<Ticket>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub desk_id: i64,
    pub subject: String,
    pub code: String,
    pub owner_id: i64,
    #[default]
    pub is_private: bool,
    #[belongs_to]
    pub desk: BelongsTo<Desk>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct TicketPolicy;

#[laravel::auth::policy]
impl TicketPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(user: &User, ticket: &Ticket) -> bool {
        user.is_admin || !ticket.is_private
    }
    pub fn create(_user: &User) -> bool {
        false
    }
    pub fn update(_user: &User, _ticket: &Ticket) -> bool {
        false
    }
    pub fn delete(_user: &User, _ticket: &Ticket) -> bool {
        false
    }
}

/// A clerk's own tickets, and of those only what isn't private to view.
pub struct Tickets;

#[navis::resource(policy = TicketPolicy, relations(desk))]
impl Resource for Tickets {
    type Model = Ticket;
    const ICON: Icon = Icon::Ticket;

    fn query(query: Builder<Ticket>, user: &User) -> Builder<Ticket> {
        let query = query.with(Ticket::desk);
        if user.is_admin {
            query
        } else {
            query.filter(Ticket::owner_id.eq(user.id))
        }
    }

    fn title(ticket: &Ticket) -> String {
        ticket.subject.clone()
    }

    /// Reads a relation, which its query loads.
    fn description(ticket: &Ticket) -> Option<String> {
        Some(format!("{}, {}", ticket.desk.name, ticket.code))
    }

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table
            .column(Ticket::subject)
            .searchable()
            .column(Ticket::code)
            .column(Ticket::desk)
            .show(Desk::name)
            .searchable()
            .default_sort(Ticket::id, Direction::Ascending)
    }

    async fn badge(_cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        Ok(Some(Badge::new("waiting-badge")))
    }
}

#[model]
pub struct Reply {
    pub id: i64,
    pub ticket_id: i64,
    pub words: String,
    #[belongs_to]
    pub ticket: BelongsTo<Ticket>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Its title reads a relation its query doesn't load, which panics.
pub struct Replies;

#[navis::resource]
impl Resource for Replies {
    type Model = Reply;

    fn title(reply: &Reply) -> String {
        format!("About {}", reply.ticket.subject)
    }

    fn table(table: Table<Reply>) -> Table<Reply> {
        table.column(Reply::words).searchable()
    }
}

/// Reached through the tickets.
pub struct Desks;

#[navis::resource]
impl Resource for Desks {
    type Model = Desk;
    const IN_MENU: bool = false;
}

/// In the menu, out of the search.
pub struct Accounts;

#[navis::resource]
impl Resource for Accounts {
    type Model = User;
    const IN_SEARCH: bool = false;

    fn table(table: Table<User>) -> Table<User> {
        table.column(User::name).searchable()
    }
}

#[navis::page(label = "Ticket figures", allowed = admins)]
async fn figures(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Ticket figures"))
}

#[navis::page]
async fn saying(_cx: PageContext<User>) -> navis::Result<Page> {
    Notice::new("Kept for the next page").send();
    Ok(Page::new("Saying").add(Text::new("It said so")))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

/// Two handlers of the application's own: the second fails for "flood".
fn panel(panel: Panel<User>) -> Panel<User> {
    panel
        .search_using(async |term: SearchTerm, cx: PageContext<User>| {
            Ok(["How to print", "How to water"]
                .into_iter()
                .filter(|title| title.contains(&*term))
                .map(|title| {
                    SearchResult::new(title, "/help")
                        .icon(Icon::BookOpen)
                        .description(format!("for {}", cx.user().name))
                        .group("Help")
                })
                .chain(
                    term.contains("evil")
                        .then(|| SearchResult::new("Evil", "javascript:alert(1)")),
                )
                .chain(
                    term.contains("many")
                        .then(|| SearchResult::new("Loose", "https://example.com/loose")),
                )
                .collect())
        })
        .search_using(async |term: SearchTerm| {
            if term.contains("flood") {
                return Err(laravel::Error::msg("the manual is under water"));
            }
            Ok((0..if term.contains("many") { 40 } else { 0 })
                .map(|number| SearchResult::new(format!("Chapter <{number}>"), "/manual"))
                .collect())
        })
}

/// The admin and the clerk, with tickets of both.
async fn helpdesk(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(connection, panel).await?;
    let owner = admin.id;
    let clerk = app
        .scope(async move || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("desks", |table| {
                        table.id();
                        table.string("name");
                        table.timestamps();
                    })
                    .await?;
                tx.schema()
                    .create("tickets", |table| {
                        table.id();
                        table.big_integer("desk_id");
                        table.string("subject");
                        table.string("code");
                        table.big_integer("owner_id");
                        table.boolean("is_private").default(false);
                        table.timestamps();
                    })
                    .await?;
                tx.schema()
                    .create("replies", |table| {
                        table.id();
                        table.big_integer("ticket_id");
                        table.string("words");
                        table.timestamps();
                    })
                    .await
            })
            .await?;
            let clerk = create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            let front = create!(Desk { name: "Front desk" }).await?;
            let back = create!(Desk { name: "Back room" }).await?;
            for (desk, subject, code, owner, private) in [
                (front.id, "Lamp is dark", "T-1", clerk.id, false),
                (front.id, "Lamp in the safe", "T-2", clerk.id, true),
                (back.id, "Lamp of the boss", "T-3", owner, false),
                (back.id, "<b>Bold</b> \"quoted\" 100%", "T-4", clerk.id, false),
                (back.id, "Under_score", "T-5", clerk.id, false),
            ] {
                create!(Ticket {
                    desk_id: desk,
                    subject: subject,
                    code: code,
                    owner_id: owner,
                    is_private: private
                })
                .await?;
            }
            create!(Reply {
                ticket_id: 1,
                words: "Buy a new lamp"
            })
            .await?;
            Ok::<_, laravel::Error>(clerk)
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn search(app: &Application, user: &User, query: &str) -> String {
    let page = app.get(format!("/admin/_search?{query}")).acting_as(user).await;
    page.assert_ok();
    page.text()
}

async fn records_the_user_may_not_see_leave_no_trace(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = helpdesk(connection).await?;
    let list = search(&app, &admin, "_part=list&q=lamp%20i").await;
    assert!(list.contains("data-said=\"2 results\""), "{list}");
    assert!(
        list.contains("href=\"/admin/tickets/1\"") && list.contains("Front desk, T-1"),
        "{list}"
    );
    assert!(list.contains("Lamp in the safe"), "{list}");

    // The clerk: another's ticket is out of scope, the private one isn't theirs to view.
    for query in ["_part=list&q=lamp", "q=lamp"] {
        let found = search(&app, &clerk, query).await;
        assert!(found.contains("Lamp is dark"), "{found}");
        assert!(found.contains("1 result") && !found.contains("2 results"), "{found}");
        assert!(!found.contains("the boss") && !found.contains("in the safe"), "{found}");
    }
    // Nothing they may see: no heading of the resource, and no link to look there.
    for query in ["_part=list&q=safe", "_part=list&q=boss"] {
        let found = search(&app, &clerk, query).await;
        assert!(
            found.contains("No results") && found.contains("Nothing matches"),
            "{found}"
        );
        assert!(!found.contains("Tickets"), "{found}");
    }
    Ok(())
}

async fn a_resource_is_searched_by_its_own_columns(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    // A relation's column, as the table's own search finds it.
    let page = search(&app, &admin, "q=back+room").await;
    assert!(page.contains("Lamp of the boss"), "{page}");
    assert!(
        page.contains("All in Tickets") && page.contains("href=\"/admin/tickets?search=back+room\""),
        "{page}"
    );
    // `code` isn't searched; `Desks` is out of the menu, `Accounts` out of the search.
    assert!(search(&app, &admin, "_part=list&q=T-1").await.contains("No results"));
    assert!(
        !search(&app, &admin, "_part=list&q=Front")
            .await
            .contains("/admin/desks")
    );
    assert!(search(&app, &admin, "_part=list&q=Demo").await.contains("No results"));
    Ok(())
}

async fn the_menu_is_found_by_name(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = helpdesk(connection).await?;
    let list = search(&app, &admin, "_part=list&q=TICKET").await;
    assert!(
        list.contains("href=\"/admin/tickets\"") && list.contains("href=\"/admin/figures\""),
        "{list}"
    );
    let list = search(&app, &clerk, "_part=list&q=ticket").await;
    assert!(
        list.contains("href=\"/admin/tickets\"") && !list.contains("figures"),
        "{list}"
    );
    // Out of the search, still in the menu; out of the menu, in neither.
    assert!(
        search(&app, &admin, "_part=list&q=accoun")
            .await
            .contains("href=\"/admin/accounts\"")
    );
    assert!(search(&app, &admin, "_part=list&q=desks").await.contains("No results"));
    Ok(())
}

async fn one_source_that_fails_leaves_the_others(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    for query in ["q=lamp", "_part=list&q=lamp"] {
        let found = search(&app, &admin, query).await;
        assert!(found.contains("Lamp is dark"), "{found}");
        assert!(found.contains("Some results could not be loaded."), "{found}");
        assert!(
            !found.contains("no title for") && !found.contains("Torn pages\n"),
            "{found}"
        );
    }
    // A handler that fails, alone: it doesn't say that nothing was found.
    let list = search(&app, &admin, "_part=list&q=flood").await;
    assert!(list.contains("Some results could not be loaded."), "{list}");
    assert!(
        !list.contains("Nothing matches") && !list.contains("under water"),
        "{list}"
    );
    Ok(())
}

async fn the_applications_own_handlers_answer_too(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    let list = search(&app, &admin, "_part=list&q=How+to").await;
    assert!(list.contains(">Help</p>") && list.contains("How to print"), "{list}");
    assert!(list.contains("for Demo Admin"), "{list}");
    assert!(list.contains("data-said=\"2 results\""), "{list}");
    // Ten of one handler's, with another's under the same heading; a script's address nowhere.
    let list = search(&app, &admin, "_part=list&q=many").await;
    assert!(
        list.contains("data-said=\"11 results\"") && list.contains("Other results"),
        "{list}"
    );
    assert!(
        list.contains("Chapter &lt;9&gt;") && !list.contains("Chapter &lt;10&gt;"),
        "{list}"
    );
    assert!(
        list.matches("Other results").count() == 1 && list.contains("https://example.com/loose"),
        "{list}"
    );
    let list = search(&app, &admin, "_part=list&q=evil").await;
    assert!(list.contains("No results") && !list.contains("javascript:"), "{list}");
    Ok(())
}

async fn any_term_is_safe(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = helpdesk(connection).await?;
    let found = search(&app, &clerk, "q=bold").await;
    assert!(found.contains("&lt;b&gt;Bold&lt;/b&gt;"), "{found}");
    assert!(!found.contains("<b>Bold"), "{found}");
    // A wildcard is a character like any other.
    for (term, wanted) in [
        ("0%25", 1),
        ("%25%25", 0),
        ("r_s", 1),
        ("__", 0),
        ("%22quoted%22", 1),
        ("%27%27", 0),
    ] {
        let found = search(&app, &clerk, &format!("_part=list&q={term}")).await;
        assert_eq!(found.matches("/admin/tickets/").count(), wanted, "{term}: {found}");
    }
    let found = search(&app, &clerk, "q=%22%3E%3Cscript%3Ealert(1)%3C/script%3E").await;
    assert!(!found.contains("<script>alert"), "{found}");
    // Long, with a byte no text holds, or too short to look for.
    for (term, asked) in [
        ("a".repeat(1000), true),
        ("%00%00lamp%00".to_owned(), true),
        ("l".to_owned(), false),
        ("+++".to_owned(), false),
        (String::new(), false),
    ] {
        let found = search(&app, &admin, &format!("q={term}")).await;
        assert_eq!(found.contains("Type at least two letters."), !asked, "{term}");
        assert!(asked || !found.contains("nv-find-results-"), "{term}: {found}");
    }
    assert!(search(&app, &clerk, "q=%00%00lamp%00").await.contains("Lamp is dark"));
    Ok(())
}

async fn the_list_takes_nothing_from_the_next_page(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    let list = search(&app, &admin, "_part=list&q=lamp").await;
    // Only the options: no menu, so no badge was worked out for it.
    assert!(!list.contains("nv-nav") && !list.contains("waiting-badge"), "{list}");
    let page = search(&app, &admin, "q=lamp").await;
    assert!(
        page.contains("waiting-badge") && page.contains("value=\"lamp\""),
        "{page}"
    );
    // The page has its own box; every other has the one in the top bar.
    assert!(!page.contains("data-find-input"), "{page}");
    let page = app.get("/admin/saying").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<form class=\"nv-find-form\" method=\"get\" action=\"/admin/_search\" role=\"search\"")
        .assert_see("data-pause=\"500\"");
    // A guest signs in and comes back.
    app.get("/admin/_search?q=lamp")
        .await
        .assert_redirect_to("/admin/login");
    Ok(())
}

/// What names a record is looked through first: a ticket called so stands before one whose desk is.
async fn a_record_named_so_comes_first(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    let found = search(&app, &admin, "_part=list&q=de").await;
    let at = |ticket: &str| found.find(&format!("href=\"/admin/tickets/{ticket}\""));
    let (named, by_desk) = (at("5"), at("1"));
    assert!(named.is_some() && named < by_desk && by_desk < at("2"), "{found}");
    assert_eq!(found.matches("href=\"/admin/tickets/5\"").count(), 1, "{found}");
    Ok(())
}

on_each_database! {
    a_record_named_so_comes_first => "navis_panel_search_8",
    records_the_user_may_not_see_leave_no_trace => "navis_panel_search_1",
    a_resource_is_searched_by_its_own_columns => "navis_panel_search_2",
    the_menu_is_found_by_name => "navis_panel_search_3",
    one_source_that_fails_leaves_the_others => "navis_panel_search_4",
    the_applications_own_handlers_answer_too => "navis_panel_search_5",
    any_term_is_safe => "navis_panel_search_6",
    the_list_takes_nothing_from_the_next_page => "navis_panel_search_7",
}
