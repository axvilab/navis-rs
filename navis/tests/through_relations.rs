//! A has-many-through or has-one-through, named with `through = ..` in the attribute, only
//! reads: its list and card show the related resource's own table of the records it reaches,
//! each leading to its own form where the policy allows, and nothing creates, deletes, links or
//! unlinks them there. Its columns count and sum, and its filters ask whether a row has any or
//! keep the rows with the records picked, all among the records the user sees.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, HasManyThrough, HasOneThrough, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Relations, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub purchases: HasMany<Purchase>,
    /// Every line of every purchase.
    #[has_many_through(Customer::purchases, Purchase::lines)]
    pub lines: HasManyThrough<Line>,
    /// The line added last, whichever purchase it is on.
    #[has_one_through(Customer::purchases, Purchase::lines, latest_of_many)]
    pub last_line: HasOneThrough<Option<Line>>,
}

#[model]
pub struct Purchase {
    pub id: i64,
    pub customer_id: i64,
    pub number: String,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[has_many]
    pub lines: HasMany<Line>,
}

#[model]
pub struct Line {
    pub id: i64,
    pub purchase_id: i64,
    /// Kept beside the purchase's, so a line also leads back to its customer.
    pub customer_id: i64,
    pub item: String,
    pub quantity: i64,
    #[default]
    pub secret: bool,
    #[belongs_to]
    pub purchase: BelongsTo<Purchase>,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
}

#[laravel::input(fills = Customer)]
#[validate(anyone)]
pub struct StoreCustomer {
    #[validate(required)]
    pub name: String,
}

/// Customers, with what they bought: its count, its quantities, its items, the last one.
pub struct Customers;

#[navis::resource(
    input = StoreCustomer,
    relations(purchases, lines(through = Customer::purchases), last_line(through = Customer::purchases))
)]
impl Resource for Customers {
    type Model = Customer;

    fn table(table: Table<Customer>) -> Table<Customer> {
        table
            .column(Customer::name)
            .column(Customer::lines)
            .label("Items")
            .column(Customer::lines)
            .count()
            .sortable()
            .column(Customer::lines)
            .sum(Line::quantity)
            .column(Customer::last_line)
            .label("Last item")
            .filter(Customer::lines)
            .records()
            .filter(Customer::last_line)
    }

    fn relations(relations: Relations<Customer>) -> Relations<Customer> {
        relations
            .card(Customer::last_line)
            .list(Customer::lines)
            .list(Customer::purchases)
    }
}

#[laravel::input(fills = Purchase)]
#[validate(anyone)]
pub struct StorePurchase {
    pub customer_id: i64,
    #[validate(required)]
    pub number: String,
}

pub struct Purchases;

#[navis::resource(input = StorePurchase, relations(customer, lines))]
impl Resource for Purchases {
    type Model = Purchase;
}

/// Clerks may see the lines, but not change them.
pub struct LinePolicy;

#[laravel::auth::policy]
impl LinePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(user: &User, _line: &Line) -> bool {
        !user.is_clerk
    }
    pub fn update(user: &User, _line: &Line) -> bool {
        !user.is_clerk
    }
    pub fn delete(_user: &User, _line: &Line) -> bool {
        true
    }
}

#[laravel::input(fills = Line)]
#[validate(anyone)]
pub struct StoreLine {
    pub purchase_id: i64,
    pub customer_id: i64,
    #[validate(required)]
    pub item: String,
    pub quantity: i64,
}

pub struct Lines;

#[navis::resource(input = StoreLine, policy = LinePolicy, relations(purchase, customer))]
impl Resource for Lines {
    type Model = Line;

    fn title(line: &Line) -> String {
        line.item.clone()
    }

    /// A secret line is nobody's to see.
    fn query(query: Builder<Line>, _user: &User) -> Builder<Line> {
        query.filter(Line::secret.eq(false))
    }

    fn table(table: Table<Line>) -> Table<Line> {
        table
            .column(Line::item)
            .searchable()
            .sortable()
            .column(Line::quantity)
            .column(Line::purchase)
    }
}

