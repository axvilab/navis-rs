//! What a row of a has-many is edited with: a belongs-to of many records picked by search, money
//! typed as money, dates and times as the form's own. A row nobody changed isn't written, and a
//! pick is searched for and saved by the same rights.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::numeric::Decimal;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use navis::{Action, Actions, Currency, Form, PageContext, Resource, RowForm};
use serde::Serialize;
use support::{QueryLog, User, app, on_each_database};

#[model]
pub struct Deal {
    pub id: i64,
    pub number: String,
    #[has_many]
    pub lines: HasMany<Line>,
}

#[model(table = "deal_lines")]
pub struct Line {
    pub id: i64,
    pub deal_id: i64,
    pub part_id: i64,
    pub cents: i64,
    pub rate: Option<Decimal>,
    pub due: Option<Date>,
    pub planned: Option<DateTime>,
    pub sent_at: Option<Timestamp>,
    pub opens: Option<Time>,
    #[belongs_to]
    pub deal: BelongsTo<Deal>,
    #[belongs_to]
    pub part: BelongsTo<Part>,
}

#[model]
pub struct Part {
    pub id: i64,
    pub name: String,
    #[default]
    pub retired: bool,
    /// Out of everyone's sight.
    #[default]
    pub secret: bool,
}

#[laravel::input(fills = Line)]
pub struct DealLine {
    #[fill(skip)]
    pub id: Option<i64>,
    pub part_id: i64,
    #[validate(min_value(0))]
    pub cents: i64,
    pub rate: Option<Decimal>,
    pub due: Option<Date>,
    pub planned: Option<DateTime>,
    pub sent_at: Option<Timestamp>,
    pub opens: Option<Time>,
}

#[laravel::input(fills = Deal)]
#[validate(anyone)]
pub struct StoreDeal {
    #[validate(required)]
    pub number: String,
    #[fill(skip)]
    pub lines: Vec<DealLine>,
}

pub struct Deals;

#[navis::resource(input = StoreDeal, rows(lines))]
impl Resource for Deals {
    type Model = Deal;

    fn form(form: Form<Deal>) -> Form<Deal> {
        form.field(Deal::number)
            .field(Deal::lines)
            .row(|line: RowForm<Line, DealLine>| {
                line.field(Line::part)
                    .options(|parts: Builder<Part>| parts.filter(Part::retired.eq(false)))
                    .record_title(|part: &Part| format!("No. {}", part.name))
                    .field(Line::cents)
                    .label("Price")
                    .money_minor(Currency::USD)
                    .field(Line::rate)
                    .money(Currency::USD)
                    .field(Line::due)
                    .field(Line::planned)
                    .field(Line::sent_at)
                    .field(Line::opens)
            })
    }

    fn actions(actions: Actions<Deal>) -> Actions<Deal> {
        actions.row(Action::replicate())
    }

    async fn create(_cx: PageContext<User>) -> navis::Result<impl Serialize> {
        let line = serde_json::json!({ "part_id": 7, "cents": 2550, "sent_at": "2026-12-11T10:00:00Z" });
        Ok(serde_json::json!({ "lines": [line] }))
    }
}

/// Clerks add no lines and change only the cheap ones.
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
        user.is_admin || line.cents < 5000
    }
    pub fn delete(user: &User, _line: &Line) -> bool {
        user.is_admin
    }
}

pub struct Lines;

#[navis::resource(policy = LinePolicy, relations(part))]
impl Resource for Lines {
    type Model = Line;
}

pub struct Parts;

#[navis::resource]
impl Resource for Parts {
    type Model = Part;

    fn query(query: Builder<Part>, _user: &User) -> Builder<Part> {
        query.filter(Part::secret.eq(false))
    }

    fn table(table: navis::Table<Part>) -> navis::Table<Part> {
        table.column(Part::name).searchable()
    }
}

