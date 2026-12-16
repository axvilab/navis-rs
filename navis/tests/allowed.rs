//! `.allowed(..)` on a column, a filter, a detail and a field: what it keeps from a user leaves no
//! trace, whichever way they ask for it. The records below have values found nowhere else, and every
//! page of the panel that could show one is asked for by someone who gets them and someone who doesn't.

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::auth::Access;
use laravel::config::database::ConnectionConfig;
use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model};
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use navis::block::RecordList;
use navis::{
    Action, Actions, Currency, Direction, Done, Filled, Form, Page, PageContext, RecordContext, RecordView, Resource,
    Table, Values, ViewStyle,
};
use support::{QueryLog, User, app, on_each_database};

#[model]
pub struct Buyer {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[has_many]
    pub sales: HasMany<Sale>,
}

#[model]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub sales: HasMany<Sale>,
}

/// Its default title would be its `title`, which not everyone gets.
#[model]
pub struct Lead {
    pub id: i64,
    pub title: String,
    pub subject: String,
}

#[model]
pub struct Label {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Sale {
    pub id: i64,
    pub number: String,
    pub buyer_id: i64,
    pub supplier_id: Option<i64>,
    pub lead_id: Option<i64>,
    #[default]
    pub margin_cents: i64,
    pub discount_cents: Option<i64>,
    pub grade: Option<String>,
    pub grade_note: Option<String>,
    #[serde(skip)]
    pub pin: Option<Encrypted<String>>,
    pub tags: Json<Vec<String>>,
    pub receipt: Option<String>,
    #[belongs_to]
    pub buyer: BelongsTo<Buyer>,
    #[belongs_to]
    pub supplier: BelongsTo<Option<Supplier>>,
    #[belongs_to]
    pub lead: BelongsTo<Option<Lead>>,
    #[belongs_to_many(table = "label_sale")]
    pub labels: BelongsToMany<Label>,
}

#[laravel::input(fills = Sale)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct SaleInput {
    #[validate(required)]
    pub number: String,
    pub buyer_id: i64,
    pub lead_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub margin_cents: Sometimes<i64>,
    pub discount_cents: Option<i64>,
    pub grade: Option<String>,
    pub grade_note: Option<String>,
    pub pin: Option<String>,
    #[fill(skip)]
    pub tags: Vec<String>,
    #[fill(skip)]
    pub labels: Vec<i64>,
    #[fill(skip)]
    pub receipt: Option<UploadedFile>,
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

#[laravel::input(fills = Buyer)]
#[validate(anyone)]
pub struct BuyerInput {
    pub name: String,
    pub email: String,
}

pub struct Buyers;

#[navis::resource(input = BuyerInput, relations(sales))]
impl Resource for Buyers {
    type Model = Buyer;

    fn table(table: Table<Buyer>) -> Table<Buyer> {
        table
            .column(Buyer::name)
            .searchable()
            .column(Buyer::email)
            .searchable()
            .sortable()
            .allowed(admins)
            // Borrowed: the sales' own table keeps it from some users.
            .column(Buyer::sales)
            .sum(Sale::margin_cents)
            .sortable()
            .export_csv()
    }
}

#[laravel::input(fills = Supplier)]
#[validate(anyone)]
pub struct SupplierInput {
    pub name: String,
}

pub struct Suppliers;

#[navis::resource(input = SupplierInput, relations(sales))]
impl Resource for Suppliers {
    type Model = Supplier;
}

pub struct Leads;

#[navis::resource]
impl Resource for Leads {
    type Model = Lead;

    fn table(table: Table<Lead>) -> Table<Lead> {
        table
            .column(Lead::title)
            .searchable()
            .allowed(admins)
            .column(Lead::subject)
            .searchable()
    }
}

pub struct Labels;

#[navis::resource]
impl Resource for Labels {
    type Model = Label;
}

/// What an action asks for; a field of it is named as a column not everyone gets.
#[laravel::input]
#[validate(anyone)]
pub struct Reprice {
    pub grade: Option<String>,
    pub supplier_id: Option<i64>,
}

pub struct Sales;

#[navis::resource(
    input = SaleInput,
    relations(buyer, supplier, lead),
    sync(labels),
    json(tags),
    files(receipt)
)]
impl Resource for Sales {
    type Model = Sale;

    fn table(table: Table<Sale>) -> Table<Sale> {
        table
            .column(Sale::number)
            .searchable()
            .sortable()
            .column(Sale::buyer)
            .show(Buyer::email)
            .searchable()
            .sortable()
            .column(Sale::lead)
            .column(Sale::supplier)
            .searchable()
            .allowed(admins)
            .column(Sale::margin_cents)
            .searchable()
            .sortable()
            .toggleable()
            .allowed(admins)
            .group("Secrets", |group| {
                group.column(Sale::grade).searchable().sortable().allowed(admins)
            })
            .column(Sale::labels)
            .searchable()
            .allowed(admins)
            .filter(Sale::number)
            // These three say what a column not everyone gets holds.
            .filter(Sale::margin_cents)
            .filter(Sale::supplier)
            .filter(Sale::labels)
            .filter(Sale::lead)
            .allowed(admins)
            .reorderable_columns()
            .export_csv()
            .default_sort(Sale::margin_cents, Direction::Ascending)
    }

