//! `navis::testing`: the helpers an application tests its panel with send what a browser sends, and
//! a failed assertion says what the page had and points at the test's own line.
mod support;

use std::panic::AssertUnwindSafe;

use laravel::config::database::ConnectionConfig;
use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use navis::testing::{PanelTest, PanelTesting};
use navis::{
    Action, ActionName, Actions, Currency, Done, Form, PageContext, PageSize, Place, RecordContext, Resource, RowForm,
    Table,
};
use support::{User, app, on_each_database, sqlite};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Placed,
    Paid,
    Shipped,
}

#[model]
pub struct Client {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Sale {
    pub id: i64,
    pub number: String,
    pub client_id: i64,
    pub stage: Stage,
    pub total_cents: i64,
    #[default]
    pub margin_cents: i64,
    pub placed_at: Timestamp,
    pub note: Option<String>,
    pub gift: bool,
    pub scan: Option<String>,
    #[belongs_to]
    pub client: BelongsTo<Client>,
    #[has_many]
    pub lines: HasMany<SaleLine>,
}

#[model]
pub struct SaleLine {
    pub id: i64,
    pub sale_id: i64,
    pub what: String,
    pub price_cents: i64,
    pub boxed: bool,
}

/// Clerks see the sales; admins change them, but not a shipped one.
pub struct SalePolicy;

#[laravel::auth::policy]
impl SalePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _sale: &Sale) -> bool {
        true
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, sale: &Sale) -> bool {
        user.is_admin && sale.stage != Stage::Shipped
    }
    pub fn delete(user: &User, _sale: &Sale) -> bool {
        user.is_admin
    }
}

#[laravel::input(fills = Client)]
#[validate(anyone)]
#[derive(navis::Fields)]
struct StoreClient {
    #[validate(required)]
    name: String,
}

struct Clients;

#[navis::resource(input = StoreClient)]
impl Resource for Clients {
    type Model = Client;
}

struct SaleLines;

#[navis::resource]
impl Resource for SaleLines {
    type Model = SaleLine;
    const IN_MENU: bool = false;
}

#[laravel::input(fills = SaleLine)]
#[derive(serde::Serialize)]
pub struct StoreSaleLine {
    #[fill(skip)]
    pub id: Option<i64>,
    #[validate(required)]
    pub what: String,
    pub price_cents: i64,
    pub boxed: bool,
}

#[laravel::input(fills = Sale)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreSale {
    #[validate(required, max_length(10))]
    pub number: String,
    pub client_id: i64,
    pub stage: Stage,
    pub total_cents: i64,
    pub placed_at: Timestamp,
    pub note: Option<String>,
    pub gift: bool,
    #[fill(skip)]
    pub scan: Option<UploadedFile>,
    #[fill(skip)]
    pub lines: Vec<StoreSaleLine>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Reprice {
    #[validate(required)]
    pub reason: String,
}

#[laravel::input(fills = Sale)]
#[validate(anyone)]
pub struct Remark {
    pub note: Option<String>,
}

pub const SHIP: ActionName<Sales> = ActionName::new("ship");
pub const CANCEL: ActionName<Sales> = ActionName::new("cancel");
pub const REPRICE: ActionName<Sales> = ActionName::new("reprice");
pub const REMARK: ActionName<Sales> = ActionName::new("remark");
pub const PACK: ActionName<Sales> = ActionName::new("pack");
pub const ARCHIVE: ActionName<Sales> = ActionName::new("archive");
pub const UNLISTED: ActionName<Sales> = ActionName::new("unlisted");

pub struct Sales;

#[navis::resource(input = StoreSale, files(scan), policy = SalePolicy, relations(client), rows(lines))]
impl Resource for Sales {
    type Model = Sale;

    async fn create(_cx: PageContext<User>) -> navis::Result<impl serde::Serialize> {
        Ok(serde_json::json!({ "stage": "placed", "total_cents": 500, "gift": true }))
    }