/// Sixty parts offered, the 61st retired and the 62nd out of sight; a deal with a line of the
/// first part, one of the retired and a dear one of the hidden; another deal with a line.
async fn deals(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("deals", |table| {
                        table.id();
                        table.string("number");
                    })
                    .await?;
                tx.schema()
                    .create("parts", |table| {
                        table.id();
                        table.string("name");
                        table.boolean("retired").default(false);
                        table.boolean("secret").default(false);
                    })
                    .await?;
                tx.schema()
                    .create("deal_lines", |table| {
                        table.id();
                        table.big_integer("deal_id");
                        table.big_integer("part_id");
                        table.big_integer("cents");
                        table.decimal("rate", 20, 4).nullable();
                        table.date("due").nullable();
                        table.date_time("planned").nullable();
                        table.timestamp("sent_at").nullable();
                        table.time("opens").nullable();
                    })
                    .await
            })
            .await?;
            for part in 1..=62 {
                let name = format!("Part {part}");
                create!(Part {
                    name,
                    retired: part == 61,
                    secret: part == 62
                })
                .await?;
            }
            for number in ["D-1", "D-2"] {
                create!(Deal { number }).await?;
            }
            for (deal_id, part_id, cents) in [(1, 1, 1999), (1, 61, 123_450), (1, 62, 500_000), (2, 2, 100)] {
                create!(Line {
                    deal_id,
                    part_id,
                    cents,
                    rate: Some("1234567890123456.7800".parse::<Decimal>()?),
                    due: Some("2026-12-31".parse::<Date>()?),
                    planned: Some("2026-12-31T14:30:45".parse::<DateTime>()?),
                    sent_at: Some("2026-12-11T10:00:59Z".parse::<Timestamp>()?),
                    opens: Some("08:15:20".parse::<Time>()?),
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

type Sent = Vec<(String, String)>;
type Row = Vec<(&'static str, &'static str)>;

/// Stands for a rate as its box shows it: SQLite keeps fewer of its digits than the others.
const RATE: &str = "as drawn";

/// `form` with the rates as the boxes of the first deal show them.
async fn with_rates(app: &Application, user: &User, mut form: Sent) -> Sent {
    let text = page(app, user, "/admin/deals/1/edit").await;
    let shown = text.split(r#"id="nv-field-lines-0-rate" value=""#).nth(1);
    let shown = shown.and_then(|shown| shown.split('"').next()).unwrap_or_default();
    for (_, value) in form.iter_mut().filter(|(_, value)| value == RATE) {
        *value = shown.to_owned();
    }
    form
}

/// The row of a line as its form sends it unchanged.
fn own(id: &'static str, part: &'static str, price: &'static str) -> Row {
    vec![
        ("id", id),
        ("part_id", part),
        ("cents", price),
        ("rate", RATE),
        ("due", "2026-12-31"),
        ("planned", "2026-12-31T14:30"),
        ("sent_at", "2026-12-11T12:00"),
        ("opens", "08:15"),
    ]
}

fn all_own() -> Vec<Row> {
    vec![
        own("1", "1", "19.99"),
        own("2", "61", "1234.50"),
        own("3", "62", "5000.00"),
    ]
}

fn sent(shown: &[i64], rows: &[Row]) -> Sent {
    let mut sent: Sent = vec![("number".into(), "D-1".into())];
    sent.extend(shown.iter().map(|key| ("_shown[lines][]".into(), key.to_string())));
    for (at, row) in rows.iter().enumerate() {
        let names = row.iter().map(|(name, value)| (format!("lines[{at}][{name}]"), *value));
        sent.extend(names.map(|(name, value)| (name, value.to_owned())));
    }
    sent
}

async fn save(app: &Application, user: &User, path: &str, form: Sent) -> TestResponse {
    let form = with_rates(app, user, form).await;
    app.post(path)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .acting_as(user)
        .form(form)
        .await
}

async fn page(app: &Application, user: &User, path: &str) -> String {
    app.get(path).acting_as(user).await.text().to_owned()
}

async fn lines(app: &Application, deal: i64) -> laravel::Result<Vec<Line>> {
    app.scope(async || {
        let lines = Line::query().filter(Line::deal_id.eq(deal));
        lines.order_by(Line::id).get().await
    })
    .await
}

/// Every value the lines hold.
fn told(lines: &[Line]) -> String {
    serde_json::to_string_pretty(lines).unwrap()
}

fn has(text: impl AsRef<str>, parts: &[&str]) {
    let text = text.as_ref();
    for part in parts {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

async fn rows_have_the_controls_of_the_form(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = deals(connection).await?;
    let log = QueryLog::listen(&app).await;
    // The first page looks at the tables too.
    page(&app, &admin, "/admin/deals/1/edit").await;
    let (text, few) = log.count(page(&app, &admin, "/admin/deals/1/edit")).await;
    has(
        &text,
        &[
            // The picked one alone, called as the field says; the others are asked for by the row.
            r#"data-pick-url="/admin/pick/deals/lines.part_id?key=1&amp;row=1""#,
            r#"data-pick-url="/admin/pick/deals/lines.part_id?key=1""#,
            r#"<option value="1" selected>No. Part 1</option>"#,
            r#"<option value="61" selected>Part 61</option>"#,
            r#"<option value="62" selected>Hidden</option>"#,
            r#"formaction="/admin/deals/1/fields/lines.part_id/pick""#,
            r#"name="lines[0][_choose]""#,
            r#"name="lines[0][cents]" id="nv-field-lines-0-cents" value="19.99""#,
            r#"type="date" name="lines[0][due]" id="nv-field-lines-0-due" value="2026-12-31" data-calendar"#,
            r#"type="datetime-local" name="lines[0][planned]" id="nv-field-lines-0-planned" value="2026-12-31T14:30""#,
            r#"id="nv-field-lines-0-sent_at" value="2026-12-11T12:00""#,
            r#"id="nv-field-lines-0-opens" value="08:15""#,
            "<span>USD</span>",
        ],
    );
    assert!(!text.contains("Part 62") && !text.contains(">No. Part 2<"));

    // However many rows there are, their picks are asked for at once.
    app.scope(async || {
        for part_id in 3..=12 {
            create!(Line {
                deal_id: 1,
                part_id,
                cents: 100
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let (_, many) = log.count(page(&app, &admin, "/admin/deals/1/edit")).await;
    assert_eq!(few.len(), many.len(), "{many:#?}");

    // A dear line only shows to the clerk: nothing in it opens or searches.
    let text = page(&app, &clerk, "/admin/deals/1/edit").await;
    assert!(text.contains("row=1&quot;") || text.contains("row=1\""), "{text}");
    assert!(!text.contains("row=3\"") && !text.contains("lines[2][_choose]"));
    let text = page(&app, &admin, "/admin/deals/1").await;
    assert!(!text.contains("data-pick-url"), "{text}");
    // Only shown, an amount has its currency, and dates and times read as everywhere else.
    has(
        &text,
        &[
            "$19.99",
            "Dec 31, 2026",
            "Dec 31, 2026, 2:30",
            "8:15",
            r#"data-label="Price""#,
        ],
    );

    // A new record's rows start as `create` gives them.
    let text = page(&app, &admin, "/admin/deals/create").await;
    has(
        &text,
        &[
            r#"<option value="7" selected>No. Part 7</option>"#,
            r#"id="nv-field-lines-0-cents" value="25.50""#,
            r#"id="nv-field-lines-0-sent_at" value="2026-12-11T12:00""#,
        ],
    );
    Ok(())
}

async fn only_what_changed_is_written(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = deals(connection).await?;
    let before = lines(&app, 1).await?;
    let log = QueryLog::listen(&app).await;
    let written = |queries: &[String]| {
        let sql = queries.iter().map(|sql| sql.to_lowercase());
        sql.filter(|sql| sql.contains("deal_lines") && !sql.trim_start().starts_with("select"))
            .count()
    };
    // As they were drawn, and an amount typed another way.
    for price in ["1234.50", "1,234.50", "1 234,5"] {
        let mut rows = all_own();
        rows[1][2].1 = price;
        let (answer, queries) = log
            .count(save(&app, &admin, "/admin/deals/1", sent(&[1, 2, 3], &rows)))
            .await;
        assert_eq!(answer.status(), 200, "{}", answer.text());
        assert_eq!(written(&queries), 0, "{price} {queries:#?}");
    }
    assert_eq!(told(&lines(&app, 1).await?), told(&before));

    // A price: the line's times keep their seconds, and the rate its digits.
    let mut rows = all_own();
    rows[0][2].1 = "1,020.5";
    let (answer, queries) = log
        .count(save(&app, &admin, "/admin/deals/1", sent(&[1, 2, 3], &rows)))
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(written(&queries), 1, "{queries:#?}");
    let after = lines(&app, 1).await?;
    assert_eq!(after[0].cents, 102_050);
    let same = Line {
        cents: 1999,
        ..after[0].clone()
    };
    assert_eq!(told(&[same]), told(&before[..1]));
    assert_eq!(told(&after[1..]), told(&before[1..]));

    // Every control, each on the panel's clock; a new row too.
    let mut rows = all_own();
    rows[0] = vec![
        ("id", "1"),
        ("part_id", "9"),
        ("cents", "5"),
        ("rate", "7,25"),
        ("due", "2027-01-02"),
        ("planned", "2027-01-02T03:04"),
        ("sent_at", "2027-01-02T03:04"),
        ("opens", ""),
    ];
    rows.push(vec![
        ("part_id", "8"),
        ("cents", "0.07"),
        ("sent_at", "2026-07-01T09:00"),
    ]);
    let answer = save(&app, &admin, "/admin/deals/1", sent(&[1, 2, 3], &rows)).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let after = lines(&app, 1).await?;
    let (line, new) = (&after[0], &after[3]);
    assert_eq!((line.part_id, line.cents, line.opens), (9, 500, None));
    assert_eq!(line.rate, Some("7.25".parse::<Decimal>()?));
    assert_eq!(line.due, Some("2027-01-02".parse::<Date>()?));
    assert_eq!(line.planned, Some("2027-01-02T03:04:00".parse::<DateTime>()?));
    assert_eq!(line.sent_at, Some("2027-01-02T01:04:00Z".parse::<Timestamp>()?));
    assert_eq!((new.part_id, new.cents, new.rate.as_ref(), new.due), (8, 7, None, None));
    assert_eq!(new.sent_at, Some("2026-07-01T06:00:00Z".parse::<Timestamp>()?));
    assert_eq!(told(&after[1..3]), told(&before[1..3]));
    Ok(())
}

async fn what_is_wrong_comes_back_as_it_was_typed(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = deals(connection).await?;
    let before = lines(&app, 1).await?;
    let mut rows = all_own();
    rows[0][1].1 = "7";
    rows[0][2].1 = "1,5oo";
    rows.push(vec![
        ("part_id", "8"),
        ("cents", "-1,5"),
        ("sent_at", "2026-07-01T09:00"),
    ]);
    rows.push(vec![("part_id", ""), ("cents", "1")]);
    let answer = save(&app, &admin, "/admin/deals/1", sent(&[1, 2, 3], &rows)).await;
    assert_eq!(answer.status(), 422);
    has(
        answer.text(),
        &[
            r#"id="nv-field-lines-0-cents" value="1,5oo""#,
            r#"id="nv-field-lines-0-cents-error""#,
            "The Price field must be a valid amount.",
            "The Part field is required.",
            r#"<option value="7" selected>No. Part 7</option>"#,
            r#"<option value="62" selected>Hidden</option>"#,
            r#"id="nv-field-lines-3-cents" value="-1,5""#,
            r#"id="nv-field-lines-3-sent_at" value="2026-07-01T09:00""#,
            r#"<option value="8" selected>No. Part 8</option>"#,
        ],
    );

    // Not offered to a row that doesn't hold it: retired, out of sight, no such record. Nothing
    // says what it is called.
    for forged in ["61", "62", "99", "x"] {
        let mut rows = vec![own("1", forged, "19.99")];
        rows.push(vec![("part_id", forged), ("cents", "1")]);
        let answer = save(&app, &admin, "/admin/deals/1", sent(&[1], &rows)).await;
        assert_eq!(answer.status(), 422, "{forged}");
        has(
            answer.text(),
            &[
                r#"id="nv-field-lines-0-part_id-error""#,
                r#"id="nv-field-lines-1-part_id-error""#,
                "Choose one of the offered records.",
            ],
        );
        assert!(!answer.text().contains("Part 62"), "{forged}");
    }
    assert_eq!(told(&lines(&app, 1).await?), told(&before));

    // The same from the session, without the script.
    let answer = app
        .post("/admin/deals/1")
        .header("referer", "/admin/deals/1/edit")
        .acting_as(&admin)
        .form(with_rates(&app, &admin, sent(&[1, 2, 3], &rows)).await)
        .await;
    assert_eq!(answer.status(), 302);
    let text = app
        .get("/admin/deals/1/edit")
        .with_cookies_from(&answer)
        .acting_as(&admin)
        .await
        .text()
        .to_owned();
    has(
        &text,
        &[
            r#"id="nv-field-lines-0-cents" value="1,5oo""#,
            r#"<option value="7" selected>No. Part 7</option>"#,
            r#"id="nv-field-lines-1-cents" value="1234.50""#,
            r#"id="nv-field-lines-3-cents" value="-1,5""#,
        ],
    );
    Ok(())
}

async fn a_search_asks_by_the_rights_of_the_save(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = deals(connection).await?;
    let search = async |user: &User, asked: &str| {
        let answer = app
            .get(format!("/admin/pick/deals/lines.part_id?{asked}"))
            .header("hx-request", "true")
            .acting_as(user)
            .await;
        (answer.status().as_u16(), answer.text().to_owned())
    };
    for (asked, title) in [
        ("search=Part+60", "No. Part 60"),
        ("key=1&row=1&search=art+6", "No. Part 6"),
    ] {
        let (status, text) = search(&admin, asked).await;
        assert!(status == 200 && text.contains(title), "{asked} {text}");
        assert!(!text.contains("Part 61") && !text.contains("Part 62"), "{text}");
    }
    for (user, asked, status) in [
        (&admin, "key=1", 200),
        // Another deal's line, no such line, a line of no deal, no such deal.
        (&admin, "key=1&row=4", 404),
        (&admin, "key=1&row=99", 404),
        (&admin, "row=1", 404),
        (&admin, "key=9&row=1", 403),
        // The clerk changes the cheap line alone, and adds none.
        (&clerk, "key=1&row=1", 200),
        (&clerk, "key=1&row=3", 403),
        (&clerk, "key=1", 403),
        (&clerk, "", 403),
    ] {
        assert_eq!(search(user, asked).await.0, status, "{asked}");
    }
    for field in [
        "lines.cents",
        "lines.deal_id",
        "lines.nothing",
        "parts.part_id",
        "number.x",
    ] {
        let answer = app
            .get(format!("/admin/pick/deals/{field}?key=1"))
            .acting_as(&admin)
            .await;
        assert_eq!(answer.status(), 404, "{field}");
    }
    Ok(())
}

async fn without_the_script_a_record_is_chosen_on_a_page(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = deals(connection).await?;
    let follow = async |answer: &TestResponse, pick: &str| {
        let to = answer.header("location").unwrap_or_default().to_owned();
        let text = app
            .get(format!("{to}&search=Part+{pick}"))
            .with_cookies_from(answer)
            .acting_as(&admin)
            .await
            .text()
            .to_owned();
        let link = text.split(r#"class="nv-pick-record" href=""#).nth(1);
        let link = link.and_then(|link| link.split('"').next()).unwrap_or_default();
        (to, link.replace("&amp;", "&"), text)
    };
    // The first row removed and an empty one above: the place is the row's among those left.
    let mut rows = all_own();
    rows[0].push(("_remove", "1"));
    rows[1][2].1 = "7,5";
    rows[1].push(("_choose", "part_id"));
    let left = app
        .post("/admin/deals/1/fields/lines.part_id/pick")
        .acting_as(&admin)
        .form(sent(&[1, 2, 3], &rows))
        .await;
    assert_eq!(left.status(), 302, "{}", left.text());
    let (to, link, text) = follow(&left, "33").await;
    assert!(to.contains("/pick/deals/lines.0.part_id?key=1&row=2&"), "{to}");
    assert!(text.contains("<h1") && text.contains("No. Part 33"), "{text}");
    let back = app.get(link).with_cookies_from(&left).acting_as(&admin).await;
    let text = back.text();
    has(
        text,
        &[
            r#"<option value="33" selected>No. Part 33</option>"#,
            r#"id="nv-field-lines-0-cents" value="7,5""#,
            r#"name="lines[0][id]" value="2""#,
            r#"name="lines[1][id]" value="3""#,
            r#"name="_shown[lines][]" value="1""#,
        ],
    );

    // An empty row, in the form of a copy: it stays a copy, and the rows keep what they copied.
    let mut form = sent(&[], &[vec![("_copy", "1"), ("part_id", "1"), ("cents", "19.99")]]);
    form.push(("_replicate".into(), "1".into()));
    form.push(("lines[100001][part_id]".into(), String::new()));
    form.push(("lines[100001][_choose]".into(), "part_id".into()));
    let left = app
        .post("/admin/deals/fields/lines.part_id/pick")
        .acting_as(&admin)
        .form(form)
        .await;
    assert_eq!(left.status(), 302, "{}", left.text());
    let (to, link, _) = follow(&left, "44").await;
    assert!(to.contains("/pick/deals/lines.1.part_id?back="), "{to}");
    let back = app.get(link).with_cookies_from(&left).acting_as(&admin).await;
    has(
        back.text(),
        &[
            r#"name="_replicate" value="1""#,
            r#"name="lines[0][_copy]" value="1""#,
            r#"id="nv-field-lines-0-cents" value="19.99""#,
            r#"id="nv-field-lines-0-opens" value="08:15""#,
            r#"<option value="44" selected>No. Part 44</option>"#,
        ],
    );

    // No row says it asked, or one that isn't the deal's.
    for row in [vec![("cents", "1")], vec![("id", "4"), ("_choose", "part_id")]] {
        let answer = app
            .post("/admin/deals/1/fields/lines.part_id/pick")
            .acting_as(&admin)
            .form(sent(&[], &[row]))
            .await;
        assert_eq!(answer.status(), 404);
    }
    Ok(())
}

async fn a_copy_keeps_what_its_boxes_do_not_show(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = deals(connection).await?;
    let mut rows = all_own();
    for row in &mut rows {
        row[0].0 = "_copy";
    }
    rows[0][2].1 = "20";
    let mut form = sent(&[], &rows);
    form.push(("_replicate".into(), "1".into()));
    let answer = save(&app, &admin, "/admin/deals", form).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let (first, copied) = (lines(&app, 1).await?, lines(&app, 3).await?);
    assert_eq!(copied.len(), 3);
    for (at, (line, copy)) in first.iter().zip(&copied).enumerate() {
        let same = Line {
            id: copy.id,
            deal_id: 3,
            cents: if at == 0 { 2000 } else { line.cents },
            ..line.clone()
        };
        assert_eq!(told(&[same]), told(std::slice::from_ref(copy)));
    }
    Ok(())
}

on_each_database! {
    rows_have_the_controls_of_the_form => "navis_row_controls",
    only_what_changed_is_written => "navis_row_controls_written",
    what_is_wrong_comes_back_as_it_was_typed => "navis_row_controls_typed",
    a_search_asks_by_the_rights_of_the_save => "navis_row_controls_search",
    without_the_script_a_record_is_chosen_on_a_page => "navis_row_controls_page",
    a_copy_keeps_what_its_boxes_do_not_show => "navis_row_controls_copy",
}
