//! Cells edited in the table: who gets a control and of which kind, what a save answers with and
//! without the script, and the lists of records that aren't the resource's own table.

mod support;

use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use navis::block::RecordList;
use navis::{Currency, Form, Page, PageContext, Relations, Resource, Table};
use serde::{Deserialize, Serialize};
use support::{User, app, sqlite};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rig {
    Sloop,
    TallShip,
}

#[model]
pub struct Harbor {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub boats: HasMany<Boat>,
    /// The same boats, shown only.
    #[has_many(foreign_key = "harbor_id")]
    pub moored: HasMany<Boat>,
    #[has_many(foreign_key = "harbor_id")]
    pub flagship: HasMany<Boat>,
}

#[model]
pub struct Boat {
    pub id: i64,
    pub harbor_id: i64,
    pub name: String,
    pub berths: i32,
    pub price_cents: i64,
    pub rig: Rig,
    pub mast_height: Option<i32>,
    #[default]
    pub is_sold: bool,
    /// The form keeps it from clerks.
    pub cost_cents: Option<i64>,
    /// The table keeps it from clerks.
    pub margin_cents: i64,
    #[serde(skip)]
    pub key_code: Encrypted<String>,
    #[belongs_to]
    pub harbor: BelongsTo<Harbor>,
}

pub struct BoatPolicy;

#[laravel::auth::policy]
impl BoatPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _boat: &Boat) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(user: &User, boat: &Boat) -> bool {
        user.is_admin || !boat.is_sold
    }
    pub fn delete(_user: &User, _boat: &Boat) -> bool {
        false
    }
}

#[laravel::input(fills = Harbor)]
#[validate(anyone)]
pub struct StoreHarbor {
    pub name: String,
}

pub struct Harbors;

#[navis::resource(input = StoreHarbor, relations(boats, moored, flagship))]
impl Resource for Harbors {
    type Model = Harbor;

    fn relations(relations: Relations<Harbor>) -> Relations<Harbor> {
        relations
            .card(Harbor::flagship)
            .list(Harbor::boats)
            .list(Harbor::moored)
            .read_only()
    }
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
pub struct StoreBoat {
    #[validate(required, max_length(12))]
    pub name: String,
    #[validate(min_value(0), max_value(40))]
    pub berths: i32,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub rig: Rig,
    pub mast_height: Option<i32>,
    pub is_sold: bool,
    #[validate(max_value(1_000))]
    pub cost_cents: Option<i64>,
    pub margin_cents: i64,
    pub key_code: String,
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

pub struct Boats;

#[navis::resource(input = StoreBoat, policy = BoatPolicy)]
impl Resource for Boats {
    type Model = Boat;

