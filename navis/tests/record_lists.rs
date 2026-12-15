//! A resource's records among a page's blocks: drawn by the table's own code, kept to the
//! resource's scope and policy, with row actions and forms that come back to the page.

mod support;

use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use navis::block::{Button, EmptyState, Grid, Live, RecordList, Section, Text};
use navis::{
    Action, Actions, Color, Columns, Direction, Done, Operation, Page, PageContext, PageSize, RecordContext, Resource,
    Screens, Table, url,
};
use support::{QueryLog, User, app, assert_queries, sqlite};

#[model]
pub struct Port {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub parcels: HasMany<Parcel>,
}

pub struct Ports;

#[navis::resource(relations(parcels))]
impl Resource for Ports {
    type Model = Port;

    fn table(table: Table<Port>) -> Table<Port> {
        table.column(Port::name).column(Port::parcels).count()
    }

    fn screens(screens: Screens<Port>) -> Screens<Port> {
        screens
            .list(|list| list.below(RecordList::<Ports>::new().per_page(PageSize::Rows(1))))
            .record(|record| record.below_using(parcels_to))
    }
}

async fn parcels_to(cx: RecordContext<User, Port>) -> navis::Result<Vec<navis::block::Block>> {
    let port = cx.record().id;
    let list = RecordList::<Parcels>::new().query(|parcels| parcels.filter(Parcel::port_id.eq(port)));
    Ok(vec![list.into()])
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub number: String,
    pub port_id: i64,
    pub weight: i64,
    pub clerk_id: i64,
    pub sealed: bool,
    #[belongs_to]
    pub port: BelongsTo<Port>,
}

#[laravel::input(fills = Parcel)]
#[validate(anyone)]
pub struct ParcelInput {
    #[validate(required)]
    pub number: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Weigh {
    #[validate(min_value(1))]
    pub weight: i64,
}

/// A clerk sees the parcels they handle and may not change a sealed one.
pub struct Parcels;

#[navis::resource(relations(port), input = ParcelInput)]
impl Resource for Parcels {
    type Model = Parcel;

    fn query(query: Builder<Parcel>, user: &User) -> Builder<Parcel> {
        if user.is_admin {
            query
        } else {
            query.filter(Parcel::clerk_id.eq(user.id))
        }
    }

    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Parcel>) -> bool {
        match operation {
            Operation::Update(parcel) | Operation::Delete(parcel) => cx.user().is_admin || !parcel.sealed,
            _ => true,
        }
    }

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table
            .column(Parcel::number)
            .searchable()
            .sortable()
            .column(Parcel::port)
            .column(Parcel::weight)
            .label("Grams")
            .badge()
            .color_for(1, Color::Danger)
            .hidden_by_default()
            .column(Parcel::sealed)
            .filter(Parcel::sealed)
            .export_csv()
            .per_page(PageSize::Rows(10))
            .default_sort(Parcel::number, Direction::Ascending)
    }

    fn actions(actions: Actions<Parcel>) -> Actions<Parcel> {
        actions
            .row(
                Action::new("seal")
                    .confirm("Seal :title?")
                    .allowed(|cx: &RecordContext<User, Parcel>| !cx.record().sealed)
                    .run(async |cx: RecordContext<User, Parcel>| {
                        cx.into_record().update().sealed(true).await?;
                        Ok(Done::notice("Sealed"))
                    }),
            )
            .row(
                Action::new("weigh").run(async |cx: RecordContext<User, Parcel>, input: Weigh| {
                    cx.into_record().update().weight(input.weight).await?;
                    Ok(Done::notice("Weighed"))
                }),
            )
            .row(Action::replicate())
    }
}

/// Only an admin sees the vault.
#[model]
pub struct Gem {
    pub id: i64,
    pub name: String,
}

pub struct Gems;

#[navis::resource]
impl Resource for Gems {
    type Model = Gem;

    async fn allowed(cx: &PageContext<User>, _operation: Operation<'_, Gem>) -> bool {
        cx.user().is_admin
    }
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Harbour")
        .add(
            Section::new("Light parcels")
                .actions([Button::link("All parcels", url::list::<Parcels>())])
                .add(
                    RecordList::<Parcels>::new()
                        .query(|parcels| parcels.filter(Parcel::weight.lt(100)))
                        .columns((Parcel::weight, Parcel::number, Parcel::port))
                        .default_sort(Parcel::weight, Direction::Descending)
                        .per_page(PageSize::Rows(2)),
                ),
        )
        .add(
            Grid::new(Columns::Two)
                .add(
                    Section::new("The vault")
                        .actions([Button::link("All gems", url::list::<Gems>())])
                        .add(RecordList::<Gems>::new()),
                )
                .add(Section::new("Beside the vault").add(Text::new("A guard")))
                .add(
                    Section::new("A guarded list")
                        .add(Text::new("Look:"))
                        .add(RecordList::<Gems>::new()),
                ),
        ))
}