    fn table(table: Table<Sale>) -> Table<Sale> {
        table
            .column(Sale::number)
            .column(Sale::client)
            .show(Client::name)
            .column(Sale::total_cents)
            .money_minor(Currency::USD)
            .column(Sale::margin_cents)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .column(Sale::placed_at)
            .tab("Not paid", Sale::stage.eq(Stage::Placed))
            .filter(Sale::stage)
            .filter(Sale::client)
            .filter(Sale::lines)
            .filter(Sale::number)
            .filter(Sale::gift)
            .filter(Sale::total_cents)
            .filter(Sale::placed_at)
            .page_sizes([PageSize::Rows(10)])
    }

    fn form(form: Form<Sale>) -> Form<Sale> {
        form.field(Sale::number)
            .field(Sale::client)
            .field(Sale::total_cents)
            .money_minor(Currency::USD)
            .field(Sale::note)
            .textarea()
            .field(Sale::lines)
            .row(|line: RowForm<SaleLine, StoreSaleLine>| {
                line.field(SaleLine::what)
                    .field(SaleLine::price_cents)
                    .money_minor(Currency::USD)
                    .field(SaleLine::boxed)
            })
    }

    fn actions(actions: Actions<Sale>) -> Actions<Sale> {
        actions
            .row(
                Action::new(SHIP)
                    .allowed(|cx: &RecordContext<User, Sale>| cx.user().is_admin)
                    .run(async |cx: RecordContext<User, Sale>| {
                        let mut sale = cx.record().clone();
                        sale.update().stage(Stage::Shipped).await?;
                        Ok(Done::notice(format!("{} is on its way", sale.number)))
                    }),
            )
            .row(
                Action::new(CANCEL)
                    .confirm("Cancel it?")
                    .run(async |cx: RecordContext<User, Sale>| {
                        cx.record().clone().delete().await?;
                        Ok(Done::notice("Cancelled"))
                    }),
            )
            .row(
                Action::new(REPRICE).run(async |_: RecordContext<User, Sale>, _: Reprice| Ok(Done::notice("Repriced"))),
            )
            .row(
                Action::new(REMARK)
                    .confirm("Say it?")
                    .run(async |cx: RecordContext<User, Sale>, input: Remark| {
                        let said = input.note.as_deref().unwrap_or("nothing");
                        Ok(Done::notice(format!("{} said of {}", said, cx.record().number)))
                    }),
            )
            .row(
                Action::new(PACK)
                    .confirm("Pack it?")
                    .run(async |_: RecordContext<User, Sale>, _: Remark| Ok(Done::notice("Packed")))
                    .open_in(Place::Page),
            )
            .bulk(
                Action::new(ARCHIVE)
                    .confirm("Archive them?")
                    .run_many(async |sales: Vec<Sale>| Ok(Done::notice(format!("{} archived", sales.len())))),
            )
    }
}