    fn table(table: Table<Boat>) -> Table<Boat> {
        table
            .column(Boat::name)
            .link(|boat: &Boat| format!("/boats/{}", boat.id))
            .searchable()
            .editable()
            .column(Boat::berths)
            .editable()
            .helper(|boat: &Boat| format!("{} rafts", boat.berths * 2))
            .column(Boat::price_cents)
            .money_minor(Currency::USD)
            .editable()
            .column(Boat::rig)
            .badge()
            .editable()
            .column(Boat::mast_height)
            .editable()
            .column(Boat::is_sold)
            .label("Sold")
            .editable()
            .column(Boat::cost_cents)
            .editable()
            .column(Boat::margin_cents)
            .allowed(admins)
            .editable()
            .column(Boat::key_code)
    }

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.field(Boat::price_cents)
            .money_minor(Currency::USD)
            .field(Boat::mast_height)
            .visible_when(Boat::rig, Rig::TallShip)
            .field(Boat::cost_cents)
            .allowed(admins)
    }
}

#[navis::page(slug = "fleet")]
async fn fleet(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Fleet").add(RecordList::<Boats>::new().columns((Boat::name, Boat::berths, Boat::is_sold))))
}

/// The admin, a clerk, and three boats: the second sold, the third with a cost over the limit.
async fn boats() -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(sqlite()).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("harbors", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("boats", |table| {
                        table.id();
                        table.big_integer("harbor_id");
                        table.string("name");
                        table.integer("berths");
                        table.big_integer("price_cents");
                        table.string("rig");
                        table.integer("mast_height").nullable();
                        table.boolean("is_sold").default(false);
                        table.big_integer("cost_cents").nullable();
                        table.big_integer("margin_cents");
                        table.text("key_code");
                    })
                    .await
            })
            .await?;
            create!(Harbor { name: "North" }).await?;
            for (name, rig, sold, cost) in [
                ("Vela", Rig::Sloop, false, 777_i64),
                ("Brisa", Rig::TallShip, true, 777),
                ("Nord", Rig::TallShip, false, 5_003),
            ] {
                create!(Boat {
                    harbor_id: 1_i64,
                    name: name,
                    berths: 4,
                    price_cents: 123_450_i64,
                    rig: rig,
                    mast_height: Some(21),
                    is_sold: sold,
                    cost_cents: Some(cost),
                    margin_cents: 900_i64,
                    key_code: "under-the-mat",
                })
                .await?;
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password",
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn boat(app: &Application, id: i64) -> laravel::Result<Boat> {
    app.scope(async || Boat::find_or_fail(id).await).await
}

fn by_script(request: TestRequest) -> TestRequest {
    request.header("hx-request", "true")
}

/// Whether the page offers to change the column of the record of boats with this key.
fn offers(page: &str, key: i64, column: &str) -> bool {
    page.contains(&format!("\"/admin/boats/{key}/_cells/{column}\""))
}

#[tokio::test]
async fn each_kind_of_value_gets_its_control() -> laravel::Result<()> {
    let (app, admin, _) = boats().await?;
    let page = app.get("/admin/boats").acting_as(&admin).await;
    page.assert_ok();
    let text = page.text();
    for column in [
        "name",
        "berths",
        "price_cents",
        "rig",
        "is_sold",
        "cost_cents",
        "margin_cents",
    ] {
        assert!(offers(&text, 1, column), "{column}");
    }
    // The box starts as the form's does, and the value stays as the table draws it.
    assert!(text.contains(
        "data-cell-edit=\"price_cents\" data-url=\"/admin/boats/1/_cells/price_cents\" data-value=\"1234.50\""
    ));
    assert!(text.contains("$1,234.50"));
    assert!(text.contains("data-cell-edit=\"rig\" data-url=\"/admin/boats/1/_cells/rig\" data-value=\"sloop\""));
    // One control for a column, and none for a switch, which is a form of its own.
    assert_eq!(text.matches("data-cell-control=\"rig\"").count(), 1);
    assert_eq!(text.matches("data-cell-control=\"berths\"").count(), 1);
    assert!(!text.contains("data-cell-control=\"is_sold\""));
    assert!(text.contains("action=\"/admin/boats/1/_cells/is_sold\""));
    // The value's link is there, and a button to change it beside it.
    assert!(text.contains("href=\"/boats/1\""));
    assert!(text.contains("aria-label=\"Name: edit\""));
    // A field the form hides for this record is text here.
    assert!(!offers(&text, 1, "mast_height"));
    assert!(offers(&text, 2, "mast_height"));
    // Never an encrypted value.
    assert!(!text.contains("under-the-mat"));
    Ok(())
}

#[tokio::test]
async fn who_may_not_change_a_value_sees_text() -> laravel::Result<()> {
    let (app, _, clerk) = boats().await?;
    let page = app.get("/admin/boats").acting_as(&clerk).await;
    let text = page.text();
    assert!(offers(&text, 1, "berths"));
    for column in ["name", "berths", "rig", "is_sold"] {
        assert!(!offers(&text, 2, column), "the policy refuses the sold boat: {column}");
    }
    assert!(!offers(&text, 1, "cost_cents"), "the form keeps the field from clerks");
    assert!(!text.contains("margin_cents"), "the table keeps the column from clerks");

    let send = async |path: &str| {
        let request = app.post(path).acting_as(&clerk).form([("value", "1")]);
        by_script(request).await.status().as_u16()
    };
    assert_eq!(send("/admin/boats/2/_cells/berths").await, 403);
    assert_eq!(send("/admin/boats/1/_cells/cost_cents").await, 404);
    assert_eq!(send("/admin/boats/1/_cells/margin_cents").await, 404);
    assert_eq!(send("/admin/boats/1/_cells/mast_height").await, 403);
    assert_eq!(send("/admin/boats/1/_cells/key_code").await, 404);
    // Changed by a clerk, the boat keeps what they don't get.
    assert_eq!(send("/admin/boats/1/_cells/berths").await, 204);
    let after = boat(&app, 1).await?;
    assert_eq!(
        (after.berths, after.cost_cents, after.margin_cents),
        (1, Some(777), 900)
    );
    assert_eq!(*after.key_code, "under-the-mat");
    Ok(())
}

#[tokio::test]
async fn a_switch_works_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = boats().await?;
    let back = "/admin/boats?search=vela";
    let page = app.get(back).acting_as(&admin).await.text();
    assert!(
        page.contains("name=\"value\" value=\"1\""),
        "it sends what it would become"
    );
    let saved = app
        .post("/admin/boats/1/_cells/is_sold")
        .acting_as(&admin)
        .form([("value", "1"), ("back", back)])
        .await;
    saved.assert_redirect_to(back);
    assert!(boat(&app, 1).await?.is_sold);
    app.get(back)
        .acting_as(&admin)
        .with_cookies_from(&saved)
        .await
        .assert_see("\"title\":\"Saved\"")
        .assert_see("aria-checked=\"true\"");
    // What is wrong comes as a notice with the way to the form.
    app.scope(async || {
        let mut boat = Boat::find_or_fail(1_i64).await?;
        boat.update().name("A name much too long").await
    })
    .await?;
    let refused = app
        .post("/admin/boats/1/_cells/is_sold")
        .acting_as(&admin)
        .form([("value", "0"), ("back", back)])
        .await;
    refused.assert_redirect_to(back);
    assert!(boat(&app, 1).await?.is_sold, "nothing is saved");
    app.get(back)
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_see("Not saved: another field of this record needs a change first.")
        .assert_see("Name: The Name field must not be greater than 12 characters.")
        .assert_see("/admin/boats/1/edit?back=");
    Ok(())
}

