//! A has-many's list that attaches and detaches: a record gets this record as its parent, or none,
//! saved as its own form would be with that one change. The user is asked before it leaves another
//! parent; whatever is wrong with one of the records, nothing changes.
mod support;

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::foundation::Application;
use laravel::model::{BelongsTo, Changes, HasMany, Hooks, Model, UpdateBuilder, create, model};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use navis::{Form, Parent, RecordContext, Relations, Resource, Table};
use support::{QueryLog, User, app, on_each_database};

#[model]
pub struct Harbor {
    pub id: i64,
    pub name: String,
    #[default]
    pub hidden: bool,
    #[has_many]
    pub boats: HasMany<Boat>,
    #[has_many]
    pub piers: HasMany<Pier>,
    #[has_many(filter = Boat::name.ne("Free"))]
    pub named: HasMany<Boat>,
}

#[model]
pub struct Pier {
    pub id: i64,
    pub harbor_id: i64,
    pub name: String,
    #[belongs_to]
    pub harbor: BelongsTo<Harbor>,
}

#[model(hooks)]
pub struct Boat {
    pub id: i64,
    pub harbor_id: Option<i64>,
    pub pier_id: Option<i64>,
    pub name: String,
    pub code: String,
    pub launched_at: Timestamp,
    pub cost: Option<i64>,
    #[default]
    pub secret: bool,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub harbor: BelongsTo<Option<Harbor>>,
    #[belongs_to]
    pub pier: BelongsTo<Option<Pier>>,
}

/// How many times a boat's hook saw its harbor change, in one test's database.
static MOVES: AtomicUsize = AtomicUsize::new(0);

impl Hooks for Boat {
    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        if changes.has(Boat::harbor_id) && self.code == "HOOKED" {
            MOVES.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// Clerks read the harbors only.
pub struct HarborPolicy;

#[laravel::auth::policy]
impl HarborPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _harbor: &Harbor) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(user: &User, _harbor: &Harbor) -> bool {
        !user.is_clerk
    }
    pub fn delete(_user: &User, _harbor: &Harbor) -> bool {
        true
    }
}

/// A boat under repair stays where it is, and one called "Moored" without a word.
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
    pub fn update(_user: &User, boat: &Boat) -> laravel::auth::Access {
        match boat.name.as_str() {
            "Repaired" => laravel::auth::Access::deny("A boat under repair can't move"),
            name => (name != "Moored").into(),
        }
    }
    pub fn delete(_user: &User, _boat: &Boat) -> bool {
        true
    }
}

#[laravel::input(fills = Harbor)]
#[validate(anyone)]
pub struct StoreHarbor {
    #[validate(required)]
    pub name: String,
}

pub struct Harbors;

#[navis::resource(input = StoreHarbor, policy = HarborPolicy, relations(boats, piers, named))]
impl Resource for Harbors {
    type Model = Harbor;

    fn relations(relations: Relations<Harbor>) -> Relations<Harbor> {
        relations
            .list(Harbor::boats)
            .without_edit()
            .attachable()
            .detachable()
            .list(Harbor::piers)
            .list(Harbor::named)
            .attachable()
    }

    fn query(query: Builder<Harbor>, _user: &User) -> Builder<Harbor> {
        query.filter(Harbor::hidden.eq(false))
    }
}

#[laravel::input(fills = Pier)]
#[validate(anyone)]
pub struct StorePier {
    pub harbor_id: i64,
    pub name: String,
}

pub struct Piers;

#[navis::resource(input = StorePier, relations(harbor))]
impl Resource for Piers {
    type Model = Pier;
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreBoat {
    #[validate(exists(Harbor::id))]
    pub harbor_id: Option<i64>,
    pub pier_id: Option<i64>,
    #[validate(required, max_length(12))]
    pub name: String,
    #[transform(lowercase)]
    pub code: String,
    pub launched_at: Timestamp,
    pub cost: Option<i64>,
}

pub struct Boats;

#[navis::resource(input = StoreBoat, policy = BoatPolicy, relations(harbor, pier))]
impl Resource for Boats {
    type Model = Boat;