/// Ann (1) with the purchases A-1 (lines Rope ×2 and the secret Flare ×1) and A-2 (Anchor ×1,
/// Chart ×3); Bo (2) with the purchase B-1 and no lines; Cy (3) with no purchases.
async fn shop(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("customers", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("purchases", |table| {
                    table.id();
                    table.big_integer("customer_id");
                    table.string("number");
                })
                .await?;
            tx.schema()
                .create("lines", |table| {
                    table.id();
                    table.big_integer("purchase_id");
                    table.big_integer("customer_id");
                    table.string("item");
                    table.big_integer("quantity");
                    table.boolean("secret").default(false);
                })
                .await
        })
        .await?;
        for name in ["Ann", "Bo", "Cy"] {
            create!(Customer { name }).await?;
        }
        for (customer_id, number) in [(1, "A-1"), (1, "A-2"), (2, "B-1")] {
            create!(Purchase { customer_id, number }).await?;
        }
        for (purchase_id, item, quantity, secret) in [
            (1, "Rope", 2, false),
            (1, "Flare", 1, true),
            (2, "Anchor", 1, false),
            (2, "Chart", 3, false),
        ] {
            create!(Line {
                purchase_id,
                customer_id: 1,
                item,
                quantity,
                secret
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
    .await
}

/// Customers 4 to `to`, each with an purchase of one line, and lines on Ann's purchase A-2 the same.
async fn more(app: &Application, to: i64) -> laravel::Result<()> {
    app.scope(async || {
        for number in 4..=to {
            let customer = create!(Customer {
                name: format!("Customer {number:02}")
            })
            .await?;
            let order = create!(Purchase {
                customer_id: customer.id,
                number: format!("C-{number:02}")
            })
            .await?;
            for (purchase_id, customer_id) in [(order.id, customer.id), (2, 1)] {
                create!(Line {
                    purchase_id,
                    customer_id,
                    item: format!("Item {number:02}"),
                    quantity: 1
                })
                .await?;
            }
        }
        Ok(())
    })
    .await
}

/// The part of a page from the element of `id` to the end of its section.
fn part(page: &TestResponse, id: &str) -> String {
    let text = page.text();
    let start = text
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no {id} in {text}"));
    let rest = &text[start..];
    let end = rest.find("</section>").unwrap_or(rest.len());
    rest[..end].to_owned()
}

/// The row of the record `key` in a page.
fn row(page: &TestResponse, key: i64) -> String {
    let text = page.text();
    let start = text
        .find(&format!("data-key=\"{key}\""))
        .unwrap_or_else(|| panic!("no row {key} in {text}"));
    let end = text[start..].find("</tr>").map_or(text.len(), |end| start + end);
    text[start..end].to_owned()
}

/// Which of `of` a page or part names, in its order.
fn names(text: &str, of: &[&str]) -> Vec<String> {
    let rows = text.find("<tbody").map_or(text, |at| &text[at..]);
    let mut found: Vec<(usize, String)> = of
        .iter()
        .filter_map(|name| rows.find(&format!(">{name}<")).map(|at| (at, (*name).to_owned())))
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

const ITEMS: [&str; 4] = ["Rope", "Flare", "Anchor", "Chart"];
const CUSTOMERS: [&str; 3] = ["Ann", "Bo", "Cy"];

async fn a_list_through_others_only_reads(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = shop(&app).await?;
    // The customer's lists are tabs; the address opens the lines'.
    let page = app.get("/admin/customers/1/edit?related=lines").acting_as(&admin).await;
    page.assert_ok();
    // The lines of both of Ann's purchases that the lines' resource shows, the purchase column kept.
    let lines = part(&page, "nv-related-lines");
    let mut shown = names(&lines, &ITEMS);
    shown.sort();
    assert_eq!(shown, ["Anchor", "Chart", "Rope"], "{lines}");
    assert!(lines.contains("data-col=\"purchase\""), "{lines}");
    // Each leads to its own form, which comes back here; nothing creates or deletes them here,
    // though each line also leads back to its customer: the attribute says it goes through.
    assert!(
        lines.contains("href=\"/admin/lines/1/edit?via=customers%2F1%2Flines\""),
        "{lines}"
    );
    assert!(
        lines.contains("name=\"back\" value=\"/admin/customers/1/edit?related=lines\""),
        "{lines}"
    );
    assert!(!lines.contains("/admin/lines/actions/delete"), "{lines}");
    page.assert_dont_see("/admin/lines/create");
    // The purchases' own list still creates.
    app.get("/admin/customers/1/edit?related=purchases")
        .acting_as(&admin)
        .await
        .assert_see("via=customers%2F1%2Fpurchases");
    // A form can't be sent through it.
    app.get("/admin/lines/create?via=customers/1/lines")
        .acting_as(&admin)
        .await
        .assert_status(404);
    app.post("/admin/lines")
        .acting_as(&admin)
        .form([
            ("_via", "customers/1/lines"),
            ("purchase_id", "1"),
            ("customer_id", "1"),
            ("item", "Hook"),
            ("quantity", "1"),
        ])
        .await
        .assert_status(404);
    // Its own page, searched and sorted by the lines' own table.
    let page = app.get("/admin/related/customers/1/lines").acting_as(&admin).await;
    page.assert_ok();
    let mut shown = names(&part(&page, "nv-related-lines"), &ITEMS);
    shown.sort();
    assert_eq!(shown, ["Anchor", "Chart", "Rope"]);
    let page = app
        .get("/admin/related/customers/1/lines?search=r&sort=-item")
        .acting_as(&admin)
        .await;
    page.assert_ok();
    assert_eq!(
        names(&part(&page, "nv-related-lines"), &ITEMS),
        ["Rope", "Chart", "Anchor"]
    );
    // Whoever may not change the lines gets no link to their forms.
    let page = app.get("/admin/customers/1/edit").acting_as(&clerk).await;
    page.assert_ok();
    let lines = part(&page, "nv-related-lines");
    assert!(lines.contains(">Rope<"), "{lines}");
    assert!(!lines.contains("/admin/lines/1/edit"), "{lines}");
    Ok(())
}

async fn a_has_one_through_is_a_card(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = shop(&app).await?;
    let page = app.get("/admin/customers/1/edit").acting_as(&admin).await;
    let card = part(&page, "nv-card-last_line");
    assert!(card.contains(">Chart<") && card.contains(">3<"), "{card}");
    assert!(card.contains("href=\"/admin/lines/4/edit\""), "{card}");
    let page = app.get("/admin/customers/1/edit").acting_as(&clerk).await;
    let card = part(&page, "nv-card-last_line");
    assert!(
        card.contains(">Chart<") && !card.contains("/admin/lines/4/edit"),
        "{card}"
    );
    let page = app.get("/admin/customers/3/edit").acting_as(&admin).await;
    assert!(part(&page, "nv-card-last_line").contains(">None<"));
    Ok(())
}

async fn columns_and_filters_go_through(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    shop(&app).await?;
    let page = app.get("/admin/customers").acting_as(&admin).await;
    page.assert_ok();
    // Ann's lines the user sees: three, six pieces, the chart last; not the secret flare.
    let ann = row(&page, 1);
    assert!(ann.contains("data-col=\"lines_count\""), "{ann}");
    assert!(ann.contains("<span class=\"nv-cell-text\">3</span>"), "{ann}");
    assert!(ann.contains("<span class=\"nv-cell-text\">6</span>"), "{ann}");
    assert!(ann.contains("Rope") && ann.contains("Chart"), "{ann}");
    assert!(!ann.contains("Flare"), "{ann}");
    let bo = row(&page, 2);
    assert!(bo.contains("<span class=\"nv-cell-text\">0</span>"), "{bo}");
    // Sorted by how many.
    let page = app.get("/admin/customers?sort=-lines_count").acting_as(&admin).await;
    assert_eq!(names(&page.text(), &CUSTOMERS)[0], "Ann");
    // Whether a customer has a last line.
    let page = app.get("/admin/customers?last_line=yes").acting_as(&admin).await;
    assert_eq!(names(&page.text(), &CUSTOMERS), ["Ann"]);
    let page = app.get("/admin/customers?last_line=no").acting_as(&admin).await;
    let mut found = names(&page.text(), &CUSTOMERS);
    found.sort();
    assert_eq!(found, ["Bo", "Cy"]);
    // The customers with any of the lines picked, among those the user sees.
    let page = app.get("/admin/customers?lines=3").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(names(&page.text(), &CUSTOMERS), ["Ann"]);
    let page = app.get("/admin/customers?lines=2").acting_as(&admin).await;
    assert!(names(&page.text(), &CUSTOMERS).is_empty());
    Ok(())
}

/// The table reads each column through others with a query or two for the page, and the
/// record's form its card and lists with a count and a page each: as many with fifty
/// customers and fifty lines as with three.
async fn pages_read_through_others_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    shop(&app).await?;
    // What the first rows say about the columns, once per application.
    for address in ["/admin/customers", "/admin/purchases", "/admin/lines"] {
        app.get(address).acting_as(&admin).await.assert_ok();
    }
    let pages = async || {
        let (page, table) = log
            .count(
                app.get("/admin/customers?per_page=50&sort=-lines_count")
                    .acting_as(&admin),
            )
            .await;
        page.assert_ok();
        let (page, edit) = log.count(app.get("/admin/customers/1/edit").acting_as(&admin)).await;
        page.assert_ok();
        (table, edit)
    };
    // More lines than a filter offers at once, on Bo's purchase, so it offers none of them
    // before the user types, with few customers as with many.
    app.scope(async || {
        for number in 1..=50 {
            create!(Line {
                purchase_id: 3,
                customer_id: 2,
                item: format!("Spare {number:02}"),
                quantity: 1
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let (few_table, few_edit) = pages().await;
    more(&app, 52).await?;
    let (many_table, many_edit) = pages().await;
    // The count, the page; the lines' titles and their count, the count, the sum, the last
    // line's title and its count; the lines' titles together; the lines the filter offers.
    assert_queries("a table with columns through others", &few_table, &many_table, 10);
    // The customer; the card's count, record and its purchase; the lines' count, page and
    // their purchases; the purchases' count and page.
    assert_queries(
        "the edit page with a card and lists through others",
        &few_edit,
        &many_edit,
        9,
    );
    Ok(())
}

on_each_database! {
    a_list_through_others_only_reads => "navis_through_relations_1",
    a_has_one_through_is_a_card => "navis_through_relations_2",
    columns_and_filters_go_through => "navis_through_relations_3",
    pages_read_through_others_once => "navis_through_relations_4",
}