/// A page only admins open.
#[navis::page(allowed = admins)]
async fn figures(_cx: PageContext<User>) -> navis::Result<navis::Page> {
    Ok(navis::Page::new("Figures"))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

/// The shop of these tests as `admin` and as a clerk see it.
struct Shop {
    app: Application,
    admin: PanelTest,
    clerk: PanelTest,
    casey: Client,
    /// Placed, of $120, on the 2nd of May, with a lamp and a bulb on it.
    placed: Sale,
    /// Paid, of $45, on the 20th of May, a gift.
    paid: Sale,
    /// Shipped, of $9.99, in June.
    shipped: Sale,
}

async fn shop(connection: ConnectionConfig) -> laravel::Result<Shop> {
    let (app, admin, _) = app(connection).await?;
    let sale = async |number: &str, client: i64, stage, total_cents: i64, placed_at: &str, gift: bool| {
        create!(Sale {
            number: number.to_owned(),
            client_id: client,
            stage,
            total_cents,
            margin_cents: total_cents / 2,
            placed_at: placed_at.parse::<Timestamp>()?,
            note: None,
            gift,
            scan: None,
        })
        .await
    };
    let (clerk, casey, placed, paid, shipped) = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("clients", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("sales", |table| {
                        table.id();
                        table.string("number");
                        table.big_integer("client_id");
                        table.string("stage");
                        table.big_integer("total_cents");
                        table.big_integer("margin_cents").default(0);
                        table.timestamp("placed_at");
                        table.text("note").nullable();
                        table.boolean("gift").default(false);
                        table.string("scan").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("sale_lines", |table| {
                        table.id();
                        table.big_integer("sale_id");
                        table.string("what");
                        table.big_integer("price_cents");
                        table.boolean("boxed");
                    })
                    .await
            })
            .await?;
            let clerk = create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            let casey = create!(Client { name: "Casey" }).await?;
            let robin = create!(Client { name: "Robin" }).await?;
            let placed = sale("A-1", casey.id, Stage::Placed, 12_000, "2026-05-02T09:00:00Z", false).await?;
            let paid = sale("A-2", robin.id, Stage::Paid, 4_500, "2026-05-20T09:00:00Z", true).await?;
            let shipped = sale("A-3", robin.id, Stage::Shipped, 999, "2026-06-10T09:00:00Z", false).await?;
            for (what, price_cents, boxed) in [("Lamp", 11_000, true), ("Bulb", 1_000, false)] {
                create!(SaleLine {
                    sale_id: placed.id,
                    what,
                    price_cents,
                    boxed
                })
                .await?;
            }
            Ok::<_, laravel::Error>((clerk, casey, placed, paid, shipped))
        })
        .await?;
    Ok(Shop {
        admin: app.panel_as(&admin),
        clerk: app.panel_as(&clerk),
        app,
        casey,
        placed,
        paid,
        shipped,
    })
}

impl Shop {
    /// `sale` as the database has it now, with its lines: what each is, its price and whether it
    /// is boxed.
    async fn now(&self, sale: &Sale) -> laravel::Result<(Sale, Vec<(String, i64, bool)>)> {
        self.app
            .scope(async || {
                let sale = Sale::find_or_fail(sale.id).await?;
                let lines = sale.lines().order_by(SaleLine::id).get().await?;
                let lines = lines.into_iter().map(|line| (line.what, line.price_cents, line.boxed));
                Ok((sale, lines.collect()))
            })
            .await
    }
}

/// What a failed assertion or request says.
async fn message(failing: impl Future<Output = ()>) -> String {
    let outcome = caught(failing).await;
    let panic = outcome.expect_err("it has to fail");
    match panic.downcast::<String>() {
        Ok(text) => *text,
        Err(panic) => (*panic.downcast::<&str>().expect("a message")).to_owned(),
    }
}

/// Runs `future` to its end or its panic.
async fn caught(future: impl Future<Output = ()>) -> Result<(), Box<dyn std::any::Any + Send>> {
    let mut future = std::pin::pin!(future);
    std::future::poll_fn(
        move |cx| match std::panic::catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
            Ok(std::task::Poll::Pending) => std::task::Poll::Pending,
            Ok(std::task::Poll::Ready(())) => std::task::Poll::Ready(Ok(())),
            Err(panic) => std::task::Poll::Ready(Err(panic)),
        },
    )
    .await
}

on_each_database! {
    a_list_is_narrowed_as_its_table_says => "navis_testing_list",
    a_form_sends_what_it_holds_and_what_it_is_filled_with => "navis_testing_form",
    an_action_is_run_and_its_question_answered => "navis_testing_action",
}

