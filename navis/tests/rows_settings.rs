//! What `rows(..)` takes beside the usual: another key, two input structs with rows a form may
//! leave out, the relation back named, a `destroy` of the rows' own resource with the parent it
//! deletes for, and who doesn't see the rows' records at all.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, CreateBuilder, HasMany, UpdateBuilder, create, model};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::{Form, PageContext, Parent, RecordContext, Resource, RowForm};
use support::{User, app, on_each_database};

#[model]
pub struct Trip {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub stops: HasMany<Stop>,
}

#[model]
pub struct Stop {
    pub id: i64,
    pub trip_id: i64,
    /// The trip it stood in at first.
    pub first_id: Option<i64>,
    pub town: String,
    pub closed: Option<String>,
    #[belongs_to]
    pub trip: BelongsTo<Trip>,
    #[belongs_to]
    pub first: BelongsTo<Option<Trip>>,
}

#[laravel::input(fills = Stop)]
pub struct TripStop {
    #[fill(skip)]
    pub stop: Option<i64>,
    #[validate(required, max_length(10))]
    pub town: String,
    pub first_id: Option<i64>,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct StoreTrip {
    pub name: String,
    #[fill(skip)]
    #[validate(max_items(2))]
    pub stops: Vec<TripStop>,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct UpdateTrip {
    pub name: String,
    #[fill(skip)]
    #[validate(max_items(9))]
    pub stops: Sometimes<Vec<TripStop>>,
}

pub struct Trips;

#[navis::resource(rows(stops(key = stop, by = Stop::trip)))]
impl Resource for Trips {
    type Model = Trip;

    fn form(form: Form<Trip>) -> Form<Trip> {
        form.section("The way")
            .field(Trip::stops)
            .row(|stop: RowForm<Stop, TripStop>| stop.field(Stop::town).placeholder("A town").field(Stop::first))
            .section("The rest")
            .field(Trip::name)
    }

    async fn store(_cx: PageContext<User>, input: &StoreTrip, create: CreateBuilder<Trip>) -> navis::Result<Trip> {
        create
            .set(Trip::name, format!("{}, {} stops", input.name, input.stops.len()))
            .await
    }

    async fn update(
        _cx: RecordContext<User, Trip>,
        input: &UpdateTrip,
        update: UpdateBuilder<'_, Trip>,
    ) -> navis::Result<()> {
        let stops = input.stops.present().map_or(0, Vec::len);
        update.set(Trip::name, format!("{}, {stops} stops", input.name)).await
    }
}

pub struct StopPolicy;

#[laravel::auth::policy]
impl StopPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn view(_user: &User, _stop: &Stop) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(_user: &User, _stop: &Stop) -> bool {
        true
    }
    pub fn delete(_user: &User, _stop: &Stop) -> bool {
        true
    }
}

pub struct Stops;

#[navis::resource(policy = StopPolicy, relations(trip, first))]
impl Resource for Stops {
    type Model = Stop;