    fn table(table: Table<Boat>) -> Table<Boat> {
        table.column(Boat::name).searchable()
    }

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.field(Boat::harbor)
            .options(|harbors| harbors.filter(Harbor::name.ne("Closed")))
            .allowed(|cx: &navis::PageContext<User>| cx.user().name != "Visitor")
            .field(Boat::pier)
            .options_for(Boat::harbor, |piers, harbor: i64| {
                piers.filter(Pier::harbor_id.eq(harbor))
            })
            .field(Boat::cost)
            .allowed(|cx: &navis::PageContext<User>| cx.user().name != "Deckhand")
    }

    fn query(query: Builder<Boat>, _user: &User) -> Builder<Boat> {
        query.filter(Boat::secret.eq(false))
    }

    /// The update sees the list's harbor, whichever way the boat goes.
    async fn update(
        cx: RecordContext<User, Boat>,
        harbor: Option<Parent<Harbor>>,
        input: &StoreBoat,
        update: UpdateBuilder<'_, Boat>,
    ) -> navis::Result<()> {
        if cx.record().name == "Wreck" {
            return Err(laravel::validation::InvalidInput::new()
                .with("name", "A wreck goes nowhere.")
                .into());
        }
        let listed = harbor.map(|harbor| harbor.id);
        assert!(listed == input.harbor_id || input.harbor_id.is_none() || listed.is_none());
        update.await
    }
}

