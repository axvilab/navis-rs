//! A belongs-to the resource lists is a column of its table: it shows the related record's title,
//! or the column `.show(..)` names, linked to the record's page, "Hidden" where the user doesn't
//! see the related resource or record, and is searched, sorted and downloaded through the related
//! resource, with one query for the titles of a page.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    pub archived: bool,
}

#[laravel::input(fills = Team)]
#[validate(anyone)]
pub struct StoreTeam {
    #[validate(required)]
    pub name: String,
}

/// Clerks don't see the teams.
pub struct TeamPolicy;

#[laravel::auth::policy]
impl TeamPolicy {
    pub fn view_any(user: &User) -> bool {
        !user.is_clerk
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _team: &Team) -> bool {
        true
    }
    pub fn update(_user: &User, _team: &Team) -> bool {
        true
    }
    pub fn delete(_user: &User, _team: &Team) -> bool {
        true
    }
}

pub struct Teams;

#[navis::resource(input = StoreTeam, policy = TeamPolicy)]
impl Resource for Teams {
    type Model = Team;

    /// An archived team is nobody's to see.
    fn query(query: Builder<Team>, _user: &User) -> Builder<Team> {
        query.filter(Team::archived.eq(false))
    }
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub team_id: i64,
    pub title: String,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

/// Shows the team by its name, searched and sorted by it.
pub struct Tickets;

#[navis::resource(relations(team))]
impl Resource for Tickets {
    type Model = Ticket;

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table
            .column(Ticket::title)
            .searchable()
            .column(Ticket::team)
            .show(Team::name)
            .searchable()
            .sortable()
            .export_csv()
    }
}

#[model]
pub struct Note {
    pub id: i64,
    pub team_id: i64,
    pub body: String,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

/// The table generated from the model.
pub struct Notes;

#[navis::resource(relations(team))]
impl Resource for Notes {
    type Model = Note;
}

#[model]
pub struct Memo {
    pub id: i64,
    pub team_id: i64,
    pub body: String,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

/// Shows the team by its title, searched by the teams' own search.
pub struct Memos;

#[navis::resource(relations(team))]
impl Resource for Memos {
    type Model = Memo;

    fn table(table: Table<Memo>) -> Table<Memo> {
        table.column(Memo::body).column(Memo::team).searchable()
    }
}

/// The tables; the teams Zeta, Alpha and Retired (archived), a ticket, a note and a memo for
/// each; the clerk.
async fn desk(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("teams", |table| {
                    table.id();
                    table.string("name");
                    table.boolean("archived");
                })
                .await?;
            for name in ["tickets", "notes", "memos"] {
                tx.schema()
                    .create(name, |table| {
                        table.id();
                        table.big_integer("team_id");
                        table.string(if name == "tickets" { "title" } else { "body" });
                    })
                    .await?;
            }
            Ok(())
        })
        .await?;
        for (name, archived) in [("Zeta", false), ("Alpha", false), ("Retired", true)] {
            let team = create!(Team { name, archived }).await?;
            create!(Ticket {
                team_id: team.id,
                title: format!("Ticket {}", &name[..1])
            })
            .await?;
            create!(Note {
                team_id: team.id,
                body: format!("Note of {name}")
            })
            .await?;
            create!(Memo {
                team_id: team.id,
                body: format!("Memo of {name}")
            })
            .await?;
        }
        create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password"
        })
        .await
    })
    .await
}

/// The tickets the table shows, in order, by the letter of their team: `Ticket Z` is Zeta's.
fn titles(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let mut found = Vec::new();
    for part in text.split("\">Ticket ").skip(1) {
        let letter: String = part.chars().take(1).collect();
        if !found.contains(&letter) {
            found.push(letter);
        }
    }
    found
}

async fn a_column_shows_the_related_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = desk(&app).await?;
    let page = app.get("/admin/tickets").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-col=\"team\"")
        .assert_see("href=\"/admin/teams/1/edit\" hx-boost=\"false\"><span class=\"nv-cell-text\">Zeta</span>")
        .assert_see("href=\"/admin/teams/2/edit\" hx-boost=\"false\"><span class=\"nv-cell-text\">Alpha</span>")
        // A record the user doesn't see is hidden, and so is its name.
        .assert_see("<span class=\"nv-cell-text is-placeholder\">Hidden</span>")
        .assert_dont_see(">Retired<")
        .assert_dont_see("team_id");
    // The generated table shows the record's title in place of its key.
    app.get("/admin/notes")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-col=\"team\"")
        .assert_see("<span class=\"nv-cell-text\">Zeta</span></a>")
        .assert_dont_see("data-col=\"team_id\"");
    // Who doesn't see the related resource sees "Hidden", linked nowhere, in their language.
    app.get("/admin/tickets")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("<span class=\"nv-cell-text\">Zeta</span>")
        .assert_see("<span class=\"nv-cell-text is-placeholder\">Hidden</span>")
        .assert_dont_see("/admin/teams/");
    app.get("/admin/tickets")
        .acting_as(&clerk)
        .header("accept-language", "uk")
        .await
        .assert_see("Приховано");
    Ok(())
}

