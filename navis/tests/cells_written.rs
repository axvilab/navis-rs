//! What a save of one cell writes: its own column, whatever the types of the others and whatever the
//! input struct makes of them, for every kind of key and two users at once.

mod support;

use std::net::IpAddr;

use laravel::config::database::ConnectionConfig;
use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::hash::{Password, PasswordHash};
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, BelongsToMany, Model, UpdateBuilder, create, join_row, model};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::{Ulid, Uuid};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::validation::Sometimes;
use navis::{Currency, Form, RecordContext, Resource, Table};
use serde::{Deserialize, Serialize};
use support::{QueryLog, User, app, on_each_database};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rig {
    Sloop,
    TallShip,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Newtype)]
pub struct Cents(i64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Newtype)]
pub struct Code(String);

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct Size {
    pub length: f64,
    pub beam: Option<f32>,
    pub measured_at: Timestamp,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct Part {
    #[validate(required)]
    pub name: String,
    pub quantity: i64,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Embed)]
pub struct Toll {
    pub amount: i64,
    pub currency: String,
}

#[model(table = "specimens")]
pub struct Specimen {
    pub id: i64,
    pub title: String,
    pub text: String,
    pub empty_text: Option<String>,
    pub no_text: Option<String>,
    pub small: i16,
    pub int: i32,
    pub no_int: Option<i32>,
    pub big: i64,
    pub unsigned: u64,
    pub real: f32,
    pub double: f64,
    pub flag: bool,
    pub maybe_flag: Option<bool>,
    pub rig: Rig,
    pub maybe_rig: Option<Rig>,
    pub no_rig: Option<Rig>,
    pub price: Decimal,
    pub maybe_price: Option<Decimal>,
    pub cents: i64,
    pub day: Date,
    pub no_day: Option<Date>,
    pub moment: Timestamp,
    pub maybe_moment: Option<Timestamp>,
    pub local: DateTime,
    pub clock: Time,
    pub size: Size,
    pub maybe_size: Option<Size>,
    pub anything: serde_json::Value,
    pub tags: Json<Vec<String>>,
    pub parts: Json<Vec<Part>>,
    pub no_parts: Option<Json<Vec<Part>>>,
    pub uuid: Uuid,
    pub ulid: Ulid,
    pub ip: IpAddr,
    #[serde(skip)]
    pub secret: Encrypted<String>,
    #[serde(skip)]
    pub maybe_secret: Option<Encrypted<String>>,
    pub toll_cents: Cents,
    pub code: Code,
    #[serde(skip)]
    pub internal: String,
    pub path: Option<String>,
    #[embed]
    pub toll: Toll,
    pub lowered: String,
    pub not_in_the_form: i64,
    pub updated_at: Option<Timestamp>,
}

#[laravel::input(fills = Specimen)]
#[validate(anyone)]
pub struct StoreSpecimen {
    #[validate(required)]
    pub title: String,
    pub text: String,
    pub empty_text: Option<String>,
    pub no_text: Option<String>,
    pub small: i16,
    pub int: i32,
    pub no_int: Option<i32>,
    pub big: i64,
    pub unsigned: u64,
    pub real: f32,
    pub double: f64,
    pub flag: bool,
    pub maybe_flag: Option<bool>,
    pub rig: Rig,
    pub maybe_rig: Option<Rig>,
    pub no_rig: Option<Rig>,
    pub price: Decimal,
    pub maybe_price: Option<Decimal>,
    pub cents: i64,
    pub day: Date,
    pub no_day: Option<Date>,
    pub moment: Timestamp,
    pub maybe_moment: Option<Timestamp>,
    pub local: DateTime,
    pub clock: Time,
    pub size: Size,
    pub maybe_size: Option<Size>,
    pub anything: serde_json::Value,
    #[fill(skip)]
    pub tags: Vec<String>,
    #[fill(skip)]
    pub parts: Vec<Part>,
    #[fill(skip)]
    pub no_parts: Option<Vec<Part>>,
    pub uuid: Uuid,
    pub ulid: Ulid,
    pub ip: IpAddr,
    pub secret: String,
    pub maybe_secret: Option<String>,
    pub toll_cents: Cents,
    pub code: Code,
    pub internal: String,
    pub path: Option<String>,
    pub toll: Toll,
    #[transform(lowercase)]
    pub lowered: String,
}

pub struct Specimens;

#[navis::resource(input = StoreSpecimen, json(tags, parts, no_parts))]
impl Resource for Specimens {
    type Model = Specimen;

