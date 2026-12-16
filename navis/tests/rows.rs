//! A has-many in `rows(..)`: its records written by the parent's form, all or nothing. Rows are
//! matched again as they are saved, only a record the form showed is deleted, and a row nobody
//! changed isn't written.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::crypt::Encrypted;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, UpdateBuilder, create, model};
use laravel::prelude::Request;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::Time;
use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
use navis::{Action, Actions, Form, PageContext, RecordContext, Resource, RowForm, Table};
use support::{QueryLog, User, app, on_each_database};

#[model]
pub struct Invoice {
    pub id: i64,
    pub number: String,
    #[default]
    pub billed: bool,
    /// How many things its lines held when it was saved last.
    #[default]
    pub things: i64,
    /// An item given with it.
    pub extra_id: Option<i64>,
    #[belongs_to]
    pub extra: BelongsTo<Option<Item>>,
    #[has_many]
    pub lines: HasMany<Line>,
}

#[model(table = "invoice_lines")]
pub struct Line {
    pub id: i64,
    pub invoice_id: i64,
    pub item_id: i64,
    pub quantity: i32,
    #[default]
    pub gift: bool,
    pub packed: Option<Time>,
    #[serde(skip)]
    pub code: Option<Encrypted<String>>,
    /// Never in the form.
    pub note: Option<String>,
    pub barcode: Option<String>,
    #[default]
    pub place: i32,
    /// Out of everyone's sight.
    #[default]
    pub secret: bool,
    #[belongs_to]
    pub invoice: BelongsTo<Invoice>,
    #[belongs_to]
    pub item: BelongsTo<Item>,
}

#[model]
pub struct Item {
    pub id: i64,
    pub name: String,
    #[default]
    pub retired: bool,
}

#[laravel::input(fills = Line)]
#[derive(navis::Fields)]
pub struct StoreLine {
    #[fill(skip)]
    pub id: Option<i64>,
    #[validate(exists(Item::id))]
    pub item_id: i64,
    #[validate(min_value(1))]
    pub quantity: i32,
    pub gift: bool,
    pub packed: Option<Time>,
    pub code: Option<String>,
    pub note: Option<String>,
    pub barcode: Option<String>,
}

#[laravel::input(fills = Invoice)]
pub struct StoreInvoice {
    #[validate(required)]
    pub number: String,
    #[fill(skip)]
    #[validate(required, max_items(5))]
    pub lines: Vec<StoreLine>,
}

impl ValidatesRequest for StoreInvoice {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    /// Each row's barcode is its own: taken by another record, not by the row's.
    async fn rules(&self, _request: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(self.lines.iter().enumerate().fold(rules, |rules, (at, line)| {
            rules.field(
                format!("lines.{at}.barcode"),
                [Rule::unique(Line::barcode).ignore(line.id)],
            )
        }))
    }
}

pub struct Invoices;

#[navis::resource(input = StoreInvoice, rows(lines(position = Line::place)))]
impl Resource for Invoices {
    type Model = Invoice;

    fn table(table: Table<Invoice>) -> Table<Invoice> {
        table.column(Invoice::number).editable().column(Invoice::things)
    }

    fn form(form: Form<Invoice>) -> Form<Invoice> {
        form.tab("Invoice")
            .field(Invoice::number)
            .tab("Lines")
            .field(Invoice::lines)
            .label("What is in it")
            .row(|line: RowForm<Line, StoreLine>| {
                line.field(Line::item)
                    .options(|items: Builder<Item>| items.filter(Item::retired.eq(false)))
                    .label("Item")
                    .field(Line::quantity)
                    .label("Qty")
                    .field(StoreLine::gift)
                    .field(Line::packed)
                    .field(Line::code)
                    .field(Line::barcode)
            })
    }

    fn actions(actions: Actions<Invoice>) -> Actions<Invoice> {
        actions.row(Action::replicate())
    }