    fn form(form: Form<Sale>) -> Form<Sale> {
        form.tab("Sale")
            .field(Sale::number)
            .suffix_action(
                Action::new("Echo").run_form(async |_: Option<Sale>, form: Values<Sale>| {
                    let grade = form.text(Sale::grade).unwrap_or("nothing").to_owned();
                    Ok(Filled::set(Sale::number, format!("saw {grade}"))
                        .and_set(Sale::grade, "set-by-action".to_owned()))
                }),
            )
            .field(Sale::lead)
            .tab("Secrets")
            .field(Sale::supplier)
            .creatable(true)
            .allowed(admins)
            .field(Sale::margin_cents)
            .money_minor(Currency::USD)
            .allowed(admins)
            .field(Sale::discount_cents)
            .allowed(admins)
            .field(Sale::grade)
            // Why it can't be run would say the grade too.
            .suffix_action(
                Action::new("Best")
                    .allowed(|_: &RecordContext<User, Sale>| Access::deny("It is grade-alpha already"))
                    .run_form(async |_: Option<Sale>, _: Values<Sale>| Ok(Filled::set(Sale::grade, "A".to_owned()))),
            )
            .allowed(admins)
            // No rule of its own: whether it shows would say the grade.
            .field(Sale::grade_note)
            .visible_when(Sale::grade, Some("grade-alpha".to_owned()))
            .field(Sale::pin)
            .allowed(admins)
            .field(Sale::tags)
            .allowed(admins)
            .field(Sale::labels)
            .allowed(admins)
            .field(SaleInput::receipt)
            .allowed(admins)
    }

    fn actions(actions: Actions<Sale>) -> Actions<Sale> {
        actions
            .row(Action::replicate())
            .row(Action::new("Reprice").run(async |_: RecordContext<User, Sale>, _: Reprice| Ok(Done::default())))
    }
}

/// The same records as their form shown disabled, whose table keeps one value the form doesn't.
pub struct Archive;

#[model(table = "sales_archive")]
pub struct Archived {
    pub id: i64,
    pub number: String,
    pub grade: Option<String>,
    pub remark: Option<String>,
    pub clue: Option<String>,
}

#[laravel::input(fills = Archived)]
#[validate(anyone)]
pub struct ArchivedInput {
    pub number: String,
    pub grade: Option<String>,
    pub remark: Option<String>,
    pub clue: Option<String>,
}

#[navis::resource(input = ArchivedInput)]
impl Resource for Archive {
    type Model = Archived;

    fn table(table: Table<Archived>) -> Table<Archived> {
        table.column(Archived::number).column(Archived::grade).allowed(admins)
    }

    fn form(form: Form<Archived>) -> Form<Archived> {
        form.field(Archived::remark).allowed(admins)
    }

    fn view(view: RecordView<Archived>) -> RecordView<Archived> {
        view.style(ViewStyle::DisabledForm)
            .detail(Archived::clue)
            .allowed(admins)
    }
}

/// How often the rule of the fees' secret was asked by the addresses with `?counted`, which only
/// the test that counts opens: the others run beside it.
static ASKED: AtomicUsize = AtomicUsize::new(0);

/// The cap, the floor and the motto the fees' `update` read, which its user may not see.
type FeeRead = (Option<i64>, i64, Option<String>);

static READ: std::sync::Mutex<Vec<FeeRead>> = std::sync::Mutex::new(Vec::new());

#[model]
pub struct Fee {
    pub id: i64,
    pub name: String,
    pub cap: Option<i64>,
    #[default]
    pub floor: i64,
}

#[laravel::input(fills = Fee)]
#[validate(anyone)]
pub struct StoreFee {
    #[validate(required)]
    pub name: String,
    pub cap: Option<i64>,
}

#[laravel::input(fills = Fee)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct UpdateFee {
    #[validate(required)]
    pub name: String,
    pub cap: Option<i64>,
    #[validate(min_value(10))]
    pub floor: i64,
    /// No column's: `edit` says what the form starts with.
    #[fill(skip)]
    pub motto: Option<String>,
}

pub struct Fees;

#[navis::resource]
impl Resource for Fees {
    type Model = Fee;

    fn table(table: Table<Fee>) -> Table<Fee> {
        table
            .column(Fee::name)
            .searchable()
            .column(Fee::cap)
            .sortable()
            .allowed(|cx: &PageContext<User>| {
                if cx.query("counted").is_some() {
                    ASKED.fetch_add(1, Ordering::Relaxed);
                }
                cx.user().is_admin
            })
    }

    fn form(form: Form<Fee>) -> Form<Fee> {
        form.field(Fee::cap)
            .allowed(admins)
            .field(Fee::floor)
            .allowed(admins)
            .field(UpdateFee::motto)
            .allowed(admins)
    }

    fn view(view: RecordView<Fee>) -> RecordView<Fee> {
        view.detail(Fee::name)
            .tab("Secrets")
            .section("Bounds")
            .detail(Fee::floor)
            .allowed(admins)
            .allowed(|_: &PageContext<User>| true)
            .detail(Fee::cap)
    }

    async fn store(
        _cx: PageContext<User>,
        _input: &StoreFee,
        create: laravel::model::CreateBuilder<Fee>,
    ) -> navis::Result<Fee> {
        create.await
    }

    async fn edit(_cx: RecordContext<User, Fee>) -> navis::Result<impl serde::Serialize> {
        Ok(serde_json::json!({ "motto": "pull together", "floor": 12 }))
    }

    async fn update(
        _cx: RecordContext<User, Fee>,
        input: &UpdateFee,
        update: laravel::model::UpdateBuilder<'_, Fee>,
    ) -> navis::Result<()> {
        READ.lock().unwrap().push((input.cap, input.floor, input.motto.clone()));
        update.await
    }
}

/// A picture, a colour and a time not everyone gets, beside a time everyone does.
#[model]
pub struct Slide {
    pub id: i64,
    pub name: String,
    pub photo: Option<String>,
    pub tint: Option<String>,
    pub shown_at: Timestamp,
    pub rehearsed_at: Option<Timestamp>,
}

