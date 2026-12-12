//! Selects with search: an enum of many values is picked in a list with a search box drawn
//! over the native select, in forms and filters, with the icons and colours of the table's
//! column of the same name.

mod support;

use laravel::db::Json;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Color, Form, Icon, Language, Resource, Table};
use support::{Product, app_with, sqlite};

/// Where a boat may be moored: more values than a select shows without a search box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Harbour {
    Antwerp,
    Bergen,
    Gdansk,
    Genoa,
    Hamburg,
    Izmail,
    Kherson,
    Kyiv,
    Lisbon,
    Mykolaiv,
    Odesa,
    Rotterdam,
}

/// A boat's rig: few values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rig {
    Sloop,
    Ketch,
    Yawl,
}

#[model]
pub struct Boat {
    pub id: i64,
    pub name: String,
    pub harbour: Harbour,
    pub rig: Rig,
    /// The harbours it calls at.
    pub calls: Json<Vec<Harbour>>,
    /// The rigs it can sail with.
    pub rigs: Json<Vec<Rig>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
pub struct StoreBoat {
    #[validate(required)]
    pub name: String,
    pub harbour: Harbour,
    pub rig: Rig,
    #[fill(skip)]
    pub calls: Vec<Harbour>,
    #[fill(skip)]
    pub rigs: Vec<Rig>,
}

pub struct Boats;

#[navis::resource(input = StoreBoat, json(calls, rigs))]
impl Resource for Boats {
    type Model = Boat;

    fn table(table: Table<Boat>) -> Table<Boat> {
        table
            .column(Boat::name)
            .searchable()
            .column(Boat::harbour)
            .searchable()
            .icon_for(Harbour::Odesa, Icon::Anchor)
            .column(Boat::rig)
            .badge()
            .color_for(Rig::Sloop, Color::Success)
            .filter(Boat::harbour)
            .filter(Boat::rig)
    }

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.field(Boat::rig).searchable()
    }
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

/// A form and a table with no select of many values.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;
}

const SCRIPT: &str = "http://localhost/vendor/navis/vendor/tom-select-2.7.0.min.js";

async fn boats_app() -> laravel::Result<(Application, support::User)> {
    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel.translations(Language::Uk, r#"{ "Odesa": "Одеса", "Bergen": "Берген" }"#)
    })
    .await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("boats", |table| {
                    table.id();
                    table.string("name");
                    table.string("harbour");
                    table.string("rig");
                    table.json("calls");
                    table.json("rigs");
                    table.timestamps();
                })
                .await
        })
        .await?;
        for (name, harbour, rig) in [
            ("Swift", Harbour::Odesa, Rig::Sloop),
            ("Gull", Harbour::Kyiv, Rig::Ketch),
            ("Tern", Harbour::Bergen, Rig::Yawl),
        ] {
            create!(Boat {
                name,
                harbour,
                rig,
                calls: Json(vec![Harbour::Genoa]),
                rigs: Json(vec![Rig::Sloop]),
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

/// More than ten values get a search box over the native select, which stays in the form with
/// the value; ten or fewer stay a plain select unless the field asks for it.
#[tokio::test]
async fn a_select_of_many_values_searches_and_keeps_the_native_select() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    app.get("/admin/boats/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<select class=\"nv-control-input nv-control-select\" name=\"harbour\" id=\"nv-field-harbour\"",
            &format!(" data-select-search data-script=\"{SCRIPT}?id="),
            "data-no-results=\"No results\"",
            // Its box searches, and says so; the native select keeps its empty line.
            "data-placeholder=\"Search…\"",
            "<option value=\"odesa\" selected>Odesa</option>",
            "</select>",
        ])
        // The field asks for it: a select of three values with search.
        .assert_see_in_order(&[
            "name=\"rig\" id=\"nv-field-rig\"",
            " data-select-search ",
            "<option value=\"sloop\" selected data-color=\"success\">Sloop</option>",
        ]);
    Ok(())
}

/// The icons of the table's column of the same name come along in a template beside the
/// select, and its badge colours on the options.
#[tokio::test]
async fn values_bring_their_icons_and_colours_from_the_column() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    let page = app.get("/admin/boats/create").acting_as(&admin).await;
    page.assert_ok()
        .assert_see(
            "<template data-select-icons=\"nv-field-harbour\"><span data-value=\"odesa\"><svg class=\"nv-icon\"",
        )
        .assert_see("<option value=\"sloop\" data-color=\"success\">Sloop</option>")
        .assert_see("<option value=\"ketch\">Ketch</option>");
    // Only the values the column marks.
    assert!(!page.text().contains("<span data-value=\"kyiv\">"));
    Ok(())
}