/// Everything, however the closure asks for it.
#[navis::page(slug = "wide")]
async fn wide(cx: PageContext<User>) -> navis::Result<Page> {
    let list = RecordList::<Parcels>::new();
    Ok(Page::new("Wide").add(match cx.query("by") {
        Some("or") => list
            .query(|parcels| parcels.filter(Parcel::id.gt(0) | Parcel::clerk_id.gt(0)))
            .query(|parcels| parcels.filter(Parcel::sealed.eq(true) | Parcel::sealed.eq(false))),
        Some("own") => list.query(|_| Parcel::query()),
        Some("union") => list.query(|parcels| laravel::db::union([parcels, Parcel::query()])),
        _ => list,
    }))
}

#[navis::page(slug = "live")]
async fn live(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Live")
        .add(RecordList::<Parcels>::new())
        .add(RecordList::<Parcels>::new())
        .add(Live::new(latest).refresh(std::time::Duration::from_secs(5)))
        .add(Section::new("Gems of the day").add(Live::new(gems))))
}

async fn latest() -> navis::Result<Section> {
    Ok(Section::new("Latest").add(RecordList::<Parcels>::new().per_page(PageSize::Rows(1))))
}

async fn gems() -> navis::Result<RecordList<Gems>> {
    Ok(RecordList::new())
}

#[navis::page(slug = "counted")]
async fn counted(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Counted").add(RecordList::<Parcels>::new().per_page(PageSize::All)))
}

#[navis::page(slug = "odd")]
async fn odd(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Odd").add(match cx.query("with") {
        Some("missing") => RecordList::<Parcels>::new()
            .columns((Parcel::number, Parcel::clerk_id))
            .into(),
        Some("many") => RecordList::<Ports>::new().columns((Port::parcels,)).into(),
        Some("footer") => navis::block::Block::from(
            Section::new("Odd")
                .add(EmptyState::new("No"))
                .footer(RecordList::<Parcels>::new()),
        ),
        _ => RecordList::<Parcels>::new()
            .query(|parcels| parcels.filter(Parcel::weight.gt(10_000)))
            .into(),
    }))
}

/// The tables, two ports, a clerk with two parcels of ten, the others the admin's.
async fn harbour(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("ports", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("gems", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("parcels", |table| {
                    table.id();
                    table.string("number");
                    table.big_integer("port_id");
                    table.big_integer("weight");
                    table.big_integer("clerk_id");
                    table.boolean("sealed");
                })
                .await
        })
        .await?;
        for name in ["Odesa", "Varna"] {
            create!(Port { name }).await?;
        }
        create!(Gem { name: "Ruby" }).await?;
        let clerk = create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password"
        })
        .await?;
        for number in 1..=10 {
            parcel(number, if number <= 2 { clerk.id } else { 1 }).await?;
        }
        Ok(clerk)
    })
    .await
}

async fn parcel(number: i64, clerk_id: i64) -> laravel::Result<()> {
    create!(Parcel {
        number: format!("P-{number:02}"),
        port_id: number % 2 + 1,
        weight: number * 10,
        clerk_id,
        sealed: number == 2,
    })
    .await?;
    Ok(())
}

/// The numbers of the parcels in `html`, as the rows show them.
fn numbers(html: &str) -> Vec<String> {
    html.split("data-col=\"number\"")
        .skip(1)
        .filter_map(|cell| cell.split('<').find_map(|part| part.split_once(">P-")))
        .map(|(_, number)| format!("P-{}", number.trim()))
        .collect()
}