#[tokio::test]
async fn what_is_wrong_is_said_in_the_cell() -> laravel::Result<()> {
    let (app, admin, clerk) = boats().await?;
    let send = async |user: &User, path: &str, value: &str| {
        by_script(
            app.post(path)
                .acting_as(user)
                .form([("value", value), ("back", "/admin/boats")]),
        )
        .await
    };
    // The value's own rule.
    let answer = send(&admin, "/admin/boats/1/_cells/berths", "41").await;
    answer
        .assert_status(422)
        .assert_see("The Berths field must not be greater than 40.")
        .assert_header_missing("hx-trigger");
    send(&admin, "/admin/boats/1/_cells/berths", "")
        .await
        .assert_status(422);
    send(&admin, "/admin/boats/1/_cells/rig", "raft")
        .await
        .assert_status(422);
    // Money as people write it.
    send(&admin, "/admin/boats/1/_cells/price_cents", "2,000.05")
        .await
        .assert_status(204);
    assert_eq!(boat(&app, 1).await?.price_cents, 200_005);
    // Another field's: named in a notice, with a link to the form, for who gets that field.
    let answer = send(&admin, "/admin/boats/3/_cells/berths", "6").await;
    answer.assert_status(422).assert_see("Not saved");
    let notice = answer.header("hx-trigger").unwrap().to_owned();
    assert!(notice.contains("Not saved: another field of this record needs a change first."));
    assert!(notice.contains("Cost cents: "), "{notice}");
    assert!(notice.contains("/admin/boats/3/edit?back=%2Fadmin%2Fboats"), "{notice}");
    // For who doesn't, neither its name nor its value.
    let answer = send(&clerk, "/admin/boats/3/_cells/berths", "6").await;
    answer.assert_status(422);
    let notice = answer.header("hx-trigger").unwrap().to_owned();
    assert!(notice.contains("a value you can't see here"), "{notice}");
    for told in ["ost cents", "5003", "5,003", "1000", "/edit"] {
        assert!(
            !notice.contains(told) && !answer.text().contains(told),
            "{told}: {notice}"
        );
    }
    assert_eq!(boat(&app, 3).await?.berths, 4);
    // In the reader's language.
    let answer = by_script(
        app.post("/admin/boats/3/_cells/berths")
            .acting_as(&admin)
            .header("accept-language", "uk")
            .form([("value", "6")]),
    );
    answer.await.assert_see("Не збережено");
    // No value, no save.
    by_script(
        app.post("/admin/boats/1/_cells/berths")
            .acting_as(&admin)
            .form([("back", "/admin/boats")]),
    )
    .await
    .assert_status(422);
    Ok(())
}