/// An enum's values to tick are boxes up to seven; more are a select of several with search,
/// sent as the same list.
#[tokio::test]
async fn many_values_to_tick_are_a_select_of_several() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    app.get("/admin/boats/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "name=\"calls[]\" id=\"nv-field-calls\" multiple aria-label=\"Calls\"",
            " data-select-search ",
            "<option value=\"genoa\" selected>Genoa</option>",
        ])
        .assert_see("name=\"rigs[]\" id=\"nv-field-rigs-sloop\" value=\"sloop\" checked");
    app.post("/admin/boats/1")
        .acting_as(&admin)
        .form([
            ("name", "Swift"),
            ("harbour", "odesa"),
            ("rig", "sloop"),
            ("calls[]", "kyiv"),
            ("calls[]", "lisbon"),
        ])
        .await
        .assert_redirect();
    let boat = app.scope(async || Boat::find(1).await).await?.expect("the boat");
    assert_eq!(boat.calls.0, vec![Harbour::Kyiv, Harbour::Lisbon]);
    assert!(boat.rigs.0.is_empty());
    Ok(())
}

/// A filter of more than ten values is a select of several with search; like a range it
/// applies when the user is done, so its button is always there. One of few values stays
/// boxes to tick.
#[tokio::test]
async fn a_filter_of_many_values_is_a_select_of_several() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    let page = app
        .get("/admin/boats?harbour=kyiv&harbour=bergen")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("hx-trigger=\"submit\" data-filter-apply-on-leave>")
        .assert_see_in_order(&[
            "name=\"harbour\" id=\"nv-filter-harbour-select\" multiple aria-label=\"Harbour\"",
            &format!(" data-select-search data-script=\"{SCRIPT}?id="),
            "data-placeholder=\"Search…\"",
            "<option value=\"bergen\" selected>Bergen</option>",
            "<option value=\"kyiv\" selected>Kyiv</option>",
            "<option value=\"lisbon\">Lisbon</option>",
            "</select>",
            ">Apply<",
        ])
        .assert_see("type=\"checkbox\" name=\"rig\" id=\"nv-filter-rig-sloop\" value=\"sloop\"")
        .assert_see("Gull")
        .assert_see("Tern")
        .assert_dont_see("Swift");
    Ok(())
}

/// An enum's column without a badge shows each value in words, as its select does, with the
/// icon the column gives the value.
#[tokio::test]
async fn an_enum_column_shows_its_values_in_words() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    app.get("/admin/boats")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "data-col=\"harbour\"",
            "<span class=\"nv-cell-text-icon\"><svg",
            "<span class=\"nv-cell-text\">Odesa</span>",
        ])
        .assert_see("<span class=\"nv-cell-text\">Kyiv</span>")
        .assert_dont_see(">odesa<")
        .assert_dont_see(">kyiv<");
    Ok(())
}

/// A search finds an enum's values by the words they show in, in the panel's language or in
/// English, whatever their case; the stored value is what the database is asked for.
#[tokio::test]
async fn a_search_finds_an_enum_by_its_words() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    for term in ["odes", "ODESA"] {
        app.get(format!("/admin/boats?search={term}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("Swift")
            .assert_dont_see("Gull")
            .assert_dont_see("Tern");
    }
    // Words no value shows in find nothing in that column; other columns still search.
    app.get("/admin/boats?search=gul")
        .acting_as(&admin)
        .await
        .assert_see("Gull")
        .assert_dont_see("Swift");
    let picked = app
        .post("/admin/language")
        .acting_as(&admin)
        .from("/admin")
        .form([("lang", "uk")])
        .await;
    for (term, found, not) in [
        ("одес", "Swift", "Tern"),
        ("берг", "Tern", "Swift"),
        ("Kyi", "Gull", "Swift"),
    ] {
        app.get(format!("/admin/boats?search={}", urlencode(term)))
            .acting_as(&admin)
            .with_cookies_from(&picked)
            .await
            .assert_ok()
            .assert_see(found)
            .assert_dont_see(not);
    }
    Ok(())
}

/// `text` as a query string writes it.
fn urlencode(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// The library is loaded only where a page has such a select; the file is served.
#[tokio::test]
async fn the_library_loads_only_where_a_select_searches() -> laravel::Result<()> {
    let (app, admin) = boats_app().await?;
    for page in ["/admin", "/admin/products", "/admin/products/create"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see("tom-select")
            .assert_dont_see("data-select-search");
    }
    app.get("/vendor/navis/vendor/tom-select-2.7.0.min.js")
        .await
        .assert_ok()
        .assert_see("Tom Select v2.7.0");
    Ok(())
}