    /// A stop in Odesa is only closed.
    async fn destroy(cx: RecordContext<User, Stop>, trip: Parent<Trip>, mut stop: Stop) -> navis::Result<()> {
        if stop.town == "Odesa" {
            let closed = format!("by {} on {}", cx.user().name, trip.name);
            return stop.update().closed(closed).await;
        }
        stop.delete().await
    }
}

async fn trips(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("trips", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("stops", |table| {
                        table.id();
                        table.big_integer("trip_id");
                        table.big_integer("first_id").nullable();
                        table.string("town");
                        table.string("closed").nullable();
                    })
                    .await
            })
            .await?;
            create!(Trip { name: "South" }).await?;
            for town in ["Odesa", "Izmail", "Reni"] {
                create!(Stop {
                    trip_id: 1,
                    town,
                    first_id: Some(7)
                })
                .await?;
            }
            User::create()
                .name("Clerk")
                .email("clerk@example.com")
                .password("password")
                .is_clerk(true)
                .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn stops(app: &Application, trip: i64) -> laravel::Result<Vec<String>> {
    let stops: Vec<Stop> = app
        .scope(async || {
            Stop::query()
                .filter(Stop::trip_id.eq(trip))
                .order_by(Stop::id)
                .get()
                .await
        })
        .await?;
    let said = |stop: &Stop| format!("{} {:?} {:?}", stop.town, stop.first_id, stop.closed);
    Ok(stops.iter().map(said).collect())
}

async fn name(app: &Application, trip: i64) -> laravel::Result<String> {
    Ok(app.scope(async || Trip::find_or_fail(trip).await).await?.name)
}

async fn each_form_saves_through_its_own_struct(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = trips(connection).await?;
    let page = app.get("/admin/trips/create").acting_as(&admin).await.text().to_owned();
    assert!(page.contains(r#"data-repeat-most="2""#) && page.contains(r#"placeholder="A town""#));
    let page = app.get("/admin/trips/1/edit").acting_as(&admin).await.text().to_owned();
    assert!(page.contains(r#"data-repeat-most="9""#) && page.contains(r#"name="stops[0][stop]" value="1""#));
    // No column keeps an order, so the rows don't move.
    assert!(!page.contains("data-repeat-up"));

    let send = |path: &str, form: &[(&str, &str)]| {
        let form: Vec<(String, String)> = form
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect();
        app.post(path)
            .header("hx-request", "true")
            .header("hx-target", "nv-page-form")
            .acting_as(&admin)
            .form(form)
    };
    let form = [
        ("name", "North"),
        ("stops[0][town]", "Kyiv"),
        ("stops[1][town]", "Chernihiv"),
    ];
    let answer = send("/admin/trips", &form).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(name(&app, 2).await?, "North, 2 stops");
    assert_eq!(stops(&app, 2).await?, ["Kyiv None None", "Chernihiv None None"]);

    // A field the row doesn't show keeps its value; the stops' own `destroy` closes Odesa.
    let form = [
        ("name", "South"),
        ("_shown[stops][]", "1"),
        ("_shown[stops][]", "2"),
        ("_shown[stops][]", "3"),
        ("stops[0][stop]", "3"),
        ("stops[0][town]", "Vylkove"),
    ];
    let answer = send("/admin/trips/1", &form).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(name(&app, 1).await?, "South, 1 stops");
    let closed = r#"Odesa Some(7) Some("by Casey on South, 1 stops")"#;
    let found = stops(&app, 1).await?;
    assert_eq!(found[1], "Vylkove Some(7) None");
    assert_eq!(found.len(), 2);
    assert!(found[0].starts_with(&closed[..22]), "{found:?}");
    // Left out, the rows stay, and the handler gets the record's own.
    let answer = send("/admin/trips/1", &[("name", "East")]).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(name(&app, 1).await?, "East, 2 stops");
    assert_eq!(stops(&app, 1).await?.len(), 2);
    Ok(())
}

async fn who_does_not_see_the_records_has_no_rows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = trips(connection).await?;
    for path in ["/admin/trips/1/edit", "/admin/trips/1"] {
        let page = app.get(path).acting_as(&clerk).await.text().to_owned();
        assert!(
            page.contains("The rest") && !page.contains("The way") && !page.contains("Odesa"),
            "{path}"
        );
    }
    let form = [
        ("name", "South"),
        ("_shown[stops][]", "1"),
        ("stops[0][stop]", "3"),
        ("stops[0][town]", "Vylkove"),
    ];
    let answer = app.post("/admin/trips/1").acting_as(&clerk).form(form).await;
    assert_eq!(answer.status(), 302);
    assert_eq!(
        stops(&app, 1).await?,
        ["Odesa Some(7) None", "Izmail Some(7) None", "Reni Some(7) None"]
    );
    Ok(())
}

on_each_database! {
    each_form_saves_through_its_own_struct => "navis_rows_settings",
    who_does_not_see_the_records_has_no_rows => "navis_rows_unseen",
}