    /// Gets the whole input, its rows too.
    async fn update(
        _cx: RecordContext<User, Invoice>,
        input: &StoreInvoice,
        update: UpdateBuilder<'_, Invoice>,
    ) -> navis::Result<()> {
        let things: i64 = input.lines.iter().map(|line| i64::from(line.quantity)).sum();
        update.set(Invoice::things, things).await
    }
}

/// Clerks don't add lines, don't change big ones and don't delete the biggest.
pub struct LinePolicy;

#[laravel::auth::policy]
impl LinePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _line: &Line) -> bool {
        true
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, line: &Line) -> bool {
        user.is_admin || line.quantity < 50
    }
    pub fn delete(user: &User, line: &Line) -> laravel::auth::Access {
        if user.is_admin || line.quantity < 50 {
            laravel::auth::Access::allow()
        } else {
            laravel::auth::Access::deny("Ask the warehouse first.")
        }
    }
}

pub struct Lines;

#[navis::resource(policy = LinePolicy, relations(item))]
impl Resource for Lines {
    type Model = Line;
    const IN_MENU: bool = false;

    fn query(query: Builder<Line>, _user: &User) -> Builder<Line> {
        query.filter(Line::secret.eq(false))
    }

    fn title(line: &Line) -> String {
        format!("Line {}", line.id)
    }
}

pub struct Items;

#[navis::resource]
impl Resource for Items {
    type Model = Item;
}

/// The same invoices, whose form shows the lines of a billed one only, and to admins alone.
pub struct Drafts;

#[laravel::input(fills = Invoice)]
#[validate(anyone)]
pub struct StoreDraft {
    pub number: String,
    pub billed: bool,
    pub extra_id: Option<i64>,
    #[fill(skip)]
    #[validate(required)]
    pub lines: Vec<StoreLine>,
}

#[navis::resource(input = StoreDraft, relations(extra), rows(lines))]
impl Resource for Drafts {
    type Model = Invoice;

    fn form(form: Form<Invoice>) -> Form<Invoice> {
        form.field(Invoice::number)
            .field(Invoice::billed)
            .field(Invoice::lines)
            .visible_when(Invoice::billed, true)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }
}

/// The tables; items 1 to 3, the third retired; an invoice with four lines: 2, 3 and 70 things,
/// and a secret one; another invoice with a line. An admin and a clerk.
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("invoices", |table| {
                        table.id();
                        table.string("number");
                        table.boolean("billed").default(false);
                        table.big_integer("things").default(0);
                        table.big_integer("extra_id").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("items", |table| {
                        table.id();
                        table.string("name");
                        table.boolean("retired").default(false);
                    })
                    .await?;
                tx.schema()
                    .create("invoice_lines", |table| {
                        table.id();
                        table.foreign_id("invoice_id").constrained();
                        table.big_integer("item_id");
                        table.integer("quantity");
                        table.boolean("gift").default(false);
                        table.time("packed").nullable();
                        table.text("code").nullable();
                        table.string("note").nullable();
                        table.string("barcode").nullable().unique();
                        table.integer("place").default(0);
                        table.boolean("secret").default(false);
                    })
                    .await
            })
            .await?;
            for (name, retired) in [("Rope", false), ("Anchor", false), ("Sextant", true)] {
                create!(Item { name, retired }).await?;
            }
            for number in ["A-1", "B-2"] {
                create!(Invoice { number }).await?;
            }
            for (invoice_id, quantity, secret) in [
                (1, 2, false),
                (1, 3, false),
                (1, 70, false),
                (1, 9, true),
                (2, 5, false),
            ] {
                let line = create!(Line {
                    invoice_id,
                    item_id: 1 + i64::from(quantity == 3) * 2,
                    quantity,
                    gift: quantity == 2,
                    packed: Some("10:20:30".parse::<Time>()?),
                    code: Some(format!("code {quantity}")),
                    note: Some(format!("note {quantity}")),
                    barcode: Some(format!("bar-{quantity}")),
                    place: quantity,
                    secret,
                });
                line.await?;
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

type Sent = Vec<(String, String)>;

/// A form sent with the records `shown` and the `rows`, each its fields.
fn sent(shown: &[i64], rows: &[&[(&str, &str)]]) -> Sent {
    let mut sent: Sent = vec![("number".into(), "A-1".into())];
    sent.extend(shown.iter().map(|key| ("_shown[lines][]".into(), key.to_string())));
    for (at, row) in rows.iter().enumerate() {
        sent.extend(
            row.iter()
                .map(|(name, value)| (format!("lines[{at}][{name}]"), (*value).to_owned())),
        );
    }
    sent
}

/// The row of the line with this key and quantity as its form sends it unchanged.
fn own<'a>(key: &'a str, quantity: &'a str, boxes: &'a [String; 3]) -> Vec<(&'a str, &'a str)> {
    vec![
        ("id", key),
        ("item_id", if quantity == "3" { "3" } else { "1" }),
        ("quantity", quantity),
        ("gift", if quantity == "2" { "1" } else { "0" }),
        ("packed", &boxes[0]),
        ("code", &boxes[1]),
        ("barcode", &boxes[2]),
    ]
}