#[laravel::input(fills = Slide)]
#[validate(anyone)]
pub struct SlideInput {
    pub name: String,
    pub shown_at: Timestamp,
    pub rehearsed_at: Option<Timestamp>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Move {
    pub shown_at: Timestamp,
    pub rehearsed_at: Option<Timestamp>,
}

/// The times the slides' action read.
static MOVED: std::sync::Mutex<Vec<(Timestamp, Option<Timestamp>)>> = std::sync::Mutex::new(Vec::new());

pub struct Slides;

#[navis::resource(input = SlideInput)]
impl Resource for Slides {
    type Model = Slide;

    fn table(table: Table<Slide>) -> Table<Slide> {
        table
            .column(Slide::name)
            .column(Slide::photo)
            .image()
            .allowed(admins)
            .round()
            .column(Slide::tint)
            .swatch()
            .allowed(admins)
    }

    fn form(form: Form<Slide>) -> Form<Slide> {
        form.field(Slide::rehearsed_at).allowed(admins)
    }

    fn view(view: RecordView<Slide>) -> RecordView<Slide> {
        view.detail(Slide::name)
            .detail(Slide::photo)
            .image()
            .round()
            .allowed(admins)
            .detail(Slide::tint)
            .swatch()
            .allowed(admins)
    }

    fn actions(actions: Actions<Slide>) -> Actions<Slide> {
        actions.row(Action::replicate()).row(Action::new("Move").run(
            async |_: RecordContext<User, Slide>, to: Move| {
                MOVED.lock().unwrap().push((to.shown_at, to.rehearsed_at));
                Ok(Done::default())
            },
        ))
    }
}

/// Lists that name a column not everyone gets, and that are sorted by it.
#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Home")
        .add(RecordList::<Sales>::new())
        .add(
            RecordList::<Sales>::new()
                .columns((Sale::number, Sale::margin_cents, Sale::grade, Sale::buyer))
                .default_sort(Sale::margin_cents, Direction::Descending),
        )
        // The order comes from the table, whose column this list leaves out.
        .add(RecordList::<Sales>::new().columns((Sale::number,)))
        .add(RecordList::<Sales>::new().columns((Sale::grade,))))
}

/// The values only an admin gets.
const SECRETS: [&str; 14] = [
    "one@buyers.test",
    "two@buyers.test",
    "Nordic Steel",
    "Baltic Rope",
    "Whale of a lead",
    "70123",
    "701.23",
    "70456",
    "42777",
    "grade-alpha",
    "grade-beta",
    "pin-5511",
    "tag-hush",
    "receipt-of-one",
];

/// The names of what only an admin gets.
const NAMES: [&str; 12] = [
    "margin_cents",
    "sales_sum",
    "supplier",
    "grade",
    "discount",
    "\"pin\"",
    "name=\"tags",
    "name=\"labels",
    "labels",
    "receipt",
    "Margin",
    "Secrets",
];

/// What `response` says, its numbers without the marks between their digits.
fn said(response: &TestResponse) -> String {
    response.text().replace(',', "")
}

/// What the page says beside the menu, which names the resources.
fn main_part(text: &str) -> &str {
    text.find("id=\"content\"").map_or(text, |at| &text[at..])
}

/// The text around the first `found` in `text`, for a failure short enough to read.
fn around<'a>(text: &'a str, found: &str) -> String {
    let at = text.find(found).unwrap_or(0);
    let before: Vec<&'a str> = text[..at].lines().rev().take(3).collect();
    let after: Vec<&'a str> = text[at..].lines().take(3).collect();
    format!(
        "{}\n{}",
        before.into_iter().rev().collect::<Vec<_>>().join("\n"),
        after.join("\n")
    )
}

#[track_caller]
fn clean(response: &TestResponse, what: &str) {
    let text = said(response);
    // Not the request's id: its random digits may come out as a secret's.
    let mut headers = response.headers().clone();
    headers.remove("x-request-id");
    let headers = format!("{headers:?}");
    for secret in SECRETS.iter().chain(&["Hush label"]) {
        assert!(
            !text.contains(secret),
            "{what} says {secret}: {}",
            around(&text, secret)
        );
        assert!(
            !headers.contains(secret),
            "{what} says {secret} in its headers: {headers}"
        );
    }
}