async fn a_list_is_narrowed_as_its_table_says(connection: ConnectionConfig) -> laravel::Result<()> {
    let shop = shop(connection).await?;
    let (placed, paid, shipped) = (&shop.placed, &shop.paid, &shop.shipped);
    let list = || shop.admin.list::<Sales>();

    list().await.assert_shows([placed, paid, shipped]).assert_ok();
    for tab in ["not-paid", "Not paid"] {
        list()
            .tab(tab)
            .await
            .assert_shows([placed])
            .assert_missing([paid, shipped]);
    }
    list().tab("All").await.assert_shows([placed, paid, shipped]);

    let stages = [Stage::Placed, Stage::Paid];
    list()
        .filter(Sale::stage, stages)
        .await
        .assert_shows([placed, paid])
        .assert_missing([shipped]);
    list()
        .filter(Sale::number, ["A-2"])
        .await
        .assert_shows([paid])
        .assert_missing([placed, shipped]);
    list()
        .filter(Sale::gift, [false])
        .await
        .assert_shows([placed, shipped])
        .assert_missing([paid]);
    list()
        .filter(Sale::client, [&shop.casey])
        .await
        .assert_shows([placed])
        .assert_missing([paid, shipped]);
    list()
        .filter(Sale::lines, [true])
        .await
        .assert_shows([placed])
        .assert_missing([paid, shipped]);
    // In cents, as the column holds them.
    list()
        .filter(Sale::total_cents, 999..=4_500)
        .await
        .assert_shows([paid, shipped])
        .assert_missing([placed]);
    list()
        .filter(Sale::total_cents, 4_501..)
        .await
        .assert_shows([placed])
        .assert_missing([paid, shipped]);
    let may = date(2026, 5, 1)..=date(2026, 5, 31);
    list()
        .filter(Sale::placed_at, may)
        .await
        .assert_shows([placed, paid])
        .assert_missing([shipped]);
    list()
        .tab("not-paid")
        .filter(Sale::stage, [Stage::Paid])
        .await
        .assert_missing([placed, paid, shipped])
        .assert_ok();

    shop.clerk
        .list::<Sales>()
        .await
        .assert_shows([placed])
        .assert_column_missing(Sale::margin_cents);
    let said = message(async {
        list().await.assert_column_missing(Sale::margin_cents);
    });
    assert!(
        said.await
            .contains("has the column `margin_cents`; its columns are `number`, `client`, `total_cents`")
    );
    Ok(())
}