async fn the_column_is_searched_through_the_related_resource(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = desk(&app).await?;
    let found = app.get("/admin/tickets?search=alp").acting_as(&admin).await;
    assert_eq!(titles(&found), ["A"]);
    // The ticket's own column is still searched.
    let found = app.get("/admin/tickets?search=ticket+z").acting_as(&admin).await;
    assert_eq!(titles(&found), ["Z"]);
    // A record outside the related resource's scope isn't found by its name.
    let found = app.get("/admin/tickets?search=retired").acting_as(&admin).await;
    assert!(titles(&found).is_empty(), "{}", found.text());
    // Nor by who doesn't see the related resource.
    let found = app.get("/admin/tickets?search=alpha").acting_as(&clerk).await;
    assert!(titles(&found).is_empty(), "{}", found.text());
    // Without `.show(..)` the related resource's own search finds the records.
    app.get("/admin/memos?search=zet")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Memo of Zeta")
        .assert_dont_see("Memo of Alpha");
    Ok(())
}

async fn the_column_is_sorted_by_the_shown_column(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    desk(&app).await?;
    let page = app.get("/admin/tickets?sort=team").acting_as(&admin).await;
    page.assert_ok().assert_see("href=\"/admin/tickets?sort=-team\"");
    // A record the user doesn't see has no name to sort by, so it comes last either way.
    assert_eq!(titles(&page), ["A", "Z", "R"]);
    let page = app.get("/admin/tickets?sort=-team").acting_as(&admin).await;
    assert_eq!(titles(&page), ["Z", "A", "R"]);
    Ok(())
}

async fn the_download_holds_the_titles(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = desk(&app).await?;
    let file = app.get("/admin/tickets/export?sort=team").acting_as(&admin).await;
    let text = file.text();
    assert_eq!(
        text.trim_start_matches('\u{feff}'),
        "Title,Team\r\nTicket A,Alpha\r\nTicket Z,Zeta\r\nTicket R,Hidden\r\n"
    );
    let file = app.get("/admin/tickets/export?search=zeta").acting_as(&admin).await;
    assert_eq!(
        file.text().trim_start_matches('\u{feff}'),
        "Title,Team\r\nTicket Z,Zeta\r\n"
    );
    let file = app.get("/admin/tickets/export").acting_as(&clerk).await;
    assert!(!file.text().contains(",Zeta"), "{}", file.text());
    assert!(file.text().contains("Ticket Z,Hidden\r\n"), "{}", file.text());
    Ok(())
}

async fn the_titles_cost_one_query(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    desk(&app).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/teams").acting_as(&admin).await.assert_ok();
    app.get("/admin/tickets").acting_as(&admin).await.assert_ok();
    app.get("/admin/notes").acting_as(&admin).await.assert_ok();
    let count = async |path: &'static str| {
        let (page, queries) = log.count(app.get(path).acting_as(&admin)).await;
        page.assert_ok()
            .assert_see("class=\"nv-cell-link\" href=\"/admin/teams/");
        queries
    };
    let few = count("/admin/tickets?sort=team&search=e").await;
    let few_generated = count("/admin/notes").await;
    app.scope(async || {
        for number in 1..=47 {
            let team = create!(Team {
                name: format!("Team {number:02}"),
                archived: false
            })
            .await?;
            create!(Ticket {
                team_id: team.id,
                title: format!("Ticket {number:02}")
            })
            .await?;
            create!(Note {
                team_id: team.id,
                body: format!("Note {number:02}")
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let many = count("/admin/tickets?sort=team&search=e").await;
    let many_generated = count("/admin/notes").await;
    // The user, the count, the page and the titles.
    assert_queries("a table with a relation's column", &few, &many, 4);
    assert_queries(
        "a generated table with a relation's column",
        &few_generated,
        &many_generated,
        4,
    );
    Ok(())
}

on_each_database! {
    a_column_shows_the_related_record => "navis_relation_columns_1",
    the_column_is_searched_through_the_related_resource => "navis_relation_columns_2",
    the_column_is_sorted_by_the_shown_column => "navis_relation_columns_3",
    the_download_holds_the_titles => "navis_relation_columns_4",
    the_titles_cost_one_query => "navis_relation_columns_5",
}