#[tokio::test]
async fn a_list_shows_the_tables_own_rows() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("id=\"nv-records-1-parcels\"")
        // The columns in the order given, one the table hides at first among them, by their
        // labels and looks.
        .assert_see_in_order(&[
            "Light parcels",
            ">Grams<",
            ">Number<",
            ">Port<",
            "id=\"nv-records-1-parcels-row-9\"",
            "nv-badge",
            ">P-09<",
            "Varna",
            "id=\"nv-records-1-parcels-row-8\"",
            ">P-08<",
        ])
        .assert_see("formaction=\"/admin/parcels/actions/seal\"")
        .assert_see("href=\"/admin/parcels/9/edit?back=%2Fadmin\"")
        .assert_see("href=\"/admin/parcels/9?back=%2Fadmin\"")
        .assert_see("id=\"nv-records-1-parcels-row-actions\"")
        .assert_see("name=\"back\" value=\"/admin\"")
        .assert_see(">Ruby<");
    let html = page.text();
    assert_eq!(numbers(&html), ["P-09", "P-08"]);
    let list = html.split("The vault").next().unwrap_or_default();
    let list = list.split("id=\"nv-records-1-parcels\"").nth(1).unwrap_or_default();
    for left_out in [
        "role=\"search\"",
        "nv-sort",
        "nv-pagination",
        "data-select-row",
        "nv-filter",
        "/export",
        ">Sealed<",
        "data-user-hidden",
    ] {
        assert!(!list.contains(left_out), "{left_out} in {list}");
    }
    Ok(())
}

#[tokio::test]
async fn a_list_keeps_to_what_its_user_sees() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let clerk = harbour(&app).await?;
    for by in ["", "or", "own", "union"] {
        let of = async |user: &User| {
            let page = app.get(format!("/admin/wide?by={by}")).acting_as(user).await;
            page.assert_ok();
            numbers(&page.text())
        };
        assert_eq!(of(&admin).await.len(), 10, "the admin's, by `{by}`");
        assert_eq!(of(&clerk).await, ["P-01", "P-02"], "the clerk's, by `{by}`");
    }
    // The sealed one isn't the clerk's to change, as in the table.
    app.get("/admin/wide")
        .acting_as(&clerk)
        .await
        .assert_see("/admin/parcels/1/edit?")
        .assert_dont_see("/admin/parcels/2/edit?")
        .assert_see("/admin/parcels/2?back=");
    Ok(())
}

#[tokio::test]
async fn a_list_of_a_hidden_resource_leaves_nothing() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    let clerk = harbour(&app).await?;
    app.get("/admin")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("The vault")
        .assert_dont_see("All gems")
        .assert_dont_see("Ruby")
        .assert_dont_see("-gems\"")
        // What is beside it, or with it in one section, stays.
        .assert_see("Beside the vault")
        .assert_see("A guarded list")
        .assert_see("Look:");
    app.get("/admin/live")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("Gems of the day");
    let part = app.get("/admin/live?_part=gems").acting_as(&clerk).await;
    part.assert_ok();
    assert_eq!(part.text().trim(), "");
    Ok(())
}

#[tokio::test]
async fn each_list_has_ids_of_its_own() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    let page = app.get("/admin/live").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    for id in [
        "nv-records-1-parcels",
        "nv-records-2-parcels",
        "nv-records-latest-1-parcels",
    ] {
        assert_eq!(html.matches(&format!(" id=\"{id}\"")).count(), 1, "{id}");
        assert_eq!(html.matches(&format!(" id=\"{id}-row-actions\"")).count(), 1, "{id}");
        assert!(html.contains(&format!("form=\"{id}-row-actions\"")), "{id}");
    }
    // Fetched alone a list keeps its ids, and comes back to the page, not to the block.
    app.get("/admin/live?tab=a&_part=latest")
        .acting_as(&admin)
        .header("hx-request", "true")
        .await
        .assert_ok()
        .assert_see(" id=\"nv-records-latest-1-parcels\"")
        .assert_see("name=\"back\" value=\"/admin/live?tab=a\"")
        .assert_dont_see("nv-nav");
    // Beside the resource's own table, and on a record's page.
    app.get("/admin/ports")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(" id=\"nv-list\"")
        .assert_see(" id=\"nv-records-1-ports\"");
    let port = app.get("/admin/ports/1").acting_as(&admin).await;
    port.assert_ok().assert_see("name=\"back\" value=\"/admin/ports/1\"");
    // Below the record's own related list.
    let html = port.text();
    let list = html.split(" id=\"nv-records-1-parcels\"").nth(1).unwrap_or_default();
    assert_eq!(numbers(list), ["P-02", "P-04", "P-06", "P-08", "P-10"]);
    Ok(())
}