async fn a_form_sends_what_it_holds_and_what_it_is_filled_with(connection: ConnectionConfig) -> laravel::Result<()> {
    let shop = shop(connection).await?;
    let panel = &shop.admin;

    // Untouched, it changes nothing: hidden fields, boxes that aren't ticked, rows and money.
    panel
        .edit::<Sales>(&shop.placed)
        .await
        .assert_saved()
        .assert_notice("Saved");
    let (sale, lines) = shop.now(&shop.placed).await?;
    assert_eq!(
        (sale.total_cents, sale.gift, sale.placed_at),
        (12_000, false, shop.placed.placed_at)
    );
    assert_eq!(
        lines,
        [("Lamp".to_owned(), 11_000, true), ("Bulb".to_owned(), 1_000, false)]
    );

    let disk = shop.app.scope(async || laravel::storage::fake("public")).await?;
    let moment: Timestamp = "2026-07-01T21:30:00Z".parse()?;
    panel
        .edit::<Sales>(&shop.placed)
        .fill(StoreSale::total_cents, 12_345)
        .fill(StoreSale::placed_at, moment)
        .fill(StoreSale::stage, Stage::Paid)
        .fill(StoreSale::gift, true)
        .fill(StoreSale::note, "Call \"first\"\n& ring")
        .await
        .assert_saved();
    let (sale, lines) = shop.now(&shop.placed).await?;
    assert_eq!(
        (sale.total_cents, sale.placed_at, sale.stage, sale.gift),
        (12_345, moment, Stage::Paid, true)
    );
    assert_eq!(sale.note.as_deref(), Some("Call \"first\"\n& ring"));
    assert_eq!(lines.len(), 2, "the rows it wasn't given stay");

    panel
        .edit::<Sales>(&shop.placed)
        .fill(StoreSale::note, None::<String>)
        .await
        .assert_saved();
    let (sale, _) = shop.now(&shop.placed).await?;
    assert_eq!(sale.note, None);

    let id = shop
        .app
        .scope(async || SaleLine::query().order_by(SaleLine::id).first().await)
        .await?;
    let line = |id, what: &str, price_cents, boxed| StoreSaleLine {
        id,
        what: what.into(),
        price_cents,
        boxed,
    };
    let rows = vec![
        line(id.map(|line| line.id), "Lamp", 9_950, false),
        line(None, "Cord", 100, true),
    ];
    panel
        .edit::<Sales>(&shop.placed)
        .fill(StoreSale::lines, rows)
        .await
        .assert_saved();
    let (_, lines) = shop.now(&shop.placed).await?;
    assert_eq!(
        lines,
        [("Lamp".to_owned(), 9_950, false), ("Cord".to_owned(), 100, true)]
    );

    // What `create` starts a new record with is sent too.
    panel
        .create::<Sales>()
        .fill(StoreSale::number, "B-1")
        .fill(StoreSale::client_id, shop.casey.id)
        .fill(StoreSale::placed_at, moment)
        .fill(StoreSale::scan, Attachment::from_data("scanned", "b-1.txt"))
        .await
        .assert_saved();
    let sale = shop
        .app
        .scope(async || Sale::query().order_by(Sale::id.desc()).first().await)
        .await?;
    let sale = sale.expect("the sale created");
    assert_eq!((sale.number.as_str(), sale.total_cents, sale.gift), ("B-1", 500, true));
    let scan = sale.scan.expect("the file is sent");
    shop.app.scope(async || disk.assert_exists(&scan).await).await;

    // The rules are the struct's own, and a refused form saves nothing.
    panel
        .create::<Sales>()
        .fill(StoreSale::number, "far too long")
        .await
        .assert_invalid(&["number", "client_id"]);
    shop.clerk
        .create::<Sales>()
        .fill(StoreSale::number, "C-1")
        .await
        .assert_forbidden();
    let shipped = panel.edit::<Sales>(&shop.shipped).fill(StoreSale::number, "C-2").await;
    shipped.assert_forbidden();
    Ok(())
}

async fn an_action_is_run_and_its_question_answered(connection: ConnectionConfig) -> laravel::Result<()> {
    let shop = shop(connection).await?;
    let panel = &shop.admin;

    panel
        .run_on(ARCHIVE, [&shop.paid, &shop.placed])
        .await
        .assert_notice("2 archived");

    shop.clerk.run(SHIP, &shop.paid).await.assert_forbidden();
    assert_eq!(shop.now(&shop.paid).await?.0.stage, Stage::Paid);
    panel
        .run(SHIP, &shop.paid)
        .await
        .assert_notice("A-2 is on its way")
        .assert_redirect();
    assert_eq!(shop.now(&shop.paid).await?.0.stage, Stage::Shipped);

    panel
        .run(REMARK, &shop.placed)
        .await
        .assert_notice("nothing said of A-1");
    panel.run(PACK, &shop.placed).await.assert_notice("Packed");
    panel
        .run(REPRICE, &shop.placed)
        .await
        .assert_invalid(&["reason"])
        .assert_unprocessable();

    panel.run(CANCEL, &shop.placed).await.assert_notice("Cancelled");
    panel.list::<Sales>().await.assert_missing([&shop.placed]);
    panel.run(CANCEL, &shop.placed).await.assert_not_found();
    Ok(())
}

#[tokio::test]
async fn pages_open_at_their_own_addresses() -> laravel::Result<()> {
    let shop = shop(sqlite()).await?;
    shop.admin.visit::<figures>().await.assert_ok().assert_see("Figures");
    shop.clerk.visit::<figures>().await.assert_forbidden();
    shop.admin
        .record::<Sales>(&shop.placed)
        .await
        .assert_ok()
        .assert_see("A-1");
    Ok(())
}

