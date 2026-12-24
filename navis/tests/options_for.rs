//! Fields that offer what fits another field's value: the server checks what was chosen against
//! the other field as it was sent, a picker's search narrows by it, and the form drawn again
//! clears what no longer fits.
mod support;

use laravel::Enum;
use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, BelongsToMany, create, join_row, model};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::{Action, Actions, Done, Form, Place, RecordContext, Relations, Resource, Table};
use serde::{Deserialize, Serialize};
use support::{User, app, on_each_database};

#[model]
pub struct Country {
    pub id: i64,
    pub name: String,
    pub is_closed: bool,
    #[has_many]
    pub trips: laravel::model::HasMany<Trip>,
}

#[model]
pub struct Region {
    pub id: i64,
    pub country_id: i64,
    pub name: String,
}

#[model]
pub struct City {
    pub id: i64,
    pub region_id: i64,
    pub name: String,
}

#[join_row(table = "city_trip")]
pub struct Stop {}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Deck {
    Upper,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Cabin {
    Suite,
    Balcony,
    Bunk,
}

impl Deck {
    fn cabins(self) -> Vec<Cabin> {
        match self {
            Self::Upper => vec![Cabin::Balcony, Cabin::Suite],
            Self::Lower => vec![Cabin::Bunk],
        }
    }
}

#[model]
pub struct Trip {
    pub id: i64,
    pub title: String,
    pub is_abroad: bool,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
    pub city_id: Option<i64>,
    pub deck: Option<Deck>,
    pub cabin: Option<Cabin>,
    #[belongs_to]
    pub country: BelongsTo<Option<Country>>,
    #[belongs_to]
    pub region: BelongsTo<Option<Region>>,
    #[belongs_to]
    pub city: BelongsTo<Option<City>>,
    #[belongs_to_many]
    pub stops: BelongsToMany<City, Stop>,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct StoreTrip {
    #[validate(required)]
    pub title: String,
    pub is_abroad: bool,
    pub country_id: Sometimes<Option<i64>>,
    pub region_id: Sometimes<Option<i64>>,
    pub city_id: Sometimes<Option<i64>>,
    pub deck: Sometimes<Option<Deck>>,
    pub cabin: Sometimes<Option<Cabin>>,
    #[fill(skip)]
    pub stops: Vec<i64>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Rebook {
    pub deck: Option<Deck>,
    pub cabin: Option<Cabin>,
}

pub struct Trips;

#[navis::resource(input = StoreTrip, relations(country, region, city), sync(stops(join = Stop)))]
impl Resource for Trips {
    type Model = Trip;

    fn form(form: Form<Trip>) -> Form<Trip> {
        form.open_in(Place::Modal)
            .field(Trip::title)
            .field(Trip::is_abroad)
            .field(Trip::country)
            .visible_when(Trip::is_abroad, true)
            .field(Trip::region)
            .options(|regions: Builder<Region>| regions.filter(Region::name.ne("Retired")))
            .options_for(Trip::country, |regions, country: i64| {
                regions.filter(Region::country_id.eq(country))
            })
            .field(Trip::city)
            .options_for(Trip::region, |cities, region: i64| {
                cities.filter(City::region_id.eq(region))
            })
            .field(Trip::stops)
            .options_for(Trip::region, |cities, region: i64| {
                cities.filter(City::region_id.eq(region))
            })
            .field(Trip::deck)
            .field(Trip::cabin)
            .choices_for(Trip::deck, |deck: Deck| deck.cabins())
    }

    fn actions(actions: Actions<Trip>) -> Actions<Trip> {
        actions.row(
            Action::new("Rebook")
                .run(async |cx: RecordContext<User, Trip>, rebook: Rebook| {
                    cx.into_record().update().deck(rebook.deck).cabin(rebook.cabin).await?;
                    Ok(Done::notice("Rebooked"))
                })
                .form(|form| {
                    form.field(Rebook::deck)
                        .field(Rebook::cabin)
                        .choices_for(Rebook::deck, |deck: Deck| deck.cabins())
                }),
        )
    }
}

/// The same trips, whose country is chosen once and shown after that, in steps.
#[model(table = "trips")]
pub struct Journey {
    pub id: i64,
    pub title: String,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
    pub deck: Option<Deck>,
    pub cabin: Option<Cabin>,
    #[belongs_to]
    pub country: BelongsTo<Option<Country>>,
    #[belongs_to]
    pub region: BelongsTo<Option<Region>>,
}

#[laravel::input(fills = Journey)]
#[validate(anyone)]
pub struct StoreJourney {
    #[validate(required)]
    pub title: String,
    pub country_id: Sometimes<Option<i64>>,
    pub region_id: Option<i64>,
    pub deck: Option<Deck>,
    pub cabin: Option<Cabin>,
}

pub struct FixedTrips;

#[navis::resource(input = StoreJourney, relations(country, region))]
impl Resource for FixedTrips {
    type Model = Journey;
    const SLUG: Option<&'static str> = Some("fixed-trips");

    fn form(form: Form<Journey>) -> Form<Journey> {
        form.step("Where")
            .field(Journey::title)
            .field(Journey::country)
            .disabled_on_edit()
            .step("There")
            .field(Journey::region)
            .options_for(Journey::country, |regions, country: i64| {
                regions.filter(Region::country_id.eq(country))
            })
            .field(Journey::deck)
            .field(Journey::cabin)
            .choices_for(Journey::deck, |deck: Deck| deck.cabins())
            .radio()
    }
}

#[laravel::input(fills = Country)]
#[validate(anyone)]
pub struct StoreCountry {
    pub name: String,
}

pub struct Countries;

#[navis::resource(input = StoreCountry, relations(trips))]
impl Resource for Countries {
    type Model = Country;

    fn query(query: Builder<Country>, _user: &User) -> Builder<Country> {
        query.filter(Country::is_closed.eq(false))
    }

    fn relations(relations: Relations<Country>) -> Relations<Country> {
        relations.list(Country::trips)
    }
}

/// Admins see the regions; clerks don't.
pub struct RegionPolicy;

#[laravel::auth::policy]
impl RegionPolicy {
    pub fn view_any(user: &User) -> bool {
        !user.is_clerk
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _record: &Region) -> bool {
        true
    }
    pub fn update(_user: &User, _record: &Region) -> bool {
        true
    }
    pub fn delete(_user: &User, _record: &Region) -> bool {
        true
    }
}

pub struct Regions;

#[navis::resource(policy = RegionPolicy)]
impl Resource for Regions {
    type Model = Region;

    fn query(query: Builder<Region>, _user: &User) -> Builder<Region> {
        query.filter(Region::name.ne("Secret"))
    }

    fn table(table: Table<Region>) -> Table<Region> {
        table.column(Region::name).searchable()
    }
}

pub struct Cities;

#[navis::resource]
impl Resource for Cities {
    type Model = City;

    fn table(table: Table<City>) -> Table<City> {
        table.column(City::name).searchable()
    }
}

const SPAIN: &str = "1";
const ITALY: &str = "2";
const CLOSED: &str = "3";
const GALICIA: &str = "1";
const ASTURIAS: &str = "2";
const LIGURIA: &str = "3";
const SECRET: &str = "4";
const RETIRED: &str = "5";
const CLOSED_REGION: &str = "6";
const VIGO: &str = "1";
const GIJON: &str = "2";
const GENOA: &str = "3";

/// Spain (1: Galicia 1 with Vigo, Asturias 2 with Gijon), Italy (2: Liguria 3 with Genoa), each
/// with regions nobody is offered; a closed country (3); a trip to Vigo on the upper deck that
/// also stops there; a clerk; and `more` regions of Spain.
async fn atlas(connection: ConnectionConfig, more: i64) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("countries", |table| {
                        table.id();
                        table.string("name");
                        table.boolean("is_closed");
                    })
                    .await?;
                tx.schema()
                    .create("regions", |table| {
                        table.id();
                        table.big_integer("country_id");
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("cities", |table| {
                        table.id();
                        table.big_integer("region_id");
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("trips", |table| {
                        table.id();
                        table.string("title");
                        table.boolean("is_abroad");
                        table.big_integer("country_id").nullable();
                        table.big_integer("region_id").nullable();
                        table.big_integer("city_id").nullable();
                        table.string("deck").nullable();
                        table.string("cabin").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("city_trip", |table| {
                        table.big_integer("city_id");
                        table.big_integer("trip_id");
                    })
                    .await
            })
            .await?;
            for (name, is_closed) in [("Spain", false), ("Italy", false), ("Closed", true)] {
                create!(Country { name, is_closed }).await?;
            }
            for (country_id, name) in [
                (1, "Galicia"),
                (1, "Asturias"),
                (2, "Liguria"),
                (1, "Secret"),
                (1, "Retired"),
                (3, "Beyond"),
            ] {
                create!(Region { country_id, name }).await?;
            }
            for (region_id, name) in [(1, "Vigo"), (2, "Gijon"), (3, "Genoa")] {
                create!(City { region_id, name }).await?;
            }
            for number in 1..=more {
                create!(Region {
                    country_id: 1,
                    name: format!("Coast {number:02}")
                })
                .await?;
            }
            let trip = create!(Trip {
                title: "Summer",
                is_abroad: true,
                country_id: Some(1),
                region_id: Some(1),
                city_id: Some(1),
                deck: Some(Deck::Upper),
                cabin: Some(Cabin::Suite),
            })
            .await?;
            trip.stops().attach(1).await?;
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_admin: true,
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn trip(app: &Application, id: i64) -> laravel::Result<(Trip, Vec<i64>)> {
    app.scope(async || {
        let trip = Trip::find(id).await?.expect("the trip");
        let stops = trip.stops().get().await?.into_iter().map(|city| city.id).collect();
        Ok((trip, stops))
    })
    .await
}

/// A trip's form with `changes` in place of what the first trip holds.
fn filled<'a>(changes: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut form = vec![
        ("title", "Summer"),
        ("is_abroad", "1"),
        ("country_id", SPAIN),
        ("region_id", GALICIA),
        ("city_id", VIGO),
        ("stops[]", VIGO),
        ("deck", "upper"),
        ("cabin", "suite"),
    ];
    form.retain(|(name, _)| !changes.iter().any(|(changed, _)| changed == name));
    // "-" leaves a field out.
    form.extend(changes.iter().filter(|(_, value)| *value != "-"));
    form
}

/// The part of `html` that draws the field `name`, its place in the form included.
fn item<'a>(html: &'a str, name: &str) -> &'a str {
    let marks = [
        format!("id=\"nv-field-{name}\""),
        format!("id=\"nv-field-{name}-label\""),
    ];
    let at = marks
        .iter()
        .find_map(|mark| html.find(mark))
        .unwrap_or_else(|| panic!("no `{name}` in {html}"));
    let start = html[..at].rfind("<div class=\"nv-form-item\"").expect("its place");
    let end = html[at..]
        .find("<div class=\"nv-form-item\"")
        .map_or(html.len(), |end| at + end);
    &html[start..end]
}

async fn the_save_checks_what_was_sent(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    let save = async |changes: &[(&'static str, &'static str)]| {
        app.post("/admin/trips/1")
            .acting_as(&admin)
            .from("/admin/trips/1/edit")
            .form(filled(changes))
            .await
    };
    // Each of these fits another value of the field it waits for, or none the user may choose.
    for (changes, wrong) in [
        (vec![("region_id", LIGURIA)], vec!["region_id"]),
        (vec![("region_id", SECRET)], vec!["region_id"]),
        (vec![("region_id", RETIRED)], vec!["region_id"]),
        (vec![("city_id", GIJON)], vec!["city_id"]),
        (vec![("stops[]", GENOA)], vec!["stops"]),
        (vec![("cabin", "bunk")], vec!["cabin"]),
        (vec![("cabin", "-"), ("cabin[]", "bunk")], vec!["cabin"]),
        (vec![("deck", "lower")], vec!["cabin"]),
        // The other emptied: nothing fits.
        (vec![("country_id", "")], vec!["region_id"]),
        (vec![("deck", "")], vec!["cabin"]),
        // A country outside the user's scope is refused before the closure sees it.
        (
            vec![
                ("country_id", CLOSED),
                ("region_id", CLOSED_REGION),
                ("city_id", ""),
                ("stops[]", ""),
            ],
            vec!["country_id", "region_id"],
        ),
        // A country that isn't one key.
        (vec![("country_id", "1 or 1=1")], vec!["country_id"]),
        // What isn't sent stays as the record has it, and the new country doesn't fit it.
        (vec![("country_id", ITALY), ("region_id", "-")], vec!["region_id"]),
        (vec![("deck", "lower"), ("cabin", "-")], vec!["cabin"]),
        // The region left out, the record's own decides about the city.
        (vec![("region_id", "-"), ("city_id", GIJON)], vec!["city_id"]),
    ] {
        save(&changes).await.assert_redirect_back_with_errors(&wrong);
        let (kept, stops) = trip(&app, 1).await?;
        assert_eq!(
            (kept.country_id, kept.region_id, kept.city_id, kept.cabin, stops),
            (Some(1), Some(1), Some(1), Some(Cabin::Suite), vec![1]),
            "{changes:?}"
        );
    }
    // A whole other chain, and the link that fitted the region before goes.
    save(&[
        ("country_id", ITALY),
        ("region_id", LIGURIA),
        ("city_id", GENOA),
        ("stops[]", GENOA),
        ("deck", "lower"),
        ("cabin", "bunk"),
    ])
    .await
    .assert_redirect_to("/admin/trips");
    let (saved, stops) = trip(&app, 1).await?;
    assert_eq!(
        (saved.country_id, saved.region_id, saved.city_id, saved.cabin, stops),
        (Some(2), Some(3), Some(3), Some(Cabin::Bunk), vec![3])
    );

    // A new record, the same.
    app.post("/admin/trips")
        .acting_as(&admin)
        .from("/admin/trips/create")
        .form(filled(&[("region_id", LIGURIA), ("cabin", "bunk")]))
        .await
        .assert_redirect_back_with_errors(&["region_id", "cabin"]);
    app.post("/admin/trips")
        .acting_as(&admin)
        .form(filled(&[]))
        .await
        .assert_redirect_to("/admin/trips");
    assert_eq!(trip(&app, 2).await?.0.region_id, Some(1));
    Ok(())
}

async fn a_hidden_or_fixed_other_decides_too(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    // The country hides, so it holds nothing, whatever is sent for it.
    app.post("/admin/trips/1")
        .acting_as(&admin)
        .from("/admin/trips/1/edit")
        .form(filled(&[("is_abroad", "0")]))
        .await
        .assert_redirect_back_with_errors(&["region_id"]);
    // Shown and never sent: the record's country decides, not the one sent.
    let html = app
        .get("/admin/fixed-trips/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    let region = item(&html, "region_id");
    assert!(
        region.contains("<option value=\"1\" selected>Galicia</option>"),
        "{region}"
    );
    assert!(!region.contains("Liguria"), "{region}");
    // The form doesn't send it, so nothing follows it.
    assert!(!region.contains("data-options-for"), "{region}");
    let fixed = async |region: &'static str| {
        app.post("/admin/fixed-trips/1")
            .acting_as(&admin)
            .from("/admin/fixed-trips/1/edit")
            .form(filled(&[("country_id", ITALY), ("region_id", region)]))
            .await
    };
    fixed(LIGURIA).await.assert_redirect_back_with_errors(&["region_id"]);
    fixed(ASTURIAS).await.assert_redirect_to("/admin/fixed-trips");
    let (saved, _) = trip(&app, 1).await?;
    assert_eq!((saved.country_id, saved.region_id), (Some(1), Some(2)));
    Ok(())
}

async fn a_form_opens_with_what_fits(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    let html = app
        .get("/admin/trips/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    let region = item(&html, "region_id");
    assert!(
        region.contains("<option value=\"1\" selected>Galicia</option>"),
        "{region}"
    );
    assert!(region.contains(">Asturias</option>"), "{region}");
    for other in ["Liguria", "Secret", "Retired"] {
        assert!(!region.contains(other), "{other}: {region}");
    }
    assert!(
        region.contains(
            "data-options-of=\"region_id\" data-options-for=\"country_id\" data-options-given=\"1\" \
             data-options-url=\"/admin/trips/1/fields/region_id/_options\""
        ),
        "{region}"
    );
    // Without the script a button asks for them.
    assert!(
        region.contains("formaction=\"/admin/trips/1/fields/region_id/_options\""),
        "{region}"
    );
    assert!(item(&html, "city_id").contains("<option value=\"1\" selected>Vigo</option>"));
    assert!(!item(&html, "city_id").contains("Gijon"));
    let stops = item(&html, "stops");
    assert!(stops.contains("Vigo") && stops.contains(" checked"), "{stops}");
    assert!(!stops.contains("Gijon"), "{stops}");
    let cabin = item(&html, "cabin");
    assert!(
        cabin.contains("<option value=\"suite\" selected>Suite</option>"),
        "{cabin}"
    );
    // In the closure's order.
    assert!(
        cabin.find("Balcony") < cabin.find("Suite") && !cabin.contains("Bunk"),
        "{cabin}"
    );

    // What is stored and isn't offered any more: nothing is selected in its place.
    app.scope(async || {
        let mut trip = Trip::find(1).await?.expect("the trip");
        trip.update().cabin(Some(Cabin::Bunk)).await
    })
    .await?;
    let page = app.get("/admin/trips/1/edit").acting_as(&admin).await.text();
    let cabin = item(&page, "cabin");
    assert!(
        cabin.contains("<option value=\"\" selected") && !cabin.contains("Bunk"),
        "{cabin}"
    );

    // Nothing is chosen yet in a new one.
    let html = app
        .get("/admin/trips/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    assert!(item(&html, "region_id").contains("Choose the country first"));
    assert!(item(&html, "city_id").contains("Choose the region first"));
    assert!(item(&html, "stops").contains("Choose the region first"));
    assert!(item(&html, "cabin").contains("Choose the deck first"));
    for offered in ["Galicia", "Vigo", "Suite"] {
        assert!(!html.contains(offered), "{offered}");
    }
    // A new one in a country's list: the country is set.
    let html = app
        .get("/admin/trips/create?via=countries/1/trips")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    assert!(item(&html, "country_id").contains("Spain"));
    assert!(!item(&html, "region_id").contains("Liguria"));
    Ok(())
}

async fn the_script_gets_the_fields_that_changed(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    let ask = async |path: &'static str, changes: &[(&'static str, &'static str)]| {
        app.post(path)
            .acting_as(&admin)
            .header("HX-Request", "true")
            .form(filled(changes))
            .await
    };
    const REGIONS: &str = "/admin/trips/1/fields/region_id/_options";
    let html = ask(REGIONS, &[("country_id", ITALY)]).await.assert_ok().text();
    let region = item(&html, "region_id");
    assert!(region.contains("data-options-given=\"2\""), "{region}");
    assert!(
        region.contains(">Liguria</option>") && !region.contains("Galicia"),
        "{region}"
    );
    assert!(
        region.contains("data-options-cleared>Region: the earlier choice no longer fits and was cleared.</p>"),
        "{region}"
    );
    assert!(region.contains("<option value=\"\" selected"), "{region}");
    // The region cleared, the city after it waits; the deck's fields have nothing to do with it.
    let city = item(&html, "city_id");
    assert!(
        city.contains("Choose the region first") && !city.contains("Vigo"),
        "{city}"
    );
    assert!(city.contains("data-options-cleared"), "{city}");
    assert!(item(&html, "stops").contains("Choose the region first"));
    assert!(!html.contains("nv-field-cabin") && !html.contains("<form"), "{html}");

    // A value that still fits stays.
    let html = ask(REGIONS, &[("region_id", ASTURIAS)]).await.assert_ok().text();
    assert!(item(&html, "region_id").contains("<option value=\"2\" selected>Asturias</option>"));
    assert!(item(&html, "city_id").contains("Gijon"));
    // Emptied, or one the user may not choose, nothing is offered.
    for country in ["", "-", CLOSED, "nonsense"] {
        let html = ask(REGIONS, &[("country_id", country), ("region_id", CLOSED_REGION)])
            .await
            .assert_ok()
            .text();
        let region = item(&html, "region_id");
        assert!(region.contains("Choose the country first"), "{region}");
        assert!(!region.contains("Beyond") && !region.contains("Galicia"), "{region}");
    }
    // The country hidden by its condition holds nothing.
    let html = ask(REGIONS, &[("is_abroad", "0")]).await.assert_ok().text();
    assert!(item(&html, "region_id").contains("Choose the country first"));

    let html = ask("/admin/trips/fields/cabin/_options", &[("deck", "lower")])
        .await
        .assert_ok()
        .text();
    let cabin = item(&html, "cabin");
    assert!(cabin.contains(">Bunk</option>") && !cabin.contains("Suite"), "{cabin}");
    assert!(cabin.contains("data-options-cleared"), "{cabin}");
    // Nothing is chosen in its place: a browser shows the first option when none is selected.
    assert!(cabin.contains("<option value=\"\" selected"), "{cabin}");
    // Laid out as radio buttons, with "None" first.
    let html = ask("/admin/fixed-trips/fields/cabin/_options", &[("deck", "lower")])
        .await
        .assert_ok()
        .text();
    let cabin = item(&html, "cabin");
    assert!(
        cabin.find("None") < cabin.find("Bunk") && !cabin.contains("Suite"),
        "{cabin}"
    );

    // Only for a field that waits for another, of a form the user may save.
    ask("/admin/trips/fields/title/_options", &[]).await.assert_not_found();
    ask("/admin/trips/99/fields/region_id/_options", &[])
        .await
        .assert_forbidden();
    Ok(())
}

async fn an_action_s_form_offers_what_fits(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    let html = app
        .post("/admin/trips/actions/rebook")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .text();
    let cabin = item(&html, "cabin");
    // It starts with the record's values.
    assert!(
        cabin.contains("<option value=\"suite\" selected>Suite</option>"),
        "{cabin}"
    );
    assert!(!cabin.contains("Bunk"), "{cabin}");
    const OPTIONS: &str = "/admin/trips/actions/rebook/fields/cabin/_options";
    assert!(cabin.contains(&format!("data-options-url=\"{OPTIONS}\"")), "{cabin}");

    let sent = [
        ("records[]", "1"),
        ("_run", "1"),
        ("_confirmed", "1"),
        ("deck", "lower"),
        ("cabin", "suite"),
    ];
    let html = app
        .post(OPTIONS)
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form(sent)
        .await
        .assert_ok()
        .text();
    let cabin = item(&html, "cabin");
    assert!(
        cabin.contains("Bunk") && cabin.contains("data-options-cleared"),
        "{cabin}"
    );
    assert!(!html.contains("<form"), "{html}");
    // Without the script, the action's page with what was typed; it ran nothing.
    let html = app.post(OPTIONS).acting_as(&admin).form(sent).await.assert_ok().text();
    assert!(
        html.contains("<form") && item(&html, "cabin").contains("Bunk"),
        "{html}"
    );
    assert!(item(&html, "deck").contains("<option value=\"lower\" selected>"));
    assert_eq!(trip(&app, 1).await?.0.cabin, Some(Cabin::Suite));

    // Sent like that, it is refused at the field, whose options fit what was sent.
    let html = app
        .post("/admin/trips/actions/rebook")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-action-form")
        .form(sent)
        .await
        .assert_unprocessable()
        .text();
    let cabin = item(&html, "cabin");
    assert!(
        cabin.contains("Choose one of the offered values.") && cabin.contains("Bunk"),
        "{cabin}"
    );
    app.post("/admin/trips/actions/rebook")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_run", "1"), ("deck", "lower"), ("cabin", "bunk")])
        .await
        .assert_redirect();
    assert_eq!(trip(&app, 1).await?.0.cabin, Some(Cabin::Bunk));
    app.post("/admin/trips/actions/rebook/fields/deck/_options")
        .acting_as(&admin)
        .form(sent)
        .await
        .assert_not_found();
    Ok(())
}

async fn without_the_script_the_form_comes_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = atlas(connection, 0).await?;
    let sent = app
        .post("/admin/trips/1/fields/region_id/_options")
        .acting_as(&admin)
        .form(filled(&[("title", "Winter"), ("country_id", ITALY)]))
        .await;
    sent.assert_redirect_to("/admin/trips/1/edit");
    let html = app
        .get("/admin/trips/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_ok()
        .text();
    assert!(html.contains("value=\"Winter\""), "{html}");
    assert!(item(&html, "country_id").contains("<option value=\"2\" selected>Italy</option>"));
    let region = item(&html, "region_id");
    assert!(
        region.contains("Liguria") && region.contains("data-options-cleared"),
        "{region}"
    );
    assert_eq!(trip(&app, 1).await?.0.title, "Summer");
    Ok(())
}

async fn a_search_keeps_to_the_other_s_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = atlas(connection, 55).await?;
    let html = app
        .get("/admin/trips/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    let region = item(&html, "region_id");
    // Too many to list: the one picked, and an address that names the country.
    assert!(
        region.contains("data-pick-url=\"/admin/pick/trips/region_id?key=1&amp;_for%5Bcountry_id%5D=1\""),
        "{region}"
    );
    assert!(region.contains("Galicia") && !region.contains("Coast 01"), "{region}");
    // A city's address names the region and what the region waits for.
    let search = async |user: &User, path: &str| {
        app.get(path)
            .acting_as(user)
            .header("HX-Request", "true")
            .await
            .assert_ok()
            .text()
    };
    for (word, found) in [
        ("Galicia", true),
        ("Asturias", true),
        ("Liguria", false),
        ("Secret", false),
        ("Retired", false),
        ("Beyond", false),
    ] {
        let path = format!("/admin/pick/trips/region_id?search={word}&_for[country_id]=1");
        assert_eq!(search(&admin, &path).await.contains(word), found, "{word}");
    }
    let italy = search(&admin, "/admin/pick/trips/region_id?key=1&_for[country_id]=2").await;
    assert!(italy.contains("Liguria") && !italy.contains("Galicia"), "{italy}");
    // No value, one out of scope, one that isn't a key: nothing, in a new record's form.
    for query in ["", "_for[country_id]=", "_for[country_id]=3", "_for[country_id]=x"] {
        let found = search(&admin, &format!("/admin/pick/trips/region_id?{query}")).await;
        assert!(!found.contains("<option"), "{query}: {found}");
    }
    // The region must fit the country before it decides about the city.
    let city = "/admin/pick/trips/city_id?_for[region_id]";
    let fits = search(&admin, &format!("{city}=1&_for[country_id]=1")).await;
    assert!(fits.contains("Vigo") && !fits.contains("Gijon"), "{fits}");
    let off = search(&admin, &format!("{city}=1&_for[country_id]=2")).await;
    assert!(!off.contains("<option"), "{off}");
    app.get("/admin/pick/trips/region_id?_for[country_id]=1")
        .acting_as(&clerk)
        .await
        .assert_forbidden();

    // Without the script the page keeps the country through its search and pages, and so does
    // the draft's way there.
    let chose = app
        .post("/admin/trips/1/fields/region_id/pick")
        .acting_as(&admin)
        .form(filled(&[("country_id", ITALY)]))
        .await;
    let to = "/admin/pick/trips/region_id?key=1&back=%2Fadmin%2Ftrips%2F1%2Fedit&_for%5Bcountry_id%5D=2";
    chose.assert_redirect_to(to);
    app.get(to)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Liguria")
        .assert_dont_see("Coast 01")
        .assert_see("<input type=\"hidden\" name=\"_for[country_id]\" value=\"2\">");
    app.get("/admin/pick/trips/region_id?_for[country_id]=1")
        .acting_as(&admin)
        .await
        .assert_see("_for%5Bcountry_id%5D=1&amp;page=2");
    Ok(())
}

/// Who doesn't see the regions keeps the record's own, while the country stays.
async fn without_the_records_the_own_one_goes_with_the_other(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = atlas(connection, 0).await?;
    let html = app
        .get("/admin/trips/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .text();
    let region = item(&html, "region_id");
    assert!(
        region.contains("name=\"region_id\" value=\"1\"") && region.contains("data-options-for=\"country_id\""),
        "{region}"
    );
    let save = async |changes: &[(&'static str, &'static str)]| {
        app.post("/admin/trips/1")
            .acting_as(&clerk)
            .from("/admin/trips/1/edit")
            .form(filled(changes))
            .await
    };
    save(&[("title", "Autumn")]).await.assert_redirect_to("/admin/trips");
    save(&[("country_id", ITALY)])
        .await
        .assert_redirect_back_with_errors(&["region_id"]);
    let html = app
        .post("/admin/trips/1/fields/region_id/_options")
        .acting_as(&clerk)
        .header("HX-Request", "true")
        .form(filled(&[("country_id", ITALY)]))
        .await
        .assert_ok()
        .text();
    let region = item(&html, "region_id");
    assert!(
        region.contains("name=\"region_id\" value=\"\"") && !region.contains("Galicia"),
        "{region}"
    );
    save(&[
        ("country_id", ITALY),
        ("region_id", ""),
        ("city_id", ""),
        ("stops[]", ""),
    ])
    .await
    .assert_redirect_to("/admin/trips");
    assert_eq!(trip(&app, 1).await?.0.region_id, None);
    Ok(())
}

on_each_database! {
    the_save_checks_what_was_sent => "navis_options_for_save",
    a_hidden_or_fixed_other_decides_too => "navis_options_for_hidden",
    a_form_opens_with_what_fits => "navis_options_for_opens",
    the_script_gets_the_fields_that_changed => "navis_options_for_script",
    an_action_s_form_offers_what_fits => "navis_options_for_action",
    without_the_script_the_form_comes_back => "navis_options_for_plain",
    a_search_keeps_to_the_other_s_value => "navis_options_for_search",
    without_the_records_the_own_one_goes_with_the_other => "navis_options_for_unseen",
}