/// The application with three sales, whose margins go 1, 3, 2 by size, and a clerk.
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("buyers", |table| {
                        table.id();
                        table.string("name");
                        table.string("email");
                    })
                    .await?;
                tx.schema()
                    .create("suppliers", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("leads", |table| {
                        table.id();
                        table.string("title");
                        table.string("subject");
                    })
                    .await?;
                tx.schema()
                    .create("labels", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("sales", |table| {
                        table.id();
                        table.string("number");
                        table.big_integer("buyer_id");
                        table.big_integer("supplier_id").nullable();
                        table.big_integer("lead_id").nullable();
                        table.big_integer("margin_cents").default(0);
                        table.big_integer("discount_cents").nullable();
                        table.string("grade").nullable();
                        table.string("grade_note").nullable();
                        table.text("pin").nullable();
                        table.json("tags");
                        table.string("receipt").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("label_sale", |table| {
                        table.big_integer("label_id");
                        table.big_integer("sale_id");
                    })
                    .await?;
                tx.schema()
                    .create("sales_archive", |table| {
                        table.id();
                        table.string("number");
                        table.string("grade").nullable();
                        table.string("remark").nullable();
                        table.string("clue").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("slides", |table| {
                        table.id();
                        table.string("name");
                        table.string("photo").nullable();
                        table.string("tint").nullable();
                        table.timestamp("shown_at");
                        table.timestamp("rehearsed_at").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("fees", |table| {
                        table.id();
                        table.string("name");
                        table.big_integer("cap").nullable();
                        table.big_integer("floor").default(0);
                    })
                    .await
            })
            .await?;
            for (name, email) in [("Ada", "one@buyers.test"), ("Bo", "two@buyers.test")] {
                create!(Buyer { name, email }).await?;
            }
            for name in ["Nordic Steel", "Baltic Rope"] {
                create!(Supplier { name }).await?;
            }
            create!(Lead {
                title: "Whale of a lead",
                subject: "Spring fair"
            })
            .await?;
            create!(Label { name: "Hush label" }).await?;
            for (number, buyer, margin, grade) in [
                ("S-1", 1, 7_012_399, "grade-alpha"),
                ("S-2", 2, 11, "grade-beta"),
                ("S-3", 1, 7_045_600, "grade-beta"),
            ] {
                let sale = create!(Sale {
                    number,
                    buyer_id: buyer,
                    supplier_id: 1 + i64::from(margin == 11),
                    lead_id: 1,
                    margin_cents: margin,
                    discount_cents: 42_777,
                    grade,
                    grade_note: "grade-alpha only",
                    pin: "pin-5511".to_owned(),
                    tags: Json(vec!["tag-hush".to_owned()]),
                    receipt: "sales/receipt-of-one.pdf",
                })
                .await?;
                sale.labels().attach([1_i64]).await?;
            }
            create!(Archived {
                number: "A-1",
                grade: "grade-alpha",
                remark: "tag-hush",
                clue: "pin-5511",
            })
            .await?;
            create!(Slide {
                name: "Harbour",
                photo: "slides/photo-of-one.png",
                tint: "#a1b2c3",
                shown_at: moment("2026-03-04T05:06:07Z"),
                rehearsed_at: moment("2026-03-01T08:09:10Z"),
            })
            .await?;
            create!(Fee {
                name: "Tow",
                cap: 70_123,
                floor: 42_777,
            })
            .await?;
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

fn moment(text: &str) -> Timestamp {
    text.parse().expect("a moment")
}

async fn sale(app: &Application, id: i64) -> laravel::Result<(Sale, Vec<i64>)> {
    app.scope(async || {
        let sale = Sale::find(id).await?.expect("the sale");
        let labels = sale
            .labels()
            .query()
            .get()
            .await?
            .iter()
            .map(|label| label.id)
            .collect();
        Ok((sale, labels))
    })
    .await
}

/// The numbers of the sales a page shows, in order, each once.
fn order(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for at in text.match_indices("S-").map(|(at, _)| &text[at..at + 3]) {
        if at.ends_with(['1', '2', '3']) && !found.contains(&at) {
            found.push(at);
        }
    }
    found
}

/// Every address that could show what is kept back, and what of it an admin reads there.
async fn no_page_tells_what_is_kept_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let _disk = app.scope(async || storage::fake("public")).await?;
    for (address, seen) in [
        ("/admin", "grade-alpha"),
        ("/admin/sales", "one@buyers.test"),
        ("/admin/sales", "Nordic Steel"),
        ("/admin/sales", "7012399"),
        ("/admin/sales", "Hush label"),
        ("/admin/sales", "Whale of a lead"),
        ("/admin/sales/export", "grade-alpha"),
        ("/admin/sales/1", "grade-alpha"),
        ("/admin/sales/1", "tag-hush"),
        ("/admin/sales/1/edit", "pin-5511"),
        ("/admin/sales/1/edit", "It is grade-alpha already"),
        ("/admin/sales/1/edit", "42777"),
        ("/admin/sales/1/edit", "receipt-of-one"),
        ("/admin/sales/create", "Nordic Steel"),
        ("/admin/sales/create?replicate=1", "grade-alpha"),
        ("/admin/sales/actions/reprice?records%5B%5D=1", "grade-alpha"),
        ("/admin/buyers", "one@buyers.test"),
        ("/admin/buyers/export", "14057999"),
        ("/admin/buyers/1", "grade-alpha"),
        ("/admin/related/buyers/1/sales", "grade-alpha"),
        ("/admin/archive/1", "grade-alpha"),
        ("/admin/archive/1", "tag-hush"),
        ("/admin/archive/1", "pin-5511"),
        ("/admin/fees", "70123"),
        ("/admin/fees/1", "70123"),
        ("/admin/fees/1", "42777"),
        ("/admin/fees/1/edit", "70123"),
    ] {
        let shown = app.get(address).acting_as(&admin).await;
        shown.assert_ok();
        // A lead has the title everyone gets, for an admin too.
        let text = said(&shown);
        if seen == "Whale of a lead" {
            assert!(!text.contains(seen) && text.contains("Spring fair"), "{address}");
        } else {
            assert!(text.contains(seen), "an admin doesn't read {seen} at {address}");
        }

        let kept = app.get(address).acting_as(&clerk).await;
        kept.assert_ok();
        clean(&kept, address);
        if (address.contains("sales") && !address.contains("actions")) || address == "/admin" {
            let text = kept.text();
            let text = main_part(&text);
            for name in NAMES {
                let own_address = address.contains("related") && name == "sales_sum";
                assert!(
                    own_address || !text.contains(name),
                    "{address} names {name}: {}",
                    around(text, name)
                );
            }
        }
    }
    // The archive's form edits what its table keeps back: a rule is about the place it is on.
    app.get("/admin/archive/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("name=\"grade\"")
        .assert_dont_see("name=\"remark\"");
    Ok(())
}

/// The order of the rows and which of them are there say a value as well as a cell does.
async fn an_address_written_by_hand_tells_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let text = async |user: &User, address: &str| {
        let page = app.get(address).acting_as(user).await;
        page.assert_ok();
        page.text()
    };
    // The table's own order is by the margin: for a clerk by the newest.
    assert_eq!(order(&text(&admin, "/admin/sales").await), ["S-2", "S-1", "S-3"]);
    assert_eq!(order(&text(&clerk, "/admin/sales").await), ["S-3", "S-2", "S-1"]);
    for sort in ["margin_cents", "-margin_cents", "grade", "-grade", "buyer", "-buyer"] {
        let address = format!("/admin/sales?sort={sort}");
        assert_eq!(order(&text(&clerk, &address).await), ["S-3", "S-2", "S-1"], "{address}");
        let address = format!("/admin/sales/export?sort={sort}");
        assert_eq!(order(&text(&clerk, &address).await), ["S-3", "S-2", "S-1"], "{address}");
    }
    assert_eq!(
        order(&text(&admin, "/admin/sales?sort=-margin_cents").await),
        ["S-3", "S-1", "S-2"]
    );

    // A filter by it, set by hand, narrows nothing; one the user has still does.
    for filter in [
        "margin_cents=..20",
        "margin_cents%3Afrom=1&margin_cents%3Ato=20",
        "supplier=2",
        "labels=1",
        "lead=99",
    ] {
        for address in [
            format!("/admin/sales?{filter}"),
            format!("/admin/sales/export?{filter}"),
            format!("/admin/related/buyers/1/sales?{filter}"),
        ] {
            let of_clerk = text(&clerk, &address).await;
            assert!(of_clerk.contains("S-1") && of_clerk.contains("S-3"), "{address}");
            assert!(!of_clerk.contains("Clear filters"), "{address}");
        }
    }
    assert_eq!(order(&text(&admin, "/admin/sales?margin_cents=..20").await), ["S-2"]);
    assert_eq!(order(&text(&clerk, "/admin/sales?number=S-2").await), ["S-2"]);

    // A search finds only by what the user sees, in the table, in another's picker and in the panel.
    for term in ["grade-beta", "7012399", "Nordic", "Hush", "one%40buyers", "11"] {
        let address = format!("/admin/sales?search={term}");
        assert!(order(&text(&clerk, &address).await).is_empty(), "{address}");
        assert!(!order(&text(&admin, &address).await).is_empty(), "{address}");
        let address = format!("/admin/_search?q={term}&search={term}");
        assert!(order(&text(&clerk, &address).await).is_empty(), "{address}");
    }
    assert_eq!(order(&text(&clerk, "/admin/sales?search=S-2").await), ["S-2"]);
    for (user, found) in [(&admin, true), (&clerk, false)] {
        let options = app
            .get("/admin/pick/sales/lead_id?search=whale")
            .acting_as(user)
            .header("hx-request", "true")
            .await;
        options.assert_ok();
        assert_eq!(options.text().contains("Spring fair"), found);
    }
    let buyers = async |user: &User, address: &str| {
        let text = text(user, address).await;
        (text.contains("/admin/buyers/1\""), text.contains("/admin/buyers/2\""))
    };
    for sort in ["sales_sum_margin_cents", "-sales_sum_margin_cents", "email", "-email"] {
        let text = text(&clerk, &format!("/admin/buyers?sort={sort}")).await;
        assert!(
            text.find("/admin/buyers/2\"") < text.find("/admin/buyers/1\""),
            "{sort}"
        );
    }
    assert_eq!(buyers(&clerk, "/admin/buyers?search=one%40").await, (false, false));
    assert_eq!(buyers(&admin, "/admin/buyers?search=one%40").await, (true, false));
    Ok(())
}

/// The column manager offers what the user gets, whatever was kept in the browser before.
async fn the_column_manager_names_no_column_kept_back(connection: ConnectionConfig) -> laravel::Result<()> {
    const COOKIE: &str = "navis_columns_sales";
    let (app, admin, clerk) = shop(connection).await?;
    let choices = r#"{"visible":{"margin_cents":true},"order":["g:Secrets","c:margin_cents","c:lead","c:number"],"groups":{"g:Secrets":["c:grade"]}}"#;
    let kept = app
        .post("/admin/columns/sales")
        .acting_as(&admin)
        .form([("choices", choices)])
        .await;
    kept.assert_no_content();
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    app.get("/admin/sales")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_see("margin_cents")
        .assert_see("Secrets");
    let page = app.get("/admin/sales").acting_as(&clerk).cookie(COOKIE, &cookie).await;
    page.assert_ok()
        // The rest of the choice still holds.
        .assert_see_in_order(&["data-col=\"lead\"", "data-col=\"number\""]);
    clean(&page, "the table with another's choice");
    for name in ["margin_cents", "grade", "Secrets"] {
        assert!(!page.text().contains(name), "the column manager names {name}");
    }
    // Sent as a form, without the script.
    let sent = app
        .post("/admin/columns/sales")
        .acting_as(&clerk)
        .form([
            ("offered[]", "margin_cents"),
            ("shown[]", "margin_cents"),
            ("up", "c:grade"),
        ])
        .await;
    sent.assert_redirect();
    let cookie = sent.cookie(COOKIE).unwrap_or_default();
    assert!(
        !cookie.contains("margin_cents") && !cookie.contains("grade"),
        "{cookie}"
    );
    Ok(())
}

/// What a forged form sends besides its own fields.
const FORGED: [(&str, &str); 14] = [
    ("supplier_id", "2"),
    ("margin_cents", "lots"),
    ("discount_cents", "1"),
    ("grade", "forged"),
    ("grade_note", "forged"),
    ("pin", "0000"),
    ("tags[]", "forged"),
    ("labels[]", "1"),
    ("labels[]", "99"),
    ("_remove[]", "receipt"),
    ("_drop[]", "sales/receipt-of-one.pdf"),
    ("buyer_id", "1"),
    ("lead_id", "1"),
    ("back", "/admin/sales"),
];

async fn a_field_sent_anyway_is_neither_written_nor_wiped(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    let (before, _) = sale(&app, 1).await?;
    for number in ["S-1b", "S-1c"] {
        // Once with everything forged, once with nothing but the form's own fields.
        let mut sent = vec![("number", number), ("buyer_id", "1"), ("lead_id", "1")];
        if number == "S-1b" {
            sent.extend(FORGED);
        }
        app.post("/admin/sales/1")
            .acting_as(&clerk)
            .form(sent)
            .attach("receipt", Attachment::fake("forged.pdf", 1))
            .await
            .assert_redirect_to("/admin/sales");
        let (after, labels) = sale(&app, 1).await?;
        assert_eq!(after.number, number);
        assert_eq!(after.supplier_id, before.supplier_id);
        assert_eq!(after.margin_cents, before.margin_cents);
        assert_eq!(after.discount_cents, before.discount_cents);
        assert_eq!((&after.grade, &after.grade_note), (&before.grade, &before.grade_note));
        assert_eq!(after.pin.as_ref().map(|pin| pin.as_str()), Some("pin-5511"));
        assert_eq!(after.tags.0, ["tag-hush"]);
        assert_eq!(after.receipt, before.receipt);
        assert_eq!(labels, [1]);
    }
    let stored = app.scope(async || disk.directory_exists("sales").await).await?;
    assert!(!stored, "a file sent for a field the user isn't allowed is stored");

    // A new record gets nothing of it either.
    let mut sent = vec![("number", "S-4")];
    sent.extend(FORGED);
    app.post("/admin/sales")
        .acting_as(&clerk)
        .form(sent)
        .await
        .assert_redirect_to("/admin/sales");
    let (created, labels) = sale(&app, 4).await?;
    assert_eq!((created.supplier_id, created.margin_cents), (None, 0));
    assert_eq!(
        (created.discount_cents, created.grade, created.grade_note),
        (None, None, None)
    );
    assert!(created.pin.is_none() && created.tags.0.is_empty() && labels.is_empty());

    // Nor a copy of a record that has it.
    app.post("/admin/sales")
        .acting_as(&clerk)
        .form([("number", "S-5"), ("buyer_id", "1"), ("_replicate", "1")])
        .await
        .assert_redirect();
    assert_eq!(sale(&app, 5).await?.0.grade, None);

    // Whoever gets the fields still writes them.
    app.post("/admin/sales/1")
        .acting_as(&admin)
        .form([
            ("number", "S-1"),
            ("buyer_id", "1"),
            ("margin_cents", "5.00"),
            ("grade", "C"),
        ])
        .await
        .assert_redirect_to("/admin/sales");
    let (after, labels) = sale(&app, 1).await?;
    assert_eq!((after.margin_cents, after.grade.as_deref()), (500, Some("C")));
    assert_eq!((after.discount_cents, after.supplier_id), (None, None));
    assert!(labels.is_empty() && after.tags.0.is_empty());
    Ok(())
}

/// A form sent back with what is wrong holds neither the record's value nor the one forged.
async fn a_form_sent_back_tells_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = shop(connection).await?;
    let mut sent = vec![("number", "")];
    sent.extend(FORGED);
    for (address, form) in [
        ("/admin/sales/1", "/admin/sales/1/edit"),
        ("/admin/sales", "/admin/sales/create"),
    ] {
        // Without the script: through the session.
        let back = app.post(address).acting_as(&clerk).from(form).form(sent.clone()).await;
        back.assert_redirect_to(form);
        let old = back.session("_old_input").map(ToString::to_string).unwrap_or_default();
        for name in [
            "margin_cents",
            "discount_cents",
            "grade",
            "pin",
            "supplier_id",
            "tag-hush",
            "forged",
            "42777",
        ] {
            assert!(!old.contains(name), "the session keeps {name}: {old}");
        }
        let page = app.get(form).acting_as(&clerk).await;
        clean(&page, form);
        // With it, from a dialog and from the form's page.
        for target in ["nv-dialog-form", "nv-page-form"] {
            let again = app
                .post(address)
                .acting_as(&clerk)
                .header("hx-request", "true")
                .header("hx-target", target)
                .form(sent.clone())
                .await;
            again.assert_status(422);
            clean(&again, address);
            for name in ["margin_cents", "name=\"grade", "forged", "lots", "0000"] {
                assert!(!again.text().contains(name), "{address} says {name}");
            }
        }
        // As JSON.
        let json = app
            .post(address)
            .acting_as(&clerk)
            .header("accept", "application/json")
            .form(sent.clone())
            .await;
        json.assert_status(422);
        clean(&json, address);
    }
    // A step's "Next" says nothing of it.
    let next = app
        .post("/admin/sales")
        .acting_as(&clerk)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .header("precognition", "true")
        .header("precognition-validate-only", "margin_cents,grade")
        .form([("number", "S-9"), ("buyer_id", "1"), ("margin_cents", "lots")])
        .await;
    next.assert_no_content();
    Ok(())
}

/// The record's own value stands in for a field its struct can't do without; one that breaks a rule
/// is said of the form, without the field or its value.
async fn a_required_field_gets_the_records_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = shop(connection).await?;
    app.post("/admin/fees/1")
        .acting_as(&clerk)
        .form([("name", "Tug"), ("cap", "1"), ("floor", "11"), ("motto", "forged")])
        .await
        .assert_redirect_to("/admin/fees");
    let fee = async |id: i64| app.scope(async || Fee::find(id).await).await;
    let saved = fee(1).await?.expect("the fee");
    assert_eq!(
        (saved.name.as_str(), saved.cap, saved.floor),
        ("Tug", Some(70_123), 42_777)
    );
    let read = READ.lock().unwrap().clone();
    let own = (Some(70_123), 42_777, Some("pull together".to_owned()));
    assert!(read.contains(&own), "`update` reads the record's values: {read:?}");

    app.scope(async || {
        create!(Fee {
            name: "Odd",
            cap: 70_123,
            floor: 7
        })
        .await
    })
    .await?;
    let told = "a value you can&#039;t see here breaks one of its rules";
    let page = app
        .post("/admin/fees/2")
        .acting_as(&clerk)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form([("name", "Even")])
        .await;
    page.assert_status(422).assert_see(told);
    assert!(!page.text().to_lowercase().contains("floor"));
    clean(&page, "a fee that can't be saved");
    let back = app
        .post("/admin/fees/2")
        .acting_as(&clerk)
        .from("/admin/fees/2/edit")
        .form([("name", "Even")])
        .await;
    back.assert_redirect_to("/admin/fees/2/edit");
    let session = format!("{:?}{:?}", back.session("errors"), back.session("_old_input"));
    assert!(!session.contains("floor") && !session.contains("cap"), "{session}");
    assert_eq!(fee(2).await?.expect("the fee").name, "Odd");
    Ok(())
}

/// The addresses behind a field are as gone as the field.
async fn the_routes_of_a_field_are_gone_with_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    for address in [
        "/admin/pick/sales/supplier_id",
        "/admin/pick/sales/supplier_id?key=1",
        "/admin/pick/sales/labels",
        "/admin/pick/sales/filters/supplier",
        "/admin/pick/sales/filters/lead",
    ] {
        app.get(address).acting_as(&admin).await.assert_ok();
        let gone = app.get(address).acting_as(&clerk).await;
        gone.assert_not_found();
        clean(&gone, address);
    }
    for address in [
        "/admin/sales/fields/supplier_id/pick",
        "/admin/sales/1/fields/supplier_id/pick",
        "/admin/sales/fields/grade/best",
        "/admin/sales/1/fields/grade/best",
    ] {
        app.post(address).acting_as(&clerk).await.assert_not_found();
    }
    // A record created for the picker of a field the user isn't allowed isn't picked in it.
    for (user, picked) in [(&admin, true), (&clerk, false)] {
        let form = app
            .get("/admin/suppliers/create?pick_for=%2Fadmin%2Fsales%2Fcreate&pick_field=supplier_id")
            .acting_as(user)
            .await;
        form.assert_ok();
        assert_eq!(form.text().contains("name=\"_pick_for\""), picked);
    }
    // The draft kept while another field's record is chosen.
    let mut sent = vec![("number", "S-9")];
    sent.extend(FORGED);
    let choosing = app
        .post("/admin/sales/fields/lead_id/pick")
        .acting_as(&clerk)
        .form(sent.clone())
        .await;
    choosing.assert_redirect();
    let draft = choosing
        .session("navis.draft")
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(
        draft.contains("S-9") && !draft.contains("forged") && !draft.contains("0000"),
        "{draft}"
    );
    app.get("/admin/sales/create?_picked[grade]=forged&_picked[supplier_id]=1")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("forged")
        .assert_dont_see("Nordic Steel");

    // An action of a field the user has neither reads nor fills one they haven't.
    for address in ["/admin/sales/fields/number/echo", "/admin/sales/1/fields/number/echo"] {
        let ran = app
            .post(address)
            .acting_as(&clerk)
            .header("hx-request", "true")
            .header("hx-target", "nv-page-form")
            .form(sent.clone())
            .await;
        ran.assert_ok()
            .assert_see("saw nothing")
            .assert_dont_see("set-by-action");
        clean(&ran, address);
        let back = app.post(address).acting_as(&clerk).form(sent.clone()).await;
        let old = back.session("_old_input").map(ToString::to_string).unwrap_or_default();
        assert!(old.contains("saw nothing") && !old.contains("set-by-action"), "{old}");
    }
    Ok(())
}

/// A list that would tie a new record to its own through a field the user isn't allowed doesn't
/// create it for them.
async fn a_list_doesnt_fill_a_field_kept_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let link = "/admin/sales/create?via=suppliers%2F1%2Fsales";
    let of_buyer = "/admin/sales/create?via=buyers%2F1%2Fsales";
    for (user, offered) in [(&admin, true), (&clerk, false)] {
        let page = app.get("/admin/related/suppliers/1/sales").acting_as(user).await;
        assert_eq!(
            page.text().contains(link),
            offered,
            "{:?}",
            page.text().matches("create?").count()
        );
        let page = app.get("/admin/related/buyers/1/sales").acting_as(user).await;
        assert!(page.text().contains(of_buyer), "everyone gets the buyer's field");
    }
    app.get("/admin/sales/create?via=suppliers/1/sales")
        .acting_as(&clerk)
        .await
        .assert_not_found();
    app.post("/admin/sales")
        .acting_as(&clerk)
        .form([("number", "S-9"), ("buyer_id", "1"), ("_via", "suppliers/1/sales")])
        .await
        .assert_not_found();
    app.scope(async || {
        assert_eq!(Sale::query().count().await?, 3);
        Ok::<_, laravel::Error>(())
    })
    .await
}