    fn table(table: Table<Specimen>) -> Table<Specimen> {
        table
            .column(Specimen::title)
            .editable()
            .column(Specimen::text)
            .editable()
            .column(Specimen::empty_text)
            .editable()
            .column(Specimen::small)
            .editable()
            .column(Specimen::big)
            .editable()
            .column(Specimen::double)
            .editable()
            .column(Specimen::flag)
            .editable()
            .column(Specimen::maybe_flag)
            .editable()
            .column(Specimen::rig)
            .editable()
            .column(Specimen::maybe_rig)
            .editable()
            .column(Specimen::price)
            .editable()
            .column(Specimen::cents)
            .editable()
            .column(Specimen::toll_cents)
            .editable()
            .column(Specimen::code)
            .editable()
            .column(Specimen::lowered)
            .editable()
    }

    fn form(form: Form<Specimen>) -> Form<Specimen> {
        form.field(Specimen::cents).money_minor(Currency::USD)
    }
}

/// Every column of `record`, the encrypted ones decrypted too.
fn columns<M: Model>(record: &M) -> Vec<(&'static str, String)> {
    M::META
        .columns
        .iter()
        .map(|column| (column.name, format!("{:?}", (column.value)(record))))
        .collect()
}

/// What differs between the two, but `updated_at`.
fn changed<M: Model>(before: &M, after: &M) -> Vec<&'static str> {
    columns(before)
        .into_iter()
        .zip(columns(after))
        .filter(|(before, after)| before != after && before.0 != "updated_at")
        .map(|(before, _)| before.0)
        .collect()
}

/// The columns the one `UPDATE` of `table` sets.
fn set(queries: &[String], table: &str) -> Vec<String> {
    let updates: Vec<&String> = queries
        .iter()
        .filter(|sql| sql.starts_with("UPDATE") || sql.starts_with("update"))
        .filter(|sql| sql.contains(table))
        .collect();
    let [update] = updates.as_slice() else {
        return updates.iter().map(|sql| (*sql).clone()).collect();
    };
    let lower = update.to_lowercase();
    let (from, to) = (lower.find(" set ").unwrap() + 5, lower.find(" where ").unwrap());
    update[from..to]
        .split(", ")
        .map(|part| part.split(" = ").next().unwrap().trim_matches(['"', '`']).to_owned())
        .collect()
}

