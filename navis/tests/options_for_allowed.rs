//! A field that offers what fits another's value goes with it when `.allowed(..)` keeps the other
//! from a user: what it offers, or holds, would tell the value. No address of the panel says it, and
//! a save by that user keeps both as the record has them.
mod support;

use laravel::Enum;
use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, Form, PageContext, RecordContext, Resource, Table};
use serde::{Deserialize, Serialize};
use support::{User, app, on_each_database};

#[model]
pub struct Country {
    pub id: i64,
    pub name: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Gold,
    Tin,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Bonus {
    Yacht,
    Mug,
}

impl Grade {
    fn bonuses(self) -> [Bonus; 1] {
        match self {
            Self::Gold => [Bonus::Yacht],
            Self::Tin => [Bonus::Mug],
        }
    }
}

#[model]
pub struct Trip {
    pub id: i64,
    pub title: String,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
    pub city_id: Option<i64>,
    pub grade: Option<Grade>,
    pub bonus: Option<Bonus>,
    #[belongs_to]
    pub country: BelongsTo<Option<Country>>,
    #[belongs_to]
    pub region: BelongsTo<Option<Region>>,
    #[belongs_to]
    pub city: BelongsTo<Option<City>>,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct StoreTrip {
    #[validate(required)]
    pub title: String,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
    pub city_id: Option<i64>,
    pub grade: Option<Grade>,
    pub bonus: Option<Bonus>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Regrade {
    pub grade: Option<Grade>,
    pub bonus: Option<Bonus>,
}

fn admins(cx: &PageContext<User>) -> bool {
    !cx.user().is_clerk
}

pub struct Trips;

#[navis::resource(input = StoreTrip, relations(country, region, city))]
impl Resource for Trips {
    type Model = Trip;

    fn table(table: Table<Trip>) -> Table<Trip> {
        table.column(Trip::title)
    }

    fn form(form: Form<Trip>) -> Form<Trip> {
        form.field(Trip::title)
            .field(Trip::country)
            .allowed(admins)
            .field(Trip::region)
            .options_for(Trip::country, |regions, country: i64| {
                regions.filter(Region::country_id.eq(country))
            })
            // No rule of its own, nor has the one it waits for.
            .field(Trip::city)
            .options_for(Trip::region, |cities, region: i64| {
                cities.filter(City::region_id.eq(region))
            })
            .field(Trip::grade)
            .allowed(admins)
            .field(Trip::bonus)
            .choices_for(Trip::grade, |grade: Grade| grade.bonuses())
    }

    fn actions(actions: Actions<Trip>) -> Actions<Trip> {
        actions.row(
            Action::new("Regrade")
                .run(async |cx: RecordContext<User, Trip>, regrade: Regrade| {
                    cx.into_record()
                        .update()
                        .grade(regrade.grade)
                        .bonus(regrade.bonus)
                        .await?;
                    Ok(Done::notice("Regraded"))
                })
                .form(|form| {
                    form.field(Regrade::grade)
                        .field(Regrade::bonus)
                        .choices_for(Regrade::grade, |grade: Grade| grade.bonuses())
                }),
        )
    }
}

/// The same trips, whose table keeps the country and whose page is the form.
#[model(table = "trips")]
pub struct Past {
    pub id: i64,
    pub title: String,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
    #[belongs_to]
    pub country: BelongsTo<Option<Country>>,
    #[belongs_to]
    pub region: BelongsTo<Option<Region>>,
}

#[laravel::input(fills = Past)]
#[validate(anyone)]
pub struct StorePast {
    pub title: String,
    pub country_id: Option<i64>,
    pub region_id: Option<i64>,
}

pub struct PastTrips;

#[navis::resource(input = StorePast, relations(country, region))]
impl Resource for PastTrips {
    type Model = Past;
    const SLUG: Option<&'static str> = Some("past-trips");

    fn table(table: Table<Past>) -> Table<Past> {
        table
            .column(Past::title)
            .column(Past::country)
            .show(Country::name)
            .allowed(admins)
    }

    fn view(view: navis::RecordView<Past>) -> navis::RecordView<Past> {
        view.style(navis::ViewStyle::DisabledForm)
    }

    fn form(form: Form<Past>) -> Form<Past> {
        form.field(Past::title)
            .field(Past::country)
            .field(Past::region)
            .options_for(Past::country, |regions, country: i64| {
                regions.filter(Region::country_id.eq(country))
            })
    }
}

pub struct Countries;

#[navis::resource]
impl Resource for Countries {
    type Model = Country;
}

pub struct Regions;

#[navis::resource]
impl Resource for Regions {
    type Model = Region;
}

pub struct Cities;

#[navis::resource]
impl Resource for Cities {
    type Model = City;
}

/// What a page must not say to a user the country and the grade are kept from.
const TOLD: [&str; 10] = [
    "Spain",
    "Italy",
    "Galicia",
    "Liguria",
    "Vigo",
    "region_id",
    "country_id",
    "city_id",
    "Gold",
    "Yacht",
];

/// A trip to Vigo (1) of the grade gold, and one (2) whose region isn't its country's and whose
/// bonus isn't its grade's; an admin and a clerk.
async fn atlas(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                for (name, parent) in [
                    ("countries", None),
                    ("regions", Some("country_id")),
                    ("cities", Some("region_id")),
                ] {
                    tx.schema()
                        .create(name, |table| {
                            table.id();
                            if let Some(parent) = parent {
                                table.big_integer(parent);
                            }
                            table.string("name");
                        })
                        .await?;
                }
                tx.schema()
                    .create("trips", |table| {
                        table.id();
                        table.string("title");
                        for key in ["country_id", "region_id", "city_id"] {
                            table.big_integer(key).nullable();
                        }
                        table.string("grade").nullable();
                        table.string("bonus").nullable();
                    })
                    .await
            })
            .await?;
            for name in ["Spain", "Italy"] {
                create!(Country { name }).await?;
            }
            for (country_id, name) in [(1, "Galicia"), (2, "Liguria")] {
                create!(Region { country_id, name }).await?;
            }
            for (region_id, name) in [(1, "Vigo"), (2, "Genoa")] {
                create!(City { region_id, name }).await?;
            }
            for (region, bonus) in [(1, Bonus::Yacht), (2, Bonus::Mug)] {
                create!(Trip {
                    title: "Summer",
                    country_id: Some(1),
                    region_id: Some(region),
                    city_id: Some(1),
                    grade: Some(Grade::Gold),
                    bonus: Some(bonus),
                })
                .await?;
            }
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

fn says_nothing(page: &str, html: &str) {
    for told in TOLD {
        assert!(!html.contains(told), "{page} says {told}: {html}");
    }
}

async fn trip(app: &Application, id: i64) -> laravel::Result<Trip> {
    Ok(app.scope(async || Trip::find(id).await).await?.expect("the trip"))
}

async fn the_fields_that_wait_go_with_the_other(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = atlas(connection).await?;
    for page in ["/admin/trips/1/edit", "/admin/trips/1"] {
        let html = app.get(page).acting_as(&admin).await.assert_ok().text();
        assert!(html.contains("Galicia") && html.contains("Yacht"), "{page}: {html}");
        says_nothing(page, &app.get(page).acting_as(&clerk).await.assert_ok().text());
    }
    let page = "/admin/trips/create";
    says_nothing(page, &app.get(page).acting_as(&clerk).await.assert_ok().text());
    // Kept by the table only: the page laid out as the form goes without both.
    let page = "/admin/past-trips/1";
    let html = app.get(page).acting_as(&admin).await.assert_ok().text();
    assert!(html.contains("Galicia"), "{html}");
    says_nothing(page, &app.get(page).acting_as(&clerk).await.assert_ok().text());
    Ok(())
}

async fn no_address_answers_for_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = atlas(connection).await?;
    let sent = [
        ("title", "Summer"),
        ("country_id", "1"),
        ("region_id", "1"),
        ("city_id", "1"),
        ("grade", "gold"),
        ("bonus", "yacht"),
    ];
    for record in ["", "/1"] {
        for field in ["region_id", "city_id", "bonus"] {
            let path = format!("/admin/trips{record}/fields/{field}/_options");
            for script in ["true", "false"] {
                let ask = async |user: &User| {
                    app.post(&path)
                        .acting_as(user)
                        .header("HX-Request", script)
                        .form(sent)
                        .await
                };
                ask(&clerk).await.assert_not_found();
                let status = ask(&admin).await.status();
                assert!(status.is_success() || status.is_redirection(), "{path}: {status}");
            }
        }
        for field in ["region_id", "city_id"] {
            app.post(format!("/admin/trips{record}/fields/{field}/pick"))
                .acting_as(&clerk)
                .form(sent)
                .await
                .assert_not_found();
        }
    }
    for query in [
        "key=1",
        "_for[country_id]=1",
        "key=1&_for[country_id]=1&_for[region_id]=1",
    ] {
        for field in ["region_id", "city_id"] {
            let path = format!("/admin/pick/trips/{field}?{query}");
            app.get(&path).acting_as(&clerk).await.assert_not_found();
            app.get(&path).acting_as(&admin).await.assert_ok();
        }
    }
    Ok(())
}

async fn a_save_keeps_what_the_record_has(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = atlas(connection).await?;
    let save = async |user: &User, path: &'static str, title: &'static str| {
        app.post(path)
            .acting_as(user)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-page-form")
            .form([
                ("title", title),
                ("country_id", "2"),
                ("region_id", "1"),
                ("city_id", "2"),
                ("grade", "tin"),
                ("bonus", "yacht"),
            ])
            .await
    };
    // Who sees them is told that they don't fit.
    save(&admin, "/admin/trips/1", "Winter").await.assert_unprocessable();
    // Who doesn't saves the rest, also where the record's own don't fit.
    for (path, id, region, bonus) in [
        ("/admin/trips/1", 1, 1, Bonus::Yacht),
        ("/admin/trips/2", 2, 2, Bonus::Mug),
    ] {
        save(&clerk, path, "Winter").await.assert_ok();
        let saved = trip(&app, id).await?;
        assert_eq!(saved.title, "Winter");
        assert_eq!(
            (saved.country_id, saved.region_id, saved.city_id),
            (Some(1), Some(region), Some(1))
        );
        assert_eq!((saved.grade, saved.bonus), (Some(Grade::Gold), Some(bonus)));
    }
    // Something else wrong: the form that comes back says nothing of them either.
    let html = save(&clerk, "/admin/trips/1", "").await.assert_unprocessable().text();
    says_nothing("the form sent back", &html);
    // A new record is saved without them.
    save(&clerk, "/admin/trips", "Spring").await.assert_ok();
    let created = trip(&app, 3).await?;
    assert_eq!(
        (created.country_id, created.region_id, created.grade, created.bonus),
        (None, None, None, None)
    );
    Ok(())
}

/// An action's form asks of its own input, so it has the fields, but starts them empty: the one that
/// waits for a value kept from the user too.
async fn an_action_s_form_starts_without_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = atlas(connection).await?;
    let open = async |user: &User| {
        app.post("/admin/trips/actions/regrade")
            .acting_as(user)
            .header("HX-Request", "true")
            .form([("records[]", "1")])
            .await
            .assert_ok()
            .text()
    };
    let html = open(&admin).await;
    assert!(
        html.contains("<option value=\"yacht\" selected>Yacht</option>"),
        "{html}"
    );
    let html = open(&clerk).await;
    assert!(html.contains("Choose the grade first"), "{html}");
    assert!(
        !html.to_lowercase().contains("yacht") && !html.contains("value=\"gold\" selected"),
        "{html}"
    );
    // A grade chosen there offers its bonuses, and none is picked: not the record's own.
    for script in ["true", "false"] {
        let html = app
            .post("/admin/trips/actions/regrade/fields/bonus/_options")
            .acting_as(&clerk)
            .header("HX-Request", script)
            .form([("records[]", "1"), ("grade", "gold")])
            .await
            .assert_ok()
            .text();
        assert!(html.contains("<option value=\"yacht\">Yacht</option>"), "{html}");
    }
    Ok(())
}

on_each_database! {
    the_fields_that_wait_go_with_the_other => "navis_options_allowed_gone",
    no_address_answers_for_them => "navis_options_allowed_addresses",
    a_save_keeps_what_the_record_has => "navis_options_allowed_save",
    an_action_s_form_starts_without_them => "navis_options_allowed_action",
}
