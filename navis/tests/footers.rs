//! What stands under a table's columns: worked out over every record the list finds and no other,
//! the same on every database, and never for who doesn't get the column.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder};
use laravel::model::{BelongsToMany, HasMany, create, model};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime};
use navis::block::RecordList;
use navis::{
    Currency, Direction, Form, Numerical, Page, PageContext, PageSize, Panel, RecordView, Relations, Resource, Table,
};
use serde::{Deserialize, Serialize};
use support::{QueryLog, User, app_with, on_each_database};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Newtype)]
pub struct Points(i32);

impl Numerical for Points {}

#[model]
pub struct Firm {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub bills: HasMany<Bill>,
}

#[model]
pub struct Label {
    pub id: i64,
    pub name: String,
    #[belongs_to_many(table = "bill_labels")]
    pub bills: BelongsToMany<Bill>,
}

#[model]
pub struct Bill {
    pub id: i64,
    pub name: String,
    pub firm_id: i64,
    pub total_cents: i64,
    pub weight: Option<Decimal>,
    pub length: f64,
    pub thin: f32,
    pub points: Points,
    pub is_paid: bool,
    pub note: Option<String>,
    pub due_on: Option<Date>,
    pub local_at: DateTime,
    pub sent_at: Timestamp,
    pub margin_cents: i64,
    pub hidden_from_all: bool,
}

#[laravel::input(fills = Bill)]
#[validate(anyone)]
pub struct BillInput {
    pub total_cents: i64,
}

pub struct Bills;

#[navis::resource(input = BillInput)]
impl Resource for Bills {
    type Model = Bill;

    fn query(query: Builder<Bill>, _user: &User) -> Builder<Bill> {
        query.filter(Bill::hidden_from_all.eq(false))
    }

    fn form(form: Form<Bill>) -> Form<Bill> {
        form.field(Bill::total_cents).money_minor(Currency::USD)
    }

    fn table(table: Table<Bill>) -> Table<Bill> {
        table
            .column(Bill::name)
            .searchable()
            .footer_count()
            .column(Bill::total_cents)
            .money_minor(Currency::USD)
            .editable()
            .sortable()
            .footer_sum()
            .footer_avg()
            .footer_range()
            .footer_count()
            .column(Bill::weight)
            .numeric(2)
            .footer_sum()
            .footer_avg()
            .footer_range()
            .footer_count()
            .column(Bill::length)
            .footer_sum()
            .footer_avg()
            .footer_range()
            .column(Bill::thin)
            .footer_sum()
            .footer_range()
            .column(Bill::points)
            .footer_sum()
            .footer_range()
            .column(Bill::is_paid)
            .footer_count()
            .column(Bill::note)
            .column(Bill::due_on)
            .footer_range()
            .column(Bill::local_at)
            .footer_range()
            .column(Bill::sent_at)
            .date()
            .footer_range()
            .column(Bill::margin_cents)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .footer_sum()
            .filter(Bill::is_paid)
            .tab("Large", Bill::total_cents.ge(1_000))
            .default_sort(Bill::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(50)])
            .per_page(PageSize::Rows(2))
            .export_csv()
    }
}

pub struct Firms;

#[navis::resource(relations(bills))]
impl Resource for Firms {
    type Model = Firm;

    fn view(view: RecordView<Firm>) -> RecordView<Firm> {
        view.detail(Firm::name)
    }

    fn relations(relations: Relations<Firm>) -> Relations<Firm> {
        relations.list(Firm::bills)
    }
}

pub struct Labels;

#[navis::resource(relations(bills))]
impl Resource for Labels {
    type Model = Label;

    fn relations(relations: Relations<Label>) -> Relations<Label> {
        relations.list(Label::bills)
    }
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    let paid = RecordList::<Bills>::new()
        .query(|bills| bills.filter(Bill::is_paid.eq(true)))
        .columns((Bill::name, Bill::total_cents))
        .per_page(PageSize::Rows(1));
    Ok(Page::new("Home")
        .add(paid.clone())
        .add(paid.without_footers())
        .add(RecordList::<Bills>::new().without_footers()))
}