/// Harbor 1 "Aalto" holds boats 1 "Ada" and 2 "Repaired"; harbor 2 "Brno" holds 3 "Bea" and 4
/// "Moored"; hidden harbor 3 holds 5 "Cleo". Boat 6 "Free" and the secret 7 are in none, nor is 8
/// "Wreck"; boat 9 "Docked" is at pier 1 of harbor 2. Harbor 4 is "Closed".
async fn harbors(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("harbors", |table| {
                        table.id();
                        table.string("name");
                        table.boolean("hidden").default(false);
                    })
                    .await?;
                tx.schema()
                    .create("piers", |table| {
                        table.id();
                        table.big_integer("harbor_id");
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("boats", |table| {
                        table.id();
                        table.big_integer("harbor_id").nullable();
                        table.big_integer("pier_id").nullable();
                        table.string("name");
                        table.string("code");
                        table.timestamp("launched_at");
                        table.big_integer("cost").nullable();
                        table.boolean("secret").default(false);
                        table.timestamp("updated_at").nullable();
                    })
                    .await
            })
            .await?;
            for (name, hidden) in [
                ("Aalto", false),
                ("Brno", false),
                ("Secret cove", true),
                ("Closed", false),
            ] {
                create!(Harbor { name, hidden }).await?;
            }
            create!(Pier {
                harbor_id: 2_i64,
                name: "North"
            })
            .await?;
            let boats = [
                ("Ada", Some(1_i64), None, false),
                ("Repaired", Some(1), None, false),
                ("Bea", Some(2), None, false),
                ("Moored", Some(2), None, false),
                ("Cleo", Some(3), None, false),
                ("Free", None, None, false),
                ("Ghost", None, None, true),
                ("Wreck", None, None, false),
                ("Docked", Some(2), Some(1_i64), false),
            ];
            for (name, harbor_id, pier_id, secret) in boats {
                create!(Boat {
                    name,
                    harbor_id,
                    pier_id,
                    secret,
                    // Not what the input struct would make of it.
                    code: "MixedCase",
                    launched_at: "2026-03-04T05:06:07Z".parse::<Timestamp>()?,
                    cost: Some(700_i64),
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
        .await?;
    Ok((app, admin, clerk))
}

/// The boat, every column of it.
async fn boat(app: &Application, id: i64) -> laravel::Result<Boat> {
    app.scope(async || Boat::query().find_or_fail(id).await).await
}

/// The harbor of each boat, in their order.
async fn homes(app: &Application) -> laravel::Result<Vec<Option<i64>>> {
    app.scope(async || {
        let boats = Boat::query().order_by(Boat::id).get().await?;
        Ok(boats.into_iter().map(|boat| boat.harbor_id).collect())
    })
    .await
}

const HOMES: [Option<i64>; 9] = [Some(1), Some(1), Some(2), Some(2), Some(3), None, None, None, Some(2)];

/// What differs between the two, but `updated_at`.
fn changed(before: &Boat, after: &Boat) -> Vec<&'static str> {
    <Boat as Model>::META
        .columns
        .iter()
        .filter(|column| format!("{:?}", (column.value)(before)) != format!("{:?}", (column.value)(after)))
        .map(|column| column.name)
        .filter(|name| *name != "updated_at")
        .collect()
}

/// The request of the list of boats of `harbor` to attach or detach.
fn asking(
    (app, user): (&Application, &User),
    (harbor, what): (i64, &str),
    records: &[&str],
    confirmed: Option<&str>,
) -> TestRequest {
    let back = format!("/admin/harbors/{harbor}/edit");
    let mut form = vec![("back", back.as_str())];
    form.extend(records.iter().map(|key| ("records[]", *key)));
    form.extend(confirmed.map(|answer| ("_confirmed", answer)));
    app.post(format!("/admin/related/harbors/{harbor}/boats/{what}"))
        .acting_as(user)
        .form(form)
}

async fn ask(who: (&Application, &User), list: (i64, &str), records: &[&str], confirmed: Option<&str>) -> TestResponse {
    asking(who, list, records, confirmed).await
}

/// The answer the question on `page` sends back when it is yes.
fn yes(page: &TestResponse) -> String {
    let text = page.text();
    let (_, rest) = text
        .split_once("name=\"_confirmed\" value=\"")
        .unwrap_or_else(|| panic!("no question in {text}"));
    rest.split('"').next().unwrap_or_default().to_owned()
}

/// The notices the list answers the script with.
async fn told(who: (&Application, &User), list: (i64, &str), records: &[&str], confirmed: Option<&str>) -> String {
    let answer = asking(who, list, records, confirmed)
        .header("hx-request", "true")
        .header("navis-list", "nv-related-boats")
        .await;
    answer.assert_ok();
    answer.header("hx-trigger").unwrap_or_default().to_owned()
}

/// The harbor's form, with its lists.
async fn form(app: &Application, user: &User, harbor: i64) -> String {
    let page = app.get(format!("/admin/harbors/{harbor}/edit")).acting_as(user).await;
    page.assert_ok();
    page.text()
}

async fn the_list_offers_both(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = harbors(connection).await?;
    let page = form(&app, &admin, 1).await;
    assert!(
        page.contains("action=\"/admin/related/harbors/1/boats/attach\""),
        "{page}"
    );
    // Those elsewhere or nowhere, never this harbor's own nor one out of sight.
    for (id, name) in [(3, "Bea"), (5, "Cleo"), (6, "Free")] {
        assert!(
            page.contains(&format!("<option value=\"{id}\">{name}</option>")),
            "{page}"
        );
    }
    assert!(!page.contains(">Ada</option>") && !page.contains("Ghost"), "{page}");
    // Each row detaches, the refused one says why, and one refused without a word doesn't offer it.
    assert!(page.contains("Detach Ada from this record?"), "{page}");
    assert!(page.contains("A boat under repair can"), "{page}");
    assert!(!page.contains("Detach Repaired from this record?"), "{page}");
    let page = form(&app, &admin, 2).await;
    assert!(page.contains("Detach Bea from this record?"), "{page}");
    assert!(!page.contains("Detach Moored from this record?"), "{page}");
    // The list of piers asked for neither, and has neither.
    assert!(
        !page.contains("/piers/attach") && !page.contains("/piers/detach"),
        "{page}"
    );
    for what in ["attach", "detach"] {
        app.post(format!("/admin/related/harbors/2/piers/{what}"))
            .acting_as(&admin)
            .form([("records[]", "1")])
            .await
            .assert_not_found();
    }
    // Who may not change the harbor only reads its boats.
    let page = app.get("/admin/harbors/1").acting_as(&clerk).await;
    page.assert_ok();
    assert!(page.text().contains("Ada"), "{}", page.text());
    assert!(!page.text().contains("/boats/attach") && !page.text().contains("/boats/detach"));
    for what in ["attach", "detach"] {
        ask((&app, &clerk), (1, what), &["1", "6"], None)
            .await
            .assert_forbidden();
    }
    app.get("/admin/related/harbors/1/boats/attach")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    assert_eq!(homes(&app).await?, HOMES);
    Ok(())
}

async fn only_the_key_is_written(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    app.scope(async || {
        Boat::query().filter(Boat::id.eq(6_i64)).update().code("HOOKED").await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let log = QueryLog::listen(&app).await;
    let before = boat(&app, 6).await?;
    let moves = MOVES.load(Ordering::SeqCst);
    let (answer, queries) = log.count(ask((&app, &admin), (1, "attach"), &["6"], None)).await;
    answer.assert_redirect_to("/admin/harbors/1/edit");
    let after = boat(&app, 6).await?;
    assert_eq!(after.harbor_id, Some(1));
    // The seconds and the letters the input struct would change are as they were.
    assert_eq!(changed(&before, &after), ["harbor_id"]);
    let updates: Vec<String> = queries
        .iter()
        .map(|sql| sql.to_lowercase())
        .filter(|sql| sql.starts_with("update"))
        .collect();
    assert_eq!(updates.len(), 1, "{updates:?}");
    let set = updates[0].split(" where ").next().unwrap_or_default();
    assert!(
        set.contains("harbor_id") && !set.contains("code") && !set.contains("launched_at"),
        "{set}"
    );

    ask((&app, &admin), (1, "detach"), &["6"], None)
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    let gone = boat(&app, 6).await?;
    assert_eq!(gone.harbor_id, None);
    assert_eq!(changed(&before, &gone), Vec::<&str>::new());
    let said = told((&app, &admin), (1, "attach"), &["6"], None).await;
    assert!(said.contains("Attached"), "{said}");
    let said = told((&app, &admin), (1, "detach"), &["6"], None).await;
    assert!(said.contains("Detached"), "{said}");
    // The model's hook ran for both; other tests move no such boat but in their own databases.
    assert!(MOVES.load(Ordering::SeqCst) >= moves + 2);
    Ok(())
}

async fn leaving_another_is_asked_first(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    let question = ask((&app, &admin), (1, "attach"), &["3"], None).await;
    question
        .assert_ok()
        .assert_see("Attach Bea to this record?")
        .assert_see("It leaves Brno.");
    assert_eq!(homes(&app).await?, HOMES);
    // An answer to nothing, or to another question, is none.
    for made_up in ["1", ""] {
        ask((&app, &admin), (1, "attach"), &["3"], Some(made_up))
            .await
            .assert_ok()
            .assert_see("It leaves Brno.");
    }
    // Moved meanwhile: the question is another one.
    app.scope(async || {
        Boat::query()
            .filter(Boat::id.eq(3_i64))
            .update()
            .harbor_id(Some(4))
            .await
    })
    .await?;
    let again = ask((&app, &admin), (1, "attach"), &["3"], Some(&yes(&question))).await;
    again.assert_ok().assert_see("It leaves Closed.");
    assert_eq!(boat(&app, 3).await?.harbor_id, Some(4));
    ask((&app, &admin), (1, "attach"), &["3"], Some(&yes(&again)))
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    assert_eq!(boat(&app, 3).await?.harbor_id, Some(1));

    // Over the page, the answer brings back the list alone and closes the question.
    app.scope(async || {
        Boat::query()
            .filter(Boat::id.eq(3_i64))
            .update()
            .harbor_id(Some(4))
            .await
    })
    .await?;
    let said = told((&app, &admin), (1, "attach"), &["3"], Some(&yes(&again))).await;
    assert!(
        said.contains("Attached") && said.contains("\"navis:close-modal\":{\"id\":\"nv-action-dialog\"}"),
        "{said}"
    );

    // A harbor out of sight isn't named; several are asked about at once.
    ask((&app, &admin), (1, "attach"), &["5"], None)
        .await
        .assert_ok()
        .assert_see("It leaves a record you")
        .assert_dont_see("Secret cove");
    let several = ask((&app, &admin), (2, "attach"), &["1", "5", "6"], None).await;
    several
        .assert_ok()
        .assert_see("Attach the selected records to this record?")
        .assert_see("Ada leaves Aalto.")
        .assert_see("Cleo leaves a record you")
        .assert_dont_see("Secret cove")
        .assert_dont_see("Free leaves");
    ask((&app, &admin), (2, "attach"), &["1", "5", "6"], Some(&yes(&several)))
        .await
        .assert_redirect_to("/admin/harbors/2/edit");
    let homes = homes(&app).await?;
    assert_eq!((homes[0], homes[4], homes[5]), (Some(2), Some(2), Some(2)));

    // The script shows it over the page.
    app.post("/admin/related/harbors/4/boats/attach")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("navis-list", "nv-related-boats")
        .form([("back", "/admin/harbors/4/edit"), ("records[]", "3")])
        .await
        .assert_ok()
        .assert_see("hx-headers='{\"Navis-List\": \"nv-related-boats\"}'")
        .assert_see("id=\"nv-action-dialog\"")
        .assert_see("It leaves Aalto.")
        .assert_dont_see("<html");
    Ok(())
}

async fn what_is_not_offered_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    // Out of sight, here already, no such record, no key at all: the free boat beside it stays too.
    for other in ["7", "1", "99", "x", "6 or 1=1"] {
        ask((&app, &admin), (1, "attach"), &["6", other], None)
            .await
            .assert_redirect_to("/admin/harbors/1/edit");
        assert_eq!(homes(&app).await?, HOMES, "{other}");
        let said = told((&app, &admin), (1, "attach"), &["6", other], None).await;
        assert!(said.contains("Nothing was attached: choose among"), "{other}: {said}");
    }
    // Another harbor's, in none, out of sight: none of them is this list's to detach.
    for other in ["3", "6", "7", "99", "x"] {
        ask((&app, &admin), (1, "detach"), &["1", other], None)
            .await
            .assert_redirect_to("/admin/harbors/1/edit");
        assert_eq!(homes(&app).await?, HOMES, "{other}");
        let said = told((&app, &admin), (1, "detach"), &["1", other], None).await;
        assert!(said.contains("Nothing was detached: choose among"), "{other}: {said}");
    }
    // A harbor out of sight has no list.
    ask((&app, &admin), (3, "attach"), &["6"], None)
        .await
        .assert_not_found();
    ask((&app, &admin), (3, "detach"), &["5"], None)
        .await
        .assert_not_found();
    // A list of some of the harbor's boats that then wouldn't hold it.
    let named = app
        .post("/admin/related/harbors/1/named/attach")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("navis-list", "nv-related-named")
        .form([("records[]", "6")])
        .await;
    let said = named.header("hx-trigger").unwrap_or_default();
    assert!(said.contains("This list can't add records that way."), "{said}");
    assert_eq!(homes(&app).await?, HOMES);
    // Nothing picked changes nothing.
    ask((&app, &admin), (1, "attach"), &[], None)
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    assert_eq!(homes(&app).await?, HOMES);
    Ok(())
}

async fn the_boats_own_rules_hold(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    let refused = async |harbor: i64, what: &str, records: &[&str], why: &[&str]| -> laravel::Result<()> {
        let who = (&app, &admin);
        let mut answer = ask(who, (harbor, what), records, None).await;
        let yes = (answer.status() == 200).then(|| yes(&answer));
        if yes.is_some() {
            answer = ask(who, (harbor, what), records, yes.as_deref()).await;
        }
        answer.assert_redirect_to(format!("/admin/harbors/{harbor}/edit"));
        let said = told(who, (harbor, what), records, yes.as_deref()).await;
        assert_eq!(homes(&app).await?, HOMES, "{records:?}");
        for why in why {
            assert!(said.contains(why), "{why} in {said}");
        }
        Ok(())
    };
    // The boat's policy, with its reason or without one.
    refused(
        2,
        "attach",
        &["6", "2"],
        &["Nothing was attached.", "Repaired: A boat under repair"],
    )
    .await?;
    refused(1, "attach", &["4"], &["Moored: You may not do this"]).await?;
    refused(
        1,
        "detach",
        &["1", "2"],
        &["Nothing was detached.", "Repaired: A boat under repair"],
    )
    .await?;
    // What its `update` refuses, after the free boat was saved.
    refused(
        1,
        "attach",
        &["6", "8"],
        &["Wreck: Name: A wreck goes nowhere.", "Open the form"],
    )
    .await?;
    // A harbor its form doesn't offer.
    refused(
        4,
        "attach",
        &["6"],
        &["Free: Harbor: Choose one of the offered records."],
    )
    .await?;
    // At a pier of the harbor it would leave.
    refused(
        1,
        "attach",
        &["9"],
        &["Docked: Pier: Choose one of the offered records."],
    )
    .await?;
    refused(
        2,
        "detach",
        &["9"],
        &["Docked: Pier: Choose one of the offered records."],
    )
    .await?;
    // A rule another value of the boat breaks.
    app.scope(async || {
        Boat::query()
            .filter(Boat::id.eq(6_i64))
            .update()
            .name("A name much too long")
            .await
    })
    .await?;
    refused(1, "attach", &["6"], &["A name much too long: Name: "]).await?;
    Ok(())
}

/// What a user doesn't see of the boat stays as it is when they move it.
async fn a_withheld_value_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = harbors(connection).await?;
    let renamed = async |name: &'static str| {
        app.scope(async || {
            let mut user = clerk.clone();
            user.update().name(name).is_clerk(false).is_admin(true).await?;
            Ok::<_, laravel::Error>(user)
        })
        .await
    };
    let hand = renamed("Deckhand").await?;
    let before = boat(&app, 6).await?;
    ask((&app, &hand), (1, "attach"), &["6"], None)
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    let after = boat(&app, 6).await?;
    assert_eq!(changed(&before, &after), ["harbor_id"]);
    assert_eq!((after.harbor_id, after.cost), (Some(1), Some(700)));

    // Who isn't allowed the boat's harbor doesn't change it from here either.
    let visitor = renamed("Visitor").await?;
    let page = form(&app, &visitor, 1).await;
    assert!(page.contains("Ada"), "{page}");
    assert!(
        !page.contains("/boats/attach") && !page.contains("/boats/detach"),
        "{page}"
    );
    for what in ["attach", "detach"] {
        ask((&app, &visitor), (1, what), &["6"], None).await.assert_not_found();
    }
    assert_eq!(boat(&app, 6).await?.harbor_id, Some(1));
    Ok(())
}

/// One user detaches a boat while another attaches it elsewhere: whichever is first, it ends where
/// it was attached.
async fn two_at_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    let answer = yes(&ask((&app, &admin), (2, "attach"), &["1"], None).await);
    for _ in 0..10 {
        app.scope(async || {
            Boat::query()
                .filter(Boat::id.eq(1_i64))
                .update()
                .harbor_id(Some(1))
                .await
        })
        .await?;
        let (away, here) = tokio::join!(
            ask((&app, &admin), (1, "detach"), &["1"], None),
            ask((&app, &admin), (2, "attach"), &["1"], Some(&answer)),
        );
        away.assert_redirect_to("/admin/harbors/1/edit");
        here.assert_redirect_to("/admin/harbors/2/edit");
        assert_eq!(boat(&app, 1).await?.harbor_id, Some(2));
    }
    Ok(())
}