#[tokio::test]
async fn an_action_comes_back_to_the_lists_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    let back = "/admin/live?tab=a";
    let send = |action: &str, more: &[(&'static str, &'static str)]| {
        let mut form = vec![("records[]", "3"), ("back", back)];
        form.extend_from_slice(more);
        app.post(format!("/admin/parcels/actions/{action}"))
            .acting_as(&admin)
            .form(form)
    };
    // Its question, its form, the form sent back with what is wrong: each keeps the page.
    for (action, more) in [
        ("seal", vec![]),
        ("weigh", vec![]),
        ("weigh", vec![("_run", "1"), ("weight", "0")]),
    ] {
        send(action, &more)
            .header("hx-request", "true")
            .await
            .assert_see(&format!("name=\"back\" value=\"{back}\""));
    }
    let sealed = send("seal", &[("_confirmed", "1")]).await;
    sealed.assert_redirect_to(back);
    app.get(back)
        .acting_as(&admin)
        .with_cookies_from(&sealed)
        .await
        .assert_see("Sealed");
    let weighed = send("weigh", &[("_run", "1"), ("weight", "7")])
        .header("hx-request", "true")
        .await;
    weighed.assert_ok().assert_header(
        "hx-location",
        r#"{"path":"/admin/live?tab=a","target":"body","swap":"morph:innerHTML"}"#,
    );
    // A copy starts in the form for a new record, which comes back here too.
    send("replicate", &[])
        .await
        .assert_redirect_to("/admin/parcels/create?replicate=3&back=%2Fadmin%2Flive%3Ftab%3Da");
    Ok(())
}

#[tokio::test]
async fn a_form_opened_from_a_list_comes_back_to_its_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    let back = "/admin/live?tab=a";
    let named = "%2Fadmin%2Flive%3Ftab%3Da";
    for path in [
        format!("/admin/parcels/3/edit?back={named}"),
        format!("/admin/parcels/create?replicate=3&back={named}"),
        format!("/admin/parcels/3?back={named}"),
    ] {
        app.get(path)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see(&format!("value=\"{back}\""));
    }
    // From the dialog of the record opened over the page.
    app.get("/admin/parcels/3/edit")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-overlay")
        .header("hx-current-url", "http://localhost/admin/live?tab=a")
        .await
        .assert_see(&format!("value=\"{back}\""));
    let save = |back: &'static str| {
        app.post("/admin/parcels/3")
            .acting_as(&admin)
            .form([("number", "P-03"), ("back", back)])
    };
    // Any page with blocks of the application's: its own ones and the screens it added some to.
    for page in ["/admin/live?tab=a", "/admin", "/admin/ports", "/admin/ports/2"] {
        save(page).await.assert_redirect_to(page);
    }
    // Nowhere else, and a link to the form from such a page leads to the table, as before.
    for elsewhere in [
        "https://evil.example/admin",
        "//evil.example/admin",
        "/admin/../secret",
        "/other",
        "/admin/gems",
    ] {
        save(elsewhere).await.assert_redirect_to("/admin/parcels");
        app.get(format!("/admin/parcels/3?back={elsewhere}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see(&format!("value=\"{elsewhere}\""));
    }
    app.get("/admin/parcels/3/edit")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/live")
        .await
        .assert_see("name=\"back\" value=\"/admin/parcels\"");
    Ok(())
}

#[tokio::test]
async fn a_list_costs_one_query_for_its_rows() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    let log = QueryLog::listen(&app).await;
    let get = || app.get("/admin/counted").acting_as(&admin);
    get().await.assert_ok();
    let (_, few) = log.count(get()).await;
    app.scope(async || {
        for number in 11..=60 {
            parcel(number, 1).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let (page, many) = log.count(get()).await;
    assert_eq!(numbers(&page.text()).len(), 60);
    // The rows, and the titles of their ports.
    let of_list = |queries: &[String]| -> Vec<String> {
        queries
            .iter()
            .filter(|sql| sql.contains("parcels") || sql.contains("ports"))
            .cloned()
            .collect()
    };
    assert_queries("the list", &of_list(&few), &of_list(&many), 2);
    assert!(
        many.iter().all(|sql| !sql.to_lowercase().contains("count(")),
        "{many:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_empty_list_says_so() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    app.get("/admin/odd")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("No parcels yet")
        // There are others, only not here.
        .assert_dont_see("Records appear here");
    Ok(())
}

#[tokio::test]
async fn a_relation_names_its_columns() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    app.get("/admin/odd?with=many")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-col=\"parcels_count\"")
        .assert_dont_see("data-col=\"name\"");
    Ok(())
}

#[tokio::test]
async fn a_mistake_in_a_list_stops_in_debug() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(&app).await?;
    for with in ["missing", "footer"] {
        let page = app.get(format!("/admin/odd?with={with}")).acting_as(&admin).await;
        if cfg!(debug_assertions) {
            page.assert_server_error();
        } else {
            page.assert_ok().assert_dont_see("data-col=\"clerk_id\"");
        }
    }
    Ok(())
}