/// The rule is asked once a request, however many rows there are, and what it refuses isn't read.
async fn a_rule_is_asked_once_a_request(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    app.scope(async || {
        for number in 0..15 {
            create!(Fee {
                name: format!("Fee {number}"),
                cap: number,
                floor: 20,
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    for user in [&admin, &clerk] {
        for address in ["/admin/fees?sort=cap&search=fee&counted=1", "/admin/fees/3?counted=1"] {
            ASKED.store(0, Ordering::Relaxed);
            app.get(address).acting_as(user).await.assert_ok();
            assert_eq!(ASKED.load(Ordering::Relaxed), 1, "{address}");
        }
    }
    // A column of related records that isn't there runs no query for them.
    let log = QueryLog::listen(&app).await;
    let (page, queries) = log.count(app.get("/admin/sales").acting_as(&clerk)).await;
    page.assert_ok();
    for table in ["suppliers", "labels", "buyers"] {
        let read: Vec<&String> = queries.iter().filter(|sql| sql.contains(table)).collect();
        assert!(read.is_empty(), "{table} is read: {read:?}");
    }
    Ok(())
}

/// A picture's address is asked for and sent only where the picture shows, and a colour nowhere else.
async fn a_picture_kept_back_leaves_no_address(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let _disk = app.scope(async || storage::fake("public")).await?;
    for address in ["/admin/slides", "/admin/slides/1"] {
        app.get(address)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("photo-of-one.png")
            .assert_see("#a1b2c3");
        app.get(address)
            .acting_as(&clerk)
            .await
            .assert_ok()
            .assert_see("Harbour")
            .assert_dont_see("photo-of-one")
            .assert_dont_see("photo")
            .assert_dont_see("a1b2c3")
            .assert_dont_see("tint");
    }
    Ok(())
}

/// A time comes back as its box shows it, and the panel gives it the record's seconds again: never
/// one the user isn't allowed, whose sent value says nothing.
async fn a_time_kept_back_is_compared_with_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let slide = async |id: i64| {
        let slide = app.scope(async || Slide::find(id).await).await?;
        Ok::<_, laravel::Error>(slide.expect("the slide"))
    };
    let (shown, rehearsed) = (moment("2026-03-04T05:06:07Z"), moment("2026-03-01T08:09:10Z"));
    // As the boxes show them, on the panel's clock in Kyiv.
    let boxes = [("shown_at", "2026-03-04T07:06"), ("rehearsed_at", "2026-03-01T10:09")];
    let page = app.get("/admin/slides/1/edit").acting_as(&clerk).await;
    page.assert_ok()
        .assert_see("2026-03-04T07:06")
        .assert_dont_see("rehearsed");
    for sent in [boxes[1].1, "2020-01-01T00:00", "soon"] {
        app.post("/admin/slides/1")
            .acting_as(&clerk)
            .form([("name", "Harbour"), boxes[0], ("rehearsed_at", sent)])
            .await
            .assert_redirect_to("/admin/slides");
        let saved = slide(1).await?;
        assert_eq!((saved.shown_at, saved.rehearsed_at), (shown, Some(rehearsed)), "{sent}");
    }

    // A copy, with nothing left out and with a column left out.
    for (except, shown_then) in [("", shown), ("shown_at,rehearsed_at", moment("2026-03-04T05:06:00Z"))] {
        let address = format!("/admin/slides/create?replicate=1&except={except}");
        let form = app.get(&address).acting_as(&clerk).await;
        form.assert_ok().assert_dont_see("2026-03-01");
        let copied = |user| {
            app.post("/admin/slides").acting_as(user).form([
                ("name", "Copy"),
                boxes[0],
                boxes[1],
                ("_replicate", "1"),
                ("_except", except),
            ])
        };
        copied(&clerk).await.assert_redirect();
        let newest = app.scope(async || Slide::query().count().await).await?;
        let copy = slide(i64::try_from(newest).expect("few slides")).await?;
        assert_eq!((copy.shown_at, copy.rehearsed_at), (shown_then, None), "{except}");
    }
    copied_by_an_admin_keeps_its_seconds(&app, &admin, boxes, rehearsed).await?;

    // An action's own field of that name is empty for them, and gets what they typed.
    let of_action = app
        .get("/admin/slides/actions/move?records%5B%5D=1")
        .acting_as(&clerk)
        .await;
    of_action
        .assert_ok()
        .assert_see("2026-03-04T07:06")
        .assert_dont_see("2026-03-01");
    for (user, read) in [(&admin, rehearsed), (&clerk, moment("2026-03-01T08:09:00Z"))] {
        MOVED.lock().unwrap().clear();
        app.post("/admin/slides/actions/move")
            .acting_as(user)
            .form([("records[]", "1"), ("_run", "1"), boxes[0], boxes[1]])
            .await
            .assert_redirect();
        assert_eq!(*MOVED.lock().unwrap(), [(shown, Some(read))]);
    }
    Ok(())
}

async fn copied_by_an_admin_keeps_its_seconds(
    app: &Application,
    admin: &User,
    boxes: [(&str, &str); 2],
    rehearsed: Timestamp,
) -> laravel::Result<()> {
    app.post("/admin/slides")
        .acting_as(admin)
        .form([("name", "Full copy"), boxes[0], boxes[1], ("_replicate", "1")])
        .await
        .assert_redirect();
    let copy = app
        .scope(async || Slide::query().filter(Slide::name.eq("Full copy")).first().await)
        .await?;
    assert_eq!(copy.and_then(|copy| copy.rehearsed_at), Some(rehearsed));
    Ok(())
}

on_each_database! {
    a_picture_kept_back_leaves_no_address => "navis_allowed_pictures",
    a_time_kept_back_is_compared_with_nothing => "navis_allowed_times",
    no_page_tells_what_is_kept_back => "navis_allowed_pages",
    an_address_written_by_hand_tells_nothing => "navis_allowed_address",
    the_column_manager_names_no_column_kept_back => "navis_allowed_manager",
    a_field_sent_anyway_is_neither_written_nor_wiped => "navis_allowed_forged",
    a_form_sent_back_tells_nothing => "navis_allowed_sent_back",
    a_required_field_gets_the_records_value => "navis_allowed_required",
    the_routes_of_a_field_are_gone_with_it => "navis_allowed_routes",
    a_list_doesnt_fill_a_field_kept_back => "navis_allowed_lists",
    a_rule_is_asked_once_a_request => "navis_allowed_once",
}