fn boxes(quantity: &str) -> [String; 3] {
    ["10:20".into(), format!("code {quantity}"), format!("bar-{quantity}")]
}

async fn send(app: &Application, user: &User, path: &str, form: Sent) -> TestResponse {
    app.post(path)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .acting_as(user)
        .form(form)
        .await
}

/// The lines of the first invoice: key, item, quantity, place, note.
async fn lines(app: &Application) -> laravel::Result<Vec<(i64, i64, i32, i32, Option<String>)>> {
    let lines = app
        .scope(async || {
            Line::query()
                .filter(Line::invoice_id.eq(1))
                .order_by(Line::id)
                .get()
                .await
        })
        .await?;
    Ok(lines
        .into_iter()
        .map(|line| (line.id, line.item_id, line.quantity, line.place, line.note))
        .collect())
}

fn note(quantity: i32) -> Option<String> {
    Some(format!("note {quantity}"))
}

async fn the_form_shows_the_lines_the_user_sees(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let page = app
        .get("/admin/invoices/1/edit")
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    for part in [
        "What is in it",
        r#"<input type="hidden" name="_shown[lines][]" value="1">"#,
        r#"<input type="hidden" name="lines[0][id]" value="1">"#,
        r#"name="lines[1][quantity]" id="nv-field-lines-1-quantity" value="3""#,
        r#"type="time" name="lines[0][packed]" id="nv-field-lines-0-packed" value="10:20""#,
        r#"value="code 2""#,
        r#"name="lines[0][gift]" id="nv-field-lines-0-gift" value="1" checked"#,
        // Retired since: this row keeps it, and no other offers it.
        r#"<option value="3" selected>Sextant</option>"#,
        r#"name="lines[__index__][item_id]""#,
        r#"data-repeat-most="5""#,
        r#"name="lines[0][_remove]""#,
        "Move up",
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    assert_eq!(page.matches(">Sextant<").count(), 1);
    for hidden in [
        "code 9",
        "note 2",
        r#"value="4""#,
        "lines[0][place]",
        "lines[0][invoice_id]",
    ] {
        assert!(!page.contains(hidden), "{hidden}");
    }
    // Two more fit, so two empty rows wait for who has no script.
    assert_eq!(page.matches(r#"name="lines[100"#).count() / 7, 2);

    // The clerk adds nothing, and the big line only shows: no code, no buttons.
    let page = app
        .get("/admin/invoices/1/edit")
        .acting_as(&clerk)
        .await
        .text()
        .to_owned();
    assert!(page.contains("code 2") && !page.contains("code 70") && page.contains("••••••••"));
    assert!(!page.contains("data-repeat-add=") && !page.contains("lines[100000]"));
    assert_eq!(page.matches(r#"data-repeat-remove="""#).count(), 2);

    // The record's own page shows them to read, and nobody reads a code there.
    let page = app.get("/admin/invoices/1").acting_as(&admin).await.text().to_owned();
    assert!(
        page.contains("What is in it") && page.contains("Sextant") && !page.contains("code 2"),
        "{page}"
    );
    // A form for a new record starts with none.
    let page = app
        .get("/admin/invoices/create")
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    assert!(!page.contains("lines[0]") && page.contains("lines[__index__]"));
    Ok(())
}

async fn rows_are_changed_created_and_deleted_together(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let log = QueryLog::listen(&app).await;
    let (two, three, seventy) = (boxes("2"), boxes("3"), boxes("70"));

    // Nothing changed: nothing of a line is written, and every digit stays.
    let before = app.scope(async || Line::query().order_by(Line::id).get().await).await?;
    let rows = [own("1", "2", &two), own("2", "3", &three), own("3", "70", &seventy)];
    let rows: Vec<&[(&str, &str)]> = rows.iter().map(Vec::as_slice).collect();
    let (answer, queries) = log
        .count(send(&app, &admin, "/admin/invoices/1", sent(&[1, 2, 3], &rows)))
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let written = |queries: &[String]| {
        let write = |sql: &&String| {
            let sql = sql.to_lowercase();
            sql.contains("invoice_lines") && !sql.trim_start().starts_with("select")
        };
        queries.iter().filter(write).count()
    };
    assert_eq!(written(&queries), 0, "{queries:#?}");
    let after = app.scope(async || Line::query().order_by(Line::id).get().await).await?;
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
    // The handler saw every row.
    let things = app.scope(async || Invoice::find_or_fail(1).await).await?.things;
    assert_eq!(things, 75);

    // The first changed, the second removed, one added at the end; the secret one stays.
    let mut first = own("1", "2", &two);
    first[2].1 = "4";
    let last = own("3", "70", &seventy);
    let new = [
        ("item_id", "2"),
        ("quantity", "6"),
        ("gift", "1"),
        ("note", "not the form's"),
    ];
    let form = sent(&[1, 2, 3], &[&first, &last, &new]);
    let (answer, queries) = log.count(send(&app, &admin, "/admin/invoices/1", form)).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(written(&queries), 3, "{queries:#?}");
    assert_eq!(
        lines(&app).await?,
        [
            (1, 1, 4, 2, note(2)),
            (3, 1, 70, 70, note(70)),
            (4, 1, 9, 9, note(9)),
            (6, 2, 6, 71, None),
        ]
    );
    let first = app.scope(async || Line::find_or_fail(1).await).await?;
    assert_eq!(first.packed.map(|time| time.to_string()).as_deref(), Some("10:20:30"));
    assert_eq!(first.code.as_deref().map(String::as_str), Some("code 2"));

    // The last first: only its neighbours' places change.
    let answer = send(
        &app,
        &admin,
        "/admin/invoices/1",
        sent(&[1, 3, 6], &[&[("id", "6")], &[("id", "1")], &[("id", "3")]]),
    )
    .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let places: Vec<(i64, i32)> = lines(&app).await?.iter().map(|line| (line.0, line.3)).collect();
    assert_eq!(places, [(1, 72), (3, 73), (4, 9), (6, 71)]);

    // A new invoice with its lines, and none without one.
    let mut form = sent(
        &[],
        &[
            &[("item_id", "1"), ("quantity", "1")],
            &[("item_id", "2"), ("quantity", "2")],
        ],
    );
    form[0].1 = "C-3".into();
    assert_eq!(send(&app, &admin, "/admin/invoices", form).await.status(), 200);
    let made = app
        .scope(async || {
            Line::query()
                .filter(Line::invoice_id.eq(3))
                .order_by(Line::place)
                .get()
                .await
        })
        .await?;
    assert_eq!(
        made.iter().map(|line| (line.quantity, line.place)).collect::<Vec<_>>(),
        [(1, 1), (2, 2)]
    );
    assert_eq!(
        send(&app, &admin, "/admin/invoices", sent(&[], &[])).await.status(),
        422
    );
    Ok(())
}

/// A cell checked as the row is filled in: what isn't filled in yet isn't said to be missing.
async fn one_cell_of_a_row_is_checked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let rows: &[&[(&str, &str)]] = &[
        &[("id", "1"), ("item_id", "1"), ("quantity", "2")],
        &[("quantity", "0")],
    ];
    let check = |only: &'static str| {
        app.post("/admin/invoices/1")
            .acting_as(&admin)
            .header("precognition", "true")
            .header("precognition-validate-only", only)
            .form(sent(&[1, 2, 3], rows))
    };
    check("lines.0.quantity").await.assert_no_content();
    let wrong = check("lines.1.quantity").await;
    wrong.assert_unprocessable();
    let said: serde_json::Value = serde_json::from_str(&wrong.text()).unwrap();
    let said: Vec<&String> = said["errors"].as_object().unwrap().keys().collect();
    assert_eq!(said, ["lines.1.quantity"]);
    let wrong = check("lines").await;
    assert!(wrong.text().contains("lines.1.item_id"), "{}", wrong.text());
    Ok(())
}

async fn a_record_the_form_did_not_show_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let (two, three) = (boxes("2"), boxes("3"));
    let keys = async || -> laravel::Result<Vec<i64>> { Ok(lines(&app).await?.iter().map(|line| line.0).collect()) };

    // Shown before the third line was there.
    let rows = [own("1", "2", &two), own("2", "3", &three)];
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2], &[&rows[0], &rows[1]])).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(keys().await?, [1, 2, 3, 4]);

    // A script that sends rows and not what it showed, and one that doesn't speak of them.
    assert_eq!(
        send(&app, &admin, "/admin/invoices/1", sent(&[], &[&rows[0]]))
            .await
            .status(),
        200
    );
    assert_eq!(
        send(&app, &admin, "/admin/invoices/1", sent(&[], &[])).await.status(),
        200
    );
    assert_eq!(keys().await?, [1, 2, 3, 4]);
    // A record out of sight or of another invoice, though the form says it showed it.
    assert_eq!(
        send(&app, &admin, "/admin/invoices/1", sent(&[4, 5], &[&rows[0]]))
            .await
            .status(),
        200
    );
    assert_eq!(app.scope(async || Line::query().count().await).await?, 5);

    // A cell of the table, saved through the same form.
    let answer = app
        .post("/admin/invoices/1/_cells/number")
        .header("hx-request", "true")
        .acting_as(&admin)
        .form([("value", "A-9")])
        .await;
    assert_eq!(answer.status(), 204, "{}", answer.text());
    assert_eq!(keys().await?, [1, 2, 3, 4]);

    // Hidden by another field, whatever was sent with it; and not the clerk's to send at all.
    for (user, billed) in [(&admin, "0"), (&clerk, "0"), (&clerk, "1")] {
        let mut form = sent(&[1, 2, 3], &[&[("item_id", "1"), ("quantity", "8")]]);
        form.push(("billed".into(), billed.into()));
        let answer = send(&app, user, "/admin/drafts/1", form).await;
        assert_eq!(answer.status(), 200, "{billed} {}", answer.text());
        assert_eq!(keys().await?, [1, 2, 3, 4], "{billed}");
    }
    // In sight, the form deletes what it showed.
    let mut form = sent(&[1, 2, 3], &[&[("id", "1")]]);
    form.push(("billed".into(), "1".into()));
    let answer = send(&app, &admin, "/admin/drafts/1", form).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(keys().await?, [1, 4]);
    Ok(())
}