async fn books(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(connection, change).await?;
    let clerk = app
        .scope(async || {
            db::transaction(async |tx| {
                let schema = tx.schema();
                schema
                    .create("firms", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("labels", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("bill_labels", |table| {
                        table.big_integer("label_id");
                        table.big_integer("bill_id");
                    })
                    .await?;
                tx.schema()
                    .create("bills", |table| {
                        table.id();
                        table.string("name");
                        table.big_integer("firm_id");
                        table.big_integer("total_cents");
                        table.decimal("weight", 12, 3).nullable();
                        table.double("length");
                        table.float("thin").precision(24);
                        table.integer("points");
                        table.boolean("is_paid");
                        table.string("note").nullable();
                        table.date("due_on").nullable();
                        table.date_time("local_at");
                        table.timestamp("sent_at");
                        table.big_integer("margin_cents");
                        table.boolean("hidden_from_all");
                    })
                    .await
            })
            .await?;
            create!(Firm { name: "Alder" }).await?;
            create!(Firm { name: "Birch" }).await?;
            let label = create!(Label { name: "Rush" }).await?;
            // Totals 10.01, 20.00, 0.50, 7.00, and a fifth that the resource's query keeps back.
            let bills = [
                (1, 1_001, Some("1.100"), 0.1, true),
                (1, 2_000, None, 0.2, false),
                (1, 50, Some("2.250"), 0.3, true),
                (2, 700, Some("0.500"), 0.4, false),
                (1, 900_000, Some("900"), 900.0, true),
            ];
            for (at, (firm, cents, weight, length, paid)) in bills.into_iter().enumerate() {
                let at = i64::try_from(at)?;
                let bill = create!(Bill {
                    name: format!("B-{}", at + 1),
                    firm_id: firm,
                    total_cents: cents,
                    weight: weight.map(str::parse::<Decimal>).transpose()?,
                    length: length,
                    thin: 1.5_f32,
                    points: Points(i32::try_from(at + 1)?),
                    is_paid: paid,
                    due_on: (at != 1).then(|| laravel::time::civil::date(2026, 3, 1 + at as i8)),
                    local_at: laravel::time::civil::date(2026, 3, 1 + at as i8).at(9, 30, 0, 0),
                    sent_at: format!("2026-04-0{}T10:00:00Z", at + 1).parse::<Timestamp>()?,
                    margin_cents: 11_i64,
                    hidden_from_all: at == 4,
                })
                .await?;
                if at != 3 {
                    label.bills().attach(bill.id).await?;
                }
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                password: "secret-password",
                is_admin: false,
                is_clerk: true,
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

/// What stands under the column `name` of `page`: each footer's name and value.
fn under(page: &TestResponse, name: &str) -> Vec<String> {
    let text = page.text();
    let Some((_, foot)) = text.split_once("<tfoot>") else {
        return Vec::new();
    };
    let foot = foot.split("</tfoot>").next().unwrap();
    let Some((_, cell)) = foot.split_once(&format!("data-col=\"{name}\"")) else {
        return Vec::new();
    };
    let cell = cell.split("</td>").next().unwrap();
    cell.split("<span class=\"nv-total\">").skip(1).map(words).collect()
}

/// The text of `html` without its tags, each run of spaces as one.
fn words(html: &str) -> String {
    let parts = html
        .split('<')
        .map(|part| part.split_once('>').map_or(part, |(_, text)| text));
    parts
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn they_are_over_every_record_the_list_finds(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = books(connection, |panel| panel).await?;
    let page = app.get("/admin/bills").acting_as(&admin).await;
    page.assert_ok().assert_see("B-2").assert_dont_see("B-3");
    // 3751 cents over 4 records, whatever the page of two shows.
    assert_eq!(
        under(&page, "total_cents"),
        ["Sum $37.51", "Average $9.38", "Range $0.50 – $20.00", "Count 4"]
    );
    assert_eq!(
        under(&page, "weight"),
        ["Sum 3.85", "Average 1.28", "Range 0.50 – 2.25", "Count 3"],
        "an empty weight is left out, not counted as nothing"
    );
    assert_eq!(under(&page, "length"), ["Sum 1", "Average 0.25", "Range 0.1 – 0.4"]);
    assert_eq!(under(&page, "thin"), ["Sum 6", "Range 1.5"]);
    assert_eq!(under(&page, "points"), ["Sum 10", "Range 1 – 4"]);
    assert_eq!(under(&page, "name"), ["Count 4"]);
    assert_eq!(under(&page, "is_paid"), ["Yes 2"]);
    assert!(under(&page, "note").is_empty());
    assert_eq!(under(&page, "due_on"), ["Range Mar 1, 2026 – Mar 4, 2026"]);
    assert_eq!(under(&page, "sent_at"), ["Range Apr 1, 2026 – Apr 4, 2026"]);
    // A short range, such as two prices, stays on one line.
    assert!(
        page.text()
            .contains("<span class=\"nv-total-value is-short\"><span>$0.50 –</span> <span>$20.00</span>")
    );
    let local = under(&page, "local_at").concat();
    assert!(
        local.contains("Mar 1, 2026") && local.contains("Mar 4, 2026"),
        "{local}"
    );

    let sums = async |address: &str| {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok();
        under(&page, "total_cents").first().cloned()
    };
    for (address, sum) in [
        ("/admin/bills?page=2", "Sum $37.51"),
        ("/admin/bills?search=B-3", "Sum $0.50"),
        ("/admin/bills?is_paid=yes", "Sum $10.51"),
        ("/admin/bills?tab=large", "Sum $30.01"),
        ("/admin/bills?tab=large&is_paid=no", "Sum $20.00"),
        ("/admin/related/firms/1/bills", "Sum $30.51"),
        ("/admin/related/firms/2/bills", "Sum $7.00"),
        ("/admin/related/labels/1/bills", "Sum $30.51"),
    ] {
        assert_eq!(sums(address).await.as_deref(), Some(sum), "{address}");
    }
    let none = app.get("/admin/bills?search=nothing").acting_as(&admin).await;
    none.assert_ok().assert_dont_see("<tfoot>");
    Ok(())
}

async fn a_list_on_a_page_has_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = books(connection, |panel| panel).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok().assert_see("B-1");
    assert_eq!(page.text().matches("<tfoot>").count(), 1, "the other two go without");
    assert_eq!(
        under(&page, "total_cents")[..2],
        ["Sum $10.51", "Average $5.26"],
        "over the two paid ones, of which it shows one"
    );
    assert!(under(&page, "weight").is_empty(), "not a column the list names");
    Ok(())
}

async fn they_take_the_place_of_the_count(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = books(connection, |panel| panel).await?;
    let log = QueryLog::listen(&app).await;
    let (page, queries) = log.count(app.get("/admin/bills").acting_as(&admin)).await;
    page.assert_ok().assert_see("of 4 results");
    let adding: Vec<&String> = queries.iter().filter(|sql| sql.contains("sum(")).collect();
    assert_eq!(adding.len(), 1, "{queries:#?}");
    let counting = queries.iter().filter(|sql| sql.contains("count(*)")).count();
    assert_eq!(counting, 2, "with the footers, and for the other tab: {queries:#?}");
    Ok(())
}

async fn who_does_not_get_the_column_gets_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = books(connection, |panel| panel).await?;
    let page = app.get("/admin/bills").acting_as(&admin).await;
    assert_eq!(under(&page, "margin_cents"), ["Sum 44"]);
    let log = QueryLog::listen(&app).await;
    for address in ["/admin/bills", "/admin/related/firms/1/bills", "/admin"] {
        let (page, queries) = log.count(app.get(address).acting_as(&clerk)).await;
        page.assert_ok().assert_dont_see("margin_cents").assert_see("<tfoot>");
        let asked = queries
            .iter()
            .any(|sql| sql.contains("sum(") && sql.contains("margin_cents"));
        assert!(!asked, "{queries:#?}");
    }
    Ok(())
}

async fn a_changed_cell_changes_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = books(connection, |panel| panel).await?;
    let saved = app
        .post("/admin/bills/1/_cells/total_cents")
        .acting_as(&admin)
        .form([("value", "110.01"), ("back", "/admin/bills?is_paid=yes")])
        .await;
    saved.assert_redirect_to("/admin/bills?is_paid=yes");
    let page = app.get("/admin/bills?is_paid=yes").acting_as(&admin).await;
    assert_eq!(under(&page, "total_cents")[0], "Sum $110.51");
    Ok(())
}

on_each_database! {
    they_are_over_every_record_the_list_finds => "navis_footers_found",
    a_list_on_a_page_has_them => "navis_footers_page",
    they_take_the_place_of_the_count => "navis_footers_query",
    who_does_not_get_the_column_gets_none => "navis_footers_allowed",
    a_changed_cell_changes_them => "navis_footers_cell",
}