/// Without the script: a page to pick on, the list with the pick, the question on its own page.
async fn it_works_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    app.get("/admin/related/harbors/1/boats/attach?search=Be")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("/admin/related/harbors/1/boats?_attach=3")
        .assert_dont_see("Ada");
    app.get("/admin/related/harbors/1/boats?_attach=3")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<option value=\"3\" selected>Bea</option>");
    let page = ask((&app, &admin), (1, "attach"), &["3"], None).await;
    page.assert_ok()
        .assert_see("<form method=\"post\" action=\"/admin/related/harbors/1/boats/attach\"")
        .assert_see("name=\"records[]\" value=\"3\"")
        .assert_see("href=\"/admin/harbors/1/edit\"");
    Ok(())
}

/// "Detach" for every record the list matches, over all its pages.
async fn all_that_match_leave(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbors(connection).await?;
    let detach = |all: &'static str, list: &'static str| {
        app.post("/admin/related/harbors/1/boats/detach")
            .acting_as(&admin)
            .form([("_all", all), ("_list", list), ("back", "/admin/harbors/1/edit")])
    };
    // One of them may not leave, so none does.
    detach("2", "/admin/related/harbors/1/boats")
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    assert_eq!(homes(&app).await?, HOMES);
    // Another harbor's list, and the boats' own.
    for list in ["/admin/related/harbors/2/boats", "/admin/boats"] {
        assert_eq!(detach("9", list).await.status(), 422, "{list}");
    }
    assert_eq!(homes(&app).await?, HOMES);
    detach("1", "/admin/related/harbors/1/boats?search=Ada")
        .await
        .assert_redirect_to("/admin/harbors/1/edit");
    let mut left = HOMES;
    left[0] = None;
    assert_eq!(homes(&app).await?, left);
    Ok(())
}

on_each_database! {
    the_list_offers_both => "navis_moved_offers",
    only_the_key_is_written => "navis_moved_key",
    leaving_another_is_asked_first => "navis_moved_asked",
    what_is_not_offered_stays => "navis_moved_refused",
    the_boats_own_rules_hold => "navis_moved_rules",
    a_withheld_value_stays => "navis_moved_withheld",
    all_that_match_leave => "navis_moved_all",
    two_at_once => "navis_moved_at_once",
    it_works_without_the_script => "navis_moved_no_script",
}