async fn specimen(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("specimens", |table| {
                    table.id();
                    table.string("title");
                    table.text("text");
                    table.string("empty_text").nullable();
                    table.string("no_text").nullable();
                    table.small_integer("small");
                    table.integer("int");
                    table.integer("no_int").nullable();
                    table.big_integer("big");
                    table.big_integer("unsigned");
                    table.float("real").precision(24);
                    table.double("double");
                    table.boolean("flag");
                    table.boolean("maybe_flag").nullable();
                    table.string("rig");
                    table.string("maybe_rig").nullable();
                    table.string("no_rig").nullable();
                    table.decimal("price", 20, 4);
                    table.decimal("maybe_price", 20, 4).nullable();
                    table.big_integer("cents");
                    table.date("day");
                    table.date("no_day").nullable();
                    table.timestamp("moment");
                    table.timestamp("maybe_moment").nullable();
                    table.date_time("local");
                    table.time("clock");
                    table.json("size");
                    table.json("maybe_size").nullable();
                    table.json("anything");
                    table.json("tags");
                    table.json("parts");
                    table.json("no_parts").nullable();
                    table.uuid("uuid");
                    table.ulid("ulid");
                    table.ip_address("ip");
                    table.text("secret");
                    table.text("maybe_secret").nullable();
                    table.big_integer("toll_cents");
                    table.string("code");
                    table.string("internal");
                    table.string("path").nullable();
                    table.big_integer("toll_amount");
                    table.string("toll_currency");
                    table.string("lowered");
                    table.big_integer("not_in_the_form");
                    table.timestamp("updated_at").nullable();
                })
                .await
        })
        .await?;
        let moment: Timestamp = "2026-12-15T08:09:10.123456Z".parse()?;
        let size = Size {
            length: 0.1 + 0.2,
            beam: Some(0.1),
            measured_at: moment,
        };
        create!(Specimen {
            title: "One",
            text: "  two spaces\r\nand a line \n",
            empty_text: Some(String::new()),
            small: i16::MIN,
            int: i32::MAX,
            big: i64::MAX,
            unsigned: 9_007_199_254_740_993_u64,
            real: 0.1_f32,
            double: 0.1 + 0.2,
            flag: true,
            maybe_flag: Some(false),
            rig: Rig::TallShip,
            maybe_rig: Some(Rig::Sloop),
            price: "1234567890123456.7800".parse::<Decimal>()?,
            maybe_price: Some("0.1000".parse::<Decimal>()?),
            cents: 1_999_i64,
            day: "2026-02-28".parse::<Date>()?,
            moment: moment,
            maybe_moment: Some(moment),
            local: "2026-12-15T08:09:10.000001".parse::<DateTime>()?,
            clock: "23:59:59.999999".parse::<Time>()?,
            size: size.clone(),
            maybe_size: Some(size),
            anything: serde_json::json!({ "a": [1, null, " x "], "n": 1e-7, "big": u64::MAX, "": "" }),
            tags: Json(vec![" a ".to_owned(), String::new()]),
            parts: Json(vec![Part {
                name: "Shackle".to_owned(),
                quantity: 2
            }]),
            uuid: "0198f2b5-1c1e-7d3a-9f51-1a2b3c4d5e6f".parse::<Uuid>().unwrap(),
            ulid: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse::<Ulid>().unwrap(),
            ip: "2001:db8::1".parse::<IpAddr>().unwrap(),
            secret: "s3cret ",
            maybe_secret: Some("other"),
            toll_cents: Cents(5),
            code: Code(" AB ".to_owned()),
            internal: "kept",
            path: Some("specimens/a b.jpg".to_owned()),
            toll: (Toll {
                amount: 7,
                currency: "EUR".to_owned()
            }),
            lowered: "MiXed",
            not_in_the_form: 42_i64,
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

async fn a_cell_writes_its_column_alone(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = specimen(connection).await?;
    let log = QueryLog::listen(&app).await;
    let read = async || app.scope(async || Specimen::query().first_or_fail().await).await;
    for (column, value, stored) in [
        ("title", "Two", "Two"),
        ("text", "plain", "plain"),
        ("empty_text", "", "None"),
        ("small", "7", "7"),
        ("big", "8", "8"),
        ("double", "0.5", "0.5"),
        ("flag", "0", "false"),
        ("maybe_flag", "1", "true"),
        ("rig", "sloop", "sloop"),
        ("maybe_rig", "", "None"),
        ("price", "10.50", "105"),
        ("cents", "12,34", "1234"),
        ("toll_cents", "9", "9"),
        ("code", "CD", "CD"),
        ("lowered", "UP", "up"),
    ] {
        let before = read().await?;
        let request = app
            .post(format!("/admin/specimens/1/_cells/{column}"))
            .acting_as(&admin)
            .header("hx-request", "true")
            .form([("value", value)]);
        let (answer, queries) = log.count(request).await;
        assert_eq!(answer.status(), 204, "{column}: {}", answer.text());
        assert_eq!(set(&queries, "specimens"), [column, "updated_at"], "{column}");
        let after = read().await?;
        assert_eq!(changed(&before, &after), [column]);
        let now = columns(&after).into_iter().find(|(name, _)| *name == column).unwrap().1;
        assert!(now.contains(stored), "{column}: {now}");
    }
    Ok(())
}

#[model]
pub struct Trip {
    pub id: i64,
    pub title: String,
    pub code: String,
    pub seats: i64,
    pub status: String,
    pub reason: Option<String>,
    pub locked: String,
    pub born: String,
    pub summary: Option<String>,
    pub skipper_id: i64,
    pub photo: Option<String>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[belongs_to(foreign_key = "skipper_id")]
    pub skipper: BelongsTo<User>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag, TagTrip>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[join_row]
pub struct TagTrip {
    #[default]
    pub pinned: bool,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct StoreTrip {
    #[validate(required, max_length(10))]
    pub title: String,
    #[validate(required, unique(Trip::code, ignore = route("key")))]
    pub code: String,
    pub seats: i64,
    pub status: String,
    #[validate(max_length(20))]
    pub reason: Option<String>,
    pub locked: Sometimes<String>,
    pub born: Sometimes<String>,
    pub summary: Option<String>,
    #[validate(exists(User::id))]
    pub skipper_id: i64,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
    pub password: Sometimes<Password>,
    #[fill(skip)]
    #[validate(required)]
    pub tags: Vec<i64>,
    /// No column: the resource's `edit` gives it.
    #[fill(skip)]
    #[validate(required)]
    pub note: String,
}

pub struct Trips;

#[navis::resource(input = StoreTrip, files(photo), relations(skipper), sync(tags(join = TagTrip)))]
impl Resource for Trips {
    type Model = Trip;

    fn table(table: Table<Trip>) -> Table<Trip> {
        table
            .column(Trip::title)
            .editable()
            .column(Trip::code)
            .editable()
            .column(Trip::seats)
            .editable()
            .column(Trip::status)
            .editable()
            .column(Trip::reason)
            .editable()
            .column(Trip::locked)
    }

    fn form(form: Form<Trip>) -> Form<Trip> {
        form.field(Trip::reason)
            .visible_when(Trip::status, "cancelled".to_owned())
            .field(Trip::locked)
            .disabled()
            .field(Trip::born)
            .only_on_create()
    }

    async fn edit(_cx: RecordContext<User, Trip>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "summary": "A template", "note": "from edit" }))
    }

    async fn update(
        cx: RecordContext<User, Trip>,
        input: &StoreTrip,
        update: UpdateBuilder<'_, Trip>,
    ) -> navis::Result<()> {
        assert_eq!(input.note, "from edit");
        if input.title == "racing" {
            // Somebody else saves another cell between this request's read and its write.
            Trip::query()
                .filter(Trip::id.eq(cx.record().id))
                .update()
                .seats(99)
                .await?;
        }
        update.await
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

pub struct Tags;

#[navis::resource]
impl Resource for Tags {
    type Model = Tag;
}

async fn trips(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("trips", |table| {
                    table.id();
                    table.string("title");
                    table.string("code");
                    table.big_integer("seats");
                    table.string("status");
                    table.string("reason").nullable();
                    table.string("locked");
                    table.string("born");
                    table.string("summary").nullable();
                    table.big_integer("skipper_id");
                    table.string("photo").nullable();
                    table.string("password");
                })
                .await?;
            tx.schema()
                .create("tags", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("tag_trip", |table| {
                    table.big_integer("tag_id");
                    table.big_integer("trip_id");
                    table.boolean("pinned").default(false);
                })
                .await
        })
        .await?;
        for (title, code) in [("One", "A"), ("A title much too long", "B")] {
            let trip = create!(Trip {
                title: title,
                code: code,
                seats: 3,
                status: "planned",
                reason: Some("an old reason"),
                locked: "locked",
                born: "born",
                skipper_id: admin.id,
                photo: Some("trips/a.jpg"),
                password: "open-sesame",
            })
            .await?;
            let tag = create!(Tag { name: title }).await?;
            trip.tags().attach(&tag).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

async fn what_a_form_does_not_send_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = trips(connection).await?;
    let log = QueryLog::listen(&app).await;
    let read = async || app.scope(async || Trip::query().find_or_fail(1_i64).await).await;
    let send = async |path: &str, value: &str| {
        let request = app
            .post(path)
            .acting_as(&admin)
            .header("hx-request", "true")
            .form([("value", value)]);
        log.count(request).await
    };

    let before = read().await?;
    let (answer, queries) = send("/admin/trips/1/_cells/title", "Two").await;
    assert_eq!(answer.status(), 204, "{}", answer.text());
    assert_eq!(set(&queries, "trips"), ["title"]);
    assert!(
        !queries
            .iter()
            .any(|sql| sql.contains("tag_trip") && !sql.to_lowercase().starts_with("select"))
    );
    assert_eq!(changed(&before, &read().await?), ["title"]);

    // The code is this record's own, so `unique` lets it be; another's is refused.
    let (answer, queries) = send("/admin/trips/1/_cells/seats", "4").await;
    assert_eq!(
        (answer.status().as_u16(), set(&queries, "trips")),
        (204, vec!["seats".to_owned()])
    );
    let (answer, _) = send("/admin/trips/1/_cells/code", "B").await;
    assert_eq!(answer.status(), 422);
    assert!(answer.text().contains("has already been taken"), "{}", answer.text());

    // Two people, two cells of one record.
    let before = read().await?;
    let (answer, _) = send("/admin/trips/1/_cells/title", "racing").await;
    assert_eq!(answer.status(), 204, "{}", answer.text());
    let after = read().await?;
    assert_eq!((after.title.as_str(), after.seats), ("racing", 99));
    assert_eq!(changed(&before, &after), ["title", "seats"]);

    assert_eq!(send("/admin/trips/1/_cells/title", "Three").await.0.status(), 204);

    // A field the change shows or hides keeps its value: nobody saw it go.
    for status in ["cancelled", "planned"] {
        let (answer, queries) = send("/admin/trips/1/_cells/status", status).await;
        assert_eq!(answer.status(), 204, "{}", answer.text());
        assert_eq!(set(&queries, "trips"), ["status"]);
    }
    assert_eq!(read().await?.reason.as_deref(), Some("an old reason"));
    // While the form hides it, its cell takes nothing.
    assert_eq!(send("/admin/trips/1/_cells/reason", "x").await.0.status(), 403);

    // A column that isn't edited in its cell, a field the table doesn't show, and none at all.
    for field in ["locked", "born", "password", "nothing"] {
        let (answer, _) = send(&format!("/admin/trips/1/_cells/{field}"), "x").await;
        assert_eq!(answer.status(), 404, "{field}");
    }
    assert_eq!(send("/admin/trips/9/_cells/title", "x").await.0.status(), 404);

    // A rule another field breaks names that field.
    let before = app.scope(async || Trip::query().find_or_fail(2_i64).await).await?;
    let (answer, queries) = send("/admin/trips/2/_cells/seats", "5").await;
    assert_eq!(answer.status(), 422);
    assert!(answer.header("hx-trigger").unwrap().contains("Title: "));
    assert!(set(&queries, "trips").is_empty());
    let after = app.scope(async || Trip::query().find_or_fail(2_i64).await).await?;
    assert!(changed(&before, &after).is_empty());
    Ok(())
}

async fn two_at_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = trips(connection).await?;
    for round in 0..10_i64 {
        let (title, seats) = (format!("T{round}"), (100 + round).to_string());
        let (one, two) = tokio::join!(
            app.post("/admin/trips/1/_cells/title")
                .acting_as(&admin)
                .header("hx-request", "true")
                .form([("value", title.as_str())])
                .into_future(),
            app.post("/admin/trips/1/_cells/seats")
                .acting_as(&admin)
                .header("hx-request", "true")
                .form([("value", seats.as_str())])
                .into_future(),
        );
        assert_eq!((one.status().as_u16(), two.status().as_u16()), (204, 204));
        let trip = app.scope(async || Trip::query().find_or_fail(1_i64).await).await?;
        assert_eq!((trip.title, trip.seats), (title, 100 + round));
    }
    Ok(())
}

/// A key of each other kind.
#[model]
pub struct Parcel {
    pub id: Uuid,
    pub label: String,
    pub weight: i64,
}

#[laravel::input(fills = Parcel)]
#[validate(anyone)]
pub struct StoreParcel {
    #[validate(required, unique(Parcel::label, ignore = route("key")))]
    pub label: String,
    pub weight: i64,
}

pub struct Parcels;

#[navis::resource(input = StoreParcel)]
impl Resource for Parcels {
    type Model = Parcel;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table.column(Parcel::label).column(Parcel::weight).editable()
    }
}

#[model]
pub struct Coupon {
    #[key]
    pub code: String,
    pub label: String,
    pub weight: i64,
}

#[laravel::input(fills = Coupon)]
#[validate(anyone)]
pub struct StoreCoupon {
    #[validate(required, unique(Coupon::label, ignore = route("key")))]
    pub label: String,
    pub weight: i64,
}

pub struct Coupons;

#[navis::resource(input = StoreCoupon)]
impl Resource for Coupons {
    type Model = Coupon;

    fn table(table: Table<Coupon>) -> Table<Coupon> {
        table.column(Coupon::label).column(Coupon::weight).editable()
    }
}

async fn other_keys(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let id: Uuid = "0198f2b5-1c1e-7d3a-9f51-1a2b3c4d5e6f".parse().unwrap();
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("parcels", |table| {
                    table.uuid("id").primary();
                    table.string("label");
                    table.big_integer("weight");
                })
                .await?;
            tx.schema()
                .create("coupons", |table| {
                    table.string("code").primary();
                    table.string("label");
                    table.big_integer("weight");
                })
                .await
        })
        .await?;
        create!(Parcel {
            id: id,
            label: "P",
            weight: 1
        })
        .await?;
        create!(Coupon {
            code: "a/b",
            label: "C",
            weight: 1
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let log = QueryLog::listen(&app).await;
    for (path, table) in [
        (format!("parcels/{id}"), "parcels"),
        ("coupons/a%2Fb".to_owned(), "coupons"),
    ] {
        let request = app
            .post(format!("/admin/{path}/_cells/weight"))
            .acting_as(&admin)
            .header("hx-request", "true")
            .form([("value", "2")]);
        let (answer, queries) = log.count(request).await;
        assert_eq!(answer.status(), 204, "{path}: {}", answer.text());
        assert_eq!(set(&queries, table), ["weight"]);
    }
    Ok(())
}

on_each_database! {
    a_cell_writes_its_column_alone => "navis_cells_alone",
    what_a_form_does_not_send_stays => "navis_cells_unsent",
    two_at_once => "navis_cells_two",
    other_keys => "navis_cells_keys",
}