#[tokio::test]
async fn a_failed_assertion_says_what_the_page_had() -> laravel::Result<()> {
    let shop = shop(sqlite()).await?;
    let panel = &shop.admin;
    let (placed, paid) = (&shop.placed, &shop.paid);

    let said = message(async {
        panel.list::<Sales>().tab("not-paid").await.assert_shows([placed, paid]);
    });
    assert_eq!(said.await, "Navis: the list of `Sales` doesn't show `2`; it shows `1`");
    let said = message(async {
        panel.list::<Sales>().await.assert_missing([placed]);
    });
    assert_eq!(
        said.await,
        "Navis: the list of `Sales` shows `1`, which should be missing; it shows `3`, `2`, `1`"
    );
    let said = message(async {
        shop.clerk.list::<Clients>().await.assert_missing([&shop.casey]);
    });
    assert!(said.await.starts_with("Navis: the list of `Clients` shows `1`"));
    let said = message(async {
        panel.create::<Sales>().await.assert_saved();
    });
    let said = said.await;
    assert!(
        said.starts_with("Navis: expected the form to be saved\n\n  the answer is 302 Found, to "),
        "{said}"
    );
    assert!(said.contains("`number`: "), "{said}");
    let said = message(async {
        panel.edit::<Sales>(placed).await.assert_invalid(&["number"]);
    });
    let said = said.await;
    assert!(
        said.starts_with("Navis: expected the form to refuse `number`"),
        "{said}"
    );
    assert!(said.contains("notice: Saved"), "{said}");
    let said = message(async {
        panel.run(SHIP, paid).await.assert_notice("lost");
    });
    assert!(said.await.ends_with("notice: A-2 is on its way"));
    Ok(())
}

#[tokio::test]
async fn a_list_of_several_pages_proves_nothing_missing() -> laravel::Result<()> {
    let shop = shop(sqlite()).await?;
    shop.app
        .scope(async || {
            for at in 0..30 {
                create!(Client {
                    name: format!("Client {at}")
                })
                .await?;
            }
            Ok::<_, laravel::Error>(())
        })
        .await?;
    let said = message(async {
        shop.admin.list::<Clients>().await.assert_missing([&shop.casey]);
    });
    let said = said.await;
    assert!(said.contains("the list goes on to others"), "{said}");
    Ok(())
}

/// What the panel doesn't have stops the test at its own line.
#[tokio::test]
async fn a_word_the_panel_does_not_know_stops_the_test() -> laravel::Result<()> {
    let shop = shop(sqlite()).await?;
    let panel = &shop.admin;

    let line = line!() + 2;
    let said = message(async {
        let _ = panel.list::<Sales>().tab("unpaid").await;
    });
    assert_eq!(
        said.await,
        format!(
            "Navis: the table of `Sales` has no tab `unpaid`; its tabs are `not-paid`\n\nat {}:{line}:23",
            file!()
        )
    );
    let said = message(async {
        let _ = panel.list::<Sales>().filter(Sale::note, ["x"]).await;
    });
    assert!(
        said.await
            .contains("has no filter `note`; its filters are `stage`, `client`")
    );
    let said = message(async {
        let _ = panel.list::<Sales>().filter(Sale::total_cents, [5]).await;
    });
    assert!(said.await.contains("asks for a range in its filter `total_cents`"));
    let said = message(async {
        let _ = panel.run(ARCHIVE, &shop.placed).await;
    });
    assert!(
        said.await
            .contains("`Sales` has no row action `archive`; a bulk action runs with `run_on`")
    );
    let said = message(async {
        let _ = panel.run(UNLISTED, &shop.placed).await;
    });
    assert!(said.await.contains("has no row action `unlisted`"));
    Ok(())
}