#[tokio::test]
async fn a_related_list_keeps_its_limits() -> laravel::Result<()> {
    let (app, admin, _) = boats().await?;
    let list = app.get("/admin/related/harbors/1/boats").acting_as(&admin).await.text();
    assert!(offers(&list, 1, "berths"));
    assert!(list.contains("name=\"_via\" value=\"harbors/1/boats\""));
    assert!(list.contains("data-here=\"/admin/related/harbors/1/boats\""));
    let shown = app
        .get("/admin/related/harbors/1/moored")
        .acting_as(&admin)
        .await
        .text();
    assert!(shown.contains("Vela"));
    assert!(!offers(&shown, 1, "berths"));
    // Under the record: the list with controls, the card and the list that only shows without.
    let page = app.get("/admin/harbors/1").acting_as(&admin).await.text();
    assert_eq!(page.matches("\"/admin/boats/1/_cells/berths\"").count(), 1);

    let send = async |sent: &[(&str, &str)]| {
        let request = app.post("/admin/boats/1/_cells/berths").acting_as(&admin);
        by_script(request.form(sent.to_vec())).await.status().as_u16()
    };
    assert_eq!(send(&[("value", "7"), ("_via", "harbors/1/boats")]).await, 204);
    assert_eq!(send(&[("value", "8"), ("_via", "harbors/1/moored")]).await, 403);
    assert_eq!(
        send(&[("value", "8"), ("back", "/admin/related/harbors/1/moored")]).await,
        403
    );
    assert_eq!(boat(&app, 1).await?.berths, 7);
    Ok(())
}

#[tokio::test]
async fn a_list_among_blocks_is_edited_too() -> laravel::Result<()> {
    let (app, admin, _) = boats().await?;
    let page = app.get("/admin/fleet").acting_as(&admin).await.text();
    assert!(offers(&page, 1, "berths"));
    assert!(!offers(&page, 1, "rig"), "a column the list leaves out");
    assert!(!page.contains("data-cell-control=\"rig\""));
    assert!(page.contains("data-here=\"/admin/fleet\""));
    app.post("/admin/boats/1/_cells/is_sold")
        .acting_as(&admin)
        .form([("value", "1"), ("back", "/admin/fleet")])
        .await
        .assert_redirect_to("/admin/fleet");
    Ok(())
}

#[tokio::test]
async fn a_session_that_ended_leads_to_the_sign_in_page() -> laravel::Result<()> {
    let (app, _, _) = boats().await?;
    let request = app.post("/admin/boats/1/_cells/berths").form([("value", "9")]);
    let answer = by_script(request)
        .header("hx-current-url", "http://localhost/admin/boats?page=2")
        .await;
    answer.assert_header("hx-redirect", "/admin/login");
    app.post("/admin/boats/1/_cells/is_sold")
        .form([("value", "1")])
        .await
        .assert_redirect_to("/admin/login");
    assert_eq!(boat(&app, 1).await?.berths, 4);
    Ok(())
}