async fn what_is_wrong_is_said_at_its_row_and_nothing_is_written(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let before = lines(&app).await?;
    let (two, three) = (boxes("2"), boxes("3"));
    let (mut first, second) = (own("1", "2", &two), own("2", "3", &three));
    first[2].1 = "8";

    // Of another invoice, out of sight, gone, not a key, and one twice.
    for key in ["5", "4", "99", "x"] {
        let stray = [("id", key), ("item_id", "1"), ("quantity", "1")];
        let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2, 3], &[&first, &stray])).await;
        assert_eq!(answer.status(), 422, "{key}");
        let text = answer.text();
        assert!(text.contains(r#"id="nv-field-lines-1-error""#), "{key} {text}");
        assert!(text.contains("there any more. Remove it here"), "{key}");
        assert_eq!(lines(&app).await?, before, "{key}");
    }
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1], &[&first, &first])).await;
    assert_eq!(answer.status(), 422);
    assert!(answer.text().contains("This row is here twice"));
    // A new invoice has no records to take from another.
    let answer = send(&app, &admin, "/admin/invoices", sent(&[], &[&first])).await;
    assert_eq!(answer.status(), 422);
    assert_eq!(app.scope(async || Invoice::query().count().await).await?, 2);

    // The first row was removed, so the wrong one is the second sent: the third record.
    let wrong = [("id", "3"), ("item_id", "1"), ("quantity", "0")];
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2, 3], &[&second, &wrong])).await;
    assert_eq!(answer.status(), 422);
    let text = answer.text();
    for part in [
        r#"id="nv-field-lines-1-quantity-error""#,
        "The Qty field must be at least 1.",
        r##"<a href="#nv-field-lines-1-quantity">What is in it, row 2: Qty</a>"##,
        r#"name="lines[1][id]" value="3""#,
        // Still to be deleted once it is right, and not drawn again.
        r#"name="_shown[lines][]" value="1""#,
        // The tab of the row is open, the form sent from another.
        r#"class="nv-form-part is-active" role="tabpanel" id="nv-part-lines""#,
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains(r#"name="lines[2][id]""#));

    // Not offered: retired, and only a row that holds it already keeps it.
    let retired = [("item_id", "3"), ("quantity", "1")];
    let answer = send(
        &app,
        &admin,
        "/admin/invoices/1",
        sent(&[1, 2, 3], &[&second, &retired]),
    )
    .await;
    assert_eq!(answer.status(), 422);
    assert!(answer.text().contains(r#"id="nv-field-lines-1-item_id-error""#));
    assert!(!answer.text().contains(r#"id="nv-field-lines-0-item_id-error""#));

    // Unique: another row's barcode is taken, the row's own isn't.
    let taken = [("id", "1"), ("barcode", "bar-5")];
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2], &[&taken, &second])).await;
    assert_eq!(answer.status(), 422);
    assert!(answer.text().contains(r#"id="nv-field-lines-0-barcode-error""#));
    assert!(!answer.text().contains(r#"id="nv-field-lines-1-barcode-error""#));

    // Each record's own policy: the clerk changes a small one, not a big one, adds none and
    // deletes a big one no more than the policy lets.
    for (shown, row, said) in [
        (&[3][..], &[("id", "3"), ("quantity", "71")][..], "change this row"),
        (&[], &[("item_id", "1"), ("quantity", "1")], "add a row here"),
        (&[3], &[("id", "1")], "Line 3: Ask the warehouse first."),
    ] {
        let answer = send(&app, &clerk, "/admin/invoices/1", sent(shown, &[row])).await;
        assert_eq!(answer.status(), 422, "{said}");
        assert!(answer.text().contains(said), "{said}\n{}", answer.text());
        assert_eq!(lines(&app).await?, before, "{said}");
    }
    // What may not go is back in the form.
    let answer = send(&app, &clerk, "/admin/invoices/1", sent(&[1, 3], &[&[("id", "1")]])).await;
    assert!(answer.text().contains(r#"name="lines[1][id]" value="3""#));
    let answer = send(
        &app,
        &clerk,
        "/admin/invoices/1",
        sent(&[1], &[&[("id", "1"), ("quantity", "3")]]),
    )
    .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    Ok(())
}

async fn two_users_save_one_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let (two, three) = (boxes("2"), boxes("3"));
    // Both opened the form with the lines 1 and 2. One removes the second and adds one.
    let first = own("1", "2", &two);
    let answer = send(
        &app,
        &admin,
        "/admin/invoices/1",
        sent(
            &[1, 2, 3],
            &[&first, &[("id", "3")], &[("item_id", "2"), ("quantity", "6")]],
        ),
    )
    .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    // The other changed the second: it says the row is gone, and keeps what was typed.
    let mut second = own("2", "3", &three);
    second[2].1 = "33";
    let rows: [&[(&str, &str)]; 3] = [&first, &second, &[("id", "3")]];
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2, 3], &rows)).await;
    assert_eq!(answer.status(), 422);
    assert!(answer.text().contains(r#"id="nv-field-lines-1-quantity" value="33""#));
    // As a new row it goes in, and what the first user added stays.
    let rows: [&[(&str, &str)]; 3] = [&first, &[("item_id", "1"), ("quantity", "33")], &[("id", "3")]];
    let answer = send(&app, &admin, "/admin/invoices/1", sent(&[1, 2, 3], &rows)).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let quantities: Vec<i32> = lines(&app).await?.iter().map(|line| line.2).collect();
    assert_eq!(quantities, [2, 70, 9, 6, 33]);
    Ok(())
}

async fn without_the_script_rows_come_back_from_the_session(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let (two, three) = (boxes("2"), boxes("3"));
    let (mut first, mut second) = (own("1", "2", &two), own("2", "3", &three));
    first[2].1 = "0";
    second.push(("_remove", "1"));
    let form = sent(
        &[1, 2],
        &[
            &first,
            &second,
            &[("item_id", ""), ("quantity", ""), ("gift", "0")],
            &[("quantity", "7")],
        ],
    );
    let answer = app
        .post("/admin/invoices/1")
        .header("referer", "/admin/invoices/1/edit")
        .acting_as(&admin)
        .form(form)
        .await;
    assert_eq!(answer.status(), 302, "{}", answer.text());
    let page = app
        .get("/admin/invoices/1/edit")
        .with_cookies_from(&answer)
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    for part in [
        r#"id="nv-field-lines-0-quantity" value="0""#,
        // Not sent back from the session: the form takes it from the record again.
        r#"id="nv-field-lines-0-code" value="code 2""#,
        // The new row, after the blank one was dropped and the second removed.
        r#"id="nv-field-lines-1-quantity" value="7""#,
        r#"name="_shown[lines][]" value="2""#,
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    assert!(!page.contains(r#"name="lines[1][id]""#) && !page.contains(r#"name="lines[2][quantity]""#));
    // A box to remove one and a row typed in an empty one, saved.
    let mut form = sent(&[1, 2, 3], &[&own("1", "2", &two), &second, &[("id", "3")]]);
    form.push(("lines[100001][item_id]".into(), "2".into()));
    form.push(("lines[100001][quantity]".into(), "12".into()));
    form.push(("lines[100000][gift]".into(), "0".into()));
    let answer = app.post("/admin/invoices/1").acting_as(&admin).form(form).await;
    assert_eq!(answer.status(), 302);
    let quantities: Vec<i32> = lines(&app).await?.iter().map(|line| line.2).collect();
    assert_eq!(quantities, [2, 70, 9, 12]);
    Ok(())
}

async fn a_draft_keeps_the_rows_and_no_secret(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let (two, three) = (boxes("2"), boxes("3"));
    let (mut first, mut second) = (own("1", "2", &two), own("2", "3", &three));
    first[2].1 = "8";
    second[5].1 = "typed just now";
    second.push(("_remove", "0"));
    let mut form = sent(&[1, 2, 3], &[&first, &second, &[("quantity", "6")]]);
    form.push(("billed".into(), "1".into()));
    let left = app
        .post("/admin/drafts/1/fields/extra_id/pick")
        .acting_as(&admin)
        .form(form)
        .await;
    assert_eq!(left.status(), 302, "{}", left.text());
    let draft = left.session("navis.draft").unwrap().to_string();
    assert!(
        draft.contains(r#""quantity":"8""#) && !draft.contains("code 2") && !draft.contains("typed"),
        "{draft}"
    );
    // Back with the record picked: what was typed, the record's own code, and the third line
    // still to be deleted.
    let page = app
        .get("/admin/drafts/1/edit?_picked[extra_id]=2")
        .with_cookies_from(&left)
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    for part in [
        r#"id="nv-field-lines-0-quantity" value="8""#,
        r#"id="nv-field-lines-0-code" value="code 2""#,
        r#"id="nv-field-lines-2-quantity" value="6""#,
        r#"name="_shown[lines][]" value="3""#,
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    assert!(!page.contains(r#"[id]" value="3""#));
    Ok(())
}

async fn a_copy_takes_the_rows_as_new_ones(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    let page = app
        .get("/admin/invoices/create?replicate=1")
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    for part in [
        r#"name="lines[0][_copy]" value="1""#,
        r#"name="lines[2][_copy]" value="3""#,
        r#"value="code 2""#,
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    assert!(!page.contains("_shown[lines]") && !page.contains(r#"name="lines[0][id]""#));
    // A code the clerk doesn't read isn't copied for them.
    let page = app
        .get("/admin/invoices/create?replicate=1")
        .acting_as(&clerk)
        .await
        .text()
        .to_owned();
    assert!(page.contains("code 2") && !page.contains("code 70"));

    let mut form = sent(
        &[],
        &[
            &[
                ("_copy", "1"),
                ("item_id", "1"),
                ("quantity", "2"),
                ("packed", "10:20"),
                ("code", "code 2"),
                ("barcode", "n-1"),
            ],
            &[("_copy", "2"), ("quantity", "4"), ("barcode", "")],
        ],
    );
    form.push(("_replicate".into(), "1".into()));
    let answer = send(&app, &admin, "/admin/invoices", form).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let made = app
        .scope(async || {
            Line::query()
                .filter(Line::invoice_id.eq(3))
                .order_by(Line::id)
                .get()
                .await
        })
        .await?;
    let made: Vec<_> = made
        .iter()
        .map(|line| {
            let code = line.code.as_deref().map(String::as_str);
            (
                line.item_id,
                line.quantity,
                line.packed.map(|time| time.to_string()),
                code,
                line.note.as_deref(),
            )
        })
        .collect();
    let packed = || Some("10:20:30".to_owned());
    assert_eq!(
        made,
        [
            (1, 2, packed(), Some("code 2"), Some("note 2")),
            (3, 4, packed(), Some("code 3"), Some("note 3")),
        ]
    );
    assert_eq!(lines(&app).await?.len(), 4);
    Ok(())
}

on_each_database! {
    the_form_shows_the_lines_the_user_sees => "navis_rows_shown",
    rows_are_changed_created_and_deleted_together => "navis_rows_written",
    a_record_the_form_did_not_show_stays => "navis_rows_stay",
    what_is_wrong_is_said_at_its_row_and_nothing_is_written => "navis_rows_wrong",
    two_users_save_one_record => "navis_rows_two_users",
    without_the_script_rows_come_back_from_the_session => "navis_rows_session",
    a_draft_keeps_the_rows_and_no_secret => "navis_rows_draft",
    a_copy_takes_the_rows_as_new_ones => "navis_rows_copied",
    one_cell_of_a_row_is_checked => "navis_rows_cell",
}
