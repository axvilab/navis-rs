//! The code of the guides in `docs/`. It compiles here, the panel starts with it, and a test
//! finds every Rust block of the guides in this file, so a guide can't show code that doesn't
//! build or doesn't start.
#![allow(dead_code)]

mod support;

use support::sqlite;

/// The shop the guides describe: customers, their orders and the orders' lines, products and the
/// collections they are shown in, reviews that name their customer by email.
mod shop {
    use std::time::Duration;

    use laravel::Enum;
    use laravel::db::Builder;
    use laravel::model::{BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOneThrough, join_row, joined, model};
    use laravel::time::Timestamp;
    use laravel::time::civil::Date;
    use navis::{
        Action, Actions, ButtonContent, Color, Columns, Complete, Currency, Cursor, Done, Filled, Form, Icon, Length,
        PageContext, PageSize, Parent, Place, RecordContext, RecordView, Relations, Resource, RowActions, Screen,
        Shown, Table, Values, Width,
    };
    use serde::{Deserialize, Serialize};

    use crate::support::User;

    #[model]
    pub struct Customer {
        pub id: i64,
        pub name: String,
        pub email: String,
        pub city: String,
        #[has_many]
        pub orders: HasMany<Order>,
        #[has_many_through(Customer::orders, Order::lines)]
        pub lines: HasManyThrough<OrderLine>,
        #[has_one_through(Customer::orders, Order::lines, latest_of_many)]
        pub last_purchase: HasOneThrough<Option<OrderLine>>,
        #[belongs_to_many(table = "wishlists")]
        pub wishlist: BelongsToMany<Product>,
    }

    #[model]
    pub struct Order {
        pub id: i64,
        pub number: String,
        pub customer_id: i64,
        pub status: OrderStatus,
        pub total_cents: i64,
        pub placed_at: Timestamp,
        #[belongs_to]
        pub customer: BelongsTo<Customer>,
        #[has_many]
        pub lines: HasMany<OrderLine>,
    }

    #[model]
    pub struct OrderLine {
        pub id: i64,
        pub order_id: i64,
        pub product_id: i64,
        pub quantity: i32,
        pub price_cents: i64,
        #[belongs_to]
        pub order: BelongsTo<Order>,
        #[belongs_to]
        pub product: BelongsTo<Product>,
    }

    #[model]
    pub struct Product {
        pub id: i64,
        pub name: String,
        pub sku: String,
        pub category: Category,
        pub status: Status,
        pub price_cents: i64,
        pub released_on: Option<Date>,
        pub sale_ends_at: Option<Timestamp>,
        #[belongs_to_many]
        pub collections: BelongsToMany<Collection, Placement>,
    }

    #[model]
    pub struct Collection {
        pub id: i64,
        pub name: String,
        #[belongs_to_many]
        pub products: BelongsToMany<Product, Placement>,
    }

    /// How a product sits in a collection.
    #[join_row(table = "collection_product")]
    pub struct Placement {
        #[default]
        pub featured: bool,
    }

    #[model]
    pub struct Review {
        pub id: i64,
        pub customer_email: String,
        pub body: String,
        #[belongs_to(foreign_key = "customer_email", owner_key = "email")]
        pub customer: BelongsTo<Customer>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum OrderStatus {
        Placed,
        Paid,
        Shipped,
        Cancelled,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Category {
        Rope,
        Anchors,
        Navigation,
        Safety,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Status {
        Active,
        Draft,
        Archived,
    }

    #[laravel::input(fills = Customer)]
    #[validate(anyone)]
    pub struct StoreCustomer {
        #[validate(required, max_length(80))]
        pub name: String,
        #[validate(required, email)]
        pub email: String,
        #[validate(required, max_length(60))]
        pub city: String,
        #[fill(skip)]
        pub wishlist: Vec<i64>,
    }

    pub struct Customers;

    #[navis::resource(
        input = StoreCustomer,
        relations(
            orders,
            lines(through = Customer::orders),
            last_purchase(through = Customer::orders)
        ),
        sync(wishlist)
    )]
    impl Resource for Customers {
        type Model = Customer;

        fn view(view: RecordView<Customer>) -> RecordView<Customer> {
            view.detail(Customer::name)
                .detail(Customer::city)
                .placeholder("Not given")
                .section("Contact")
                .aside()
                .detail(Customer::email)
                .copyable()
                .hint("Receipts go here")
                .helper("Checked when the customer signed up.")
        }

        fn table(table: Table<Customer>) -> Table<Customer> {
            table
                .column(Customer::name)
                .searchable()
                .sortable()
                .width(Width::Fr(2))
                .column(Customer::email)
                .max_width(Length::rem(20.0))
                .column(Customer::city)
                .visible_from(Screen::Laptop)
                .column(Customer::orders)
                .count()
                .label("Orders")
                .sortable()
                .column(Customer::orders)
                .sum(Order::total_cents)
                .label("Spent")
                .money_minor(Currency::USD)
                .sortable()
                .column(Customer::orders)
                .max(Order::placed_at)
                .label("Last order")
                .since()
                .column(Customer::lines)
                .sum(OrderLine::quantity)
                .label("Items")
                .filter(Customer::orders)
                .at_least()
                .filter(Customer::lines)
                .records()
        }

        fn relations(relations: Relations<Customer>) -> Relations<Customer> {
            relations
                .card(Customer::last_purchase)
                .list(Customer::orders)
                .list(Customer::lines)
        }
    }

    #[laravel::input(fills = Order)]
    #[validate(anyone)]
    pub struct StoreOrder {
        #[validate(required, max_length(20))]
        pub number: String,
        pub customer_id: i64,
        pub status: OrderStatus,
        #[validate(min_value(0))]
        pub total_cents: i64,
        pub placed_at: Timestamp,
    }

    pub struct Orders;

    /// The order's total, as more than one table shows it.
    fn totals<C: Cursor>(table: Table<Order, C>) -> Table<Order, impl Complete> {
        table
            .column(Order::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
    }

    /// The order's lines, as a function of its own adds them (docs/relations.md).
    #[allow(dead_code)]
    fn order_lists<C: Cursor>(relations: Relations<Order, C>) -> Relations<Order, impl Complete> {
        relations.list(Order::lines).without_delete()
    }

    #[navis::resource(input = StoreOrder, relations(customer, lines))]
    impl Resource for Orders {
        type Model = Order;

        async fn create(_cx: PageContext<User>, customer: Option<Parent<Customer>>) -> navis::Result<impl Serialize> {
            let number = customer.map(|customer| format!("{}-", customer.city));
            Ok(serde_json::json!({ "number": number }))
        }

        fn table(table: Table<Order>) -> Table<Order> {
            let table = table
                .column(Order::number)
                .searchable()
                .tooltip(|order: &Order| {
                    (order.status == OrderStatus::Cancelled).then(|| "Cancelled orders aren't shipped".to_owned())
                })
                .column(Order::customer)
                .show(Customer::name)
                .searchable()
                .sortable()
                .column(Order::status)
                .badge()
                .color_for(OrderStatus::Paid, Color::Success)
                .icon_for(OrderStatus::Shipped, Icon::Truck);
            totals(table)
                .column(Order::placed_at)
                .label("Placed")
                .with_seconds()
                .column(Order::lines)
                .count()
                .label("Lines")
                .row_actions(RowActions::FirstInline(1))
                .row_action_content(ButtonContent::IconAndLabel)
                .filter(Order::customer)
                .filter(Order::lines)
                .filter(Order::number)
                .debounce(Duration::from_millis(300))
        }

        fn actions(actions: Actions<Order>) -> Actions<Order> {
            actions
                .row(
                    Action::new("Print")
                        .icon(Icon::Printer)
                        .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Sent to the printer"))),
                )
                .row(Action::new("Refund").run(
                    async |cx: RecordContext<User, Order>, customer: Option<Parent<Customer>>| {
                        let notice = match customer {
                            Some(customer) => format!("{} refunded to {}", cx.record().number, customer.name),
                            None => format!("{} refunded", cx.record().number),
                        };
                        Ok(Done::notice(notice))
                    },
                ))
                .row(
                    Action::new("Resend the receipt")
                        .icon(Icon::Mail)
                        .shown(Shown::Menu)
                        .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Sent"))),
                )
        }

        fn form(form: Form<Order>) -> Form<Order> {
            form.field(Order::number)
                .field(Order::customer)
                .options(|customers: Builder<Customer>| customers.filter(Customer::city.ne("")))
                .record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
                .creatable(true)
                .editable(true)
                .field(Order::status)
                .field(Order::total_cents)
                .label("Total")
                .money_minor(Currency::USD)
                .field(Order::placed_at)
                .label("Placed")
        }

        fn relations(relations: Relations<Order>) -> Relations<Order> {
            relations.card(Order::customer).list(Order::lines).without_delete()
        }

        fn view(view: RecordView<Order>) -> RecordView<Order> {
            view.open_in(Place::Drawer)
                .detail(Order::number)
                .detail(Order::customer)
                .detail(Order::status)
                .section("Payment")
                .columns(Columns::Two)
                .detail(Order::total_cents)
                .label("Total")
                .detail(Order::placed_at)
                .label("Placed")
        }
    }

    #[laravel::input(fills = OrderLine)]
    #[validate(anyone)]
    pub struct StoreOrderLine {
        pub order_id: i64,
        pub product_id: i64,
        #[validate(min_value(1))]
        pub quantity: i32,
        #[validate(min_value(0))]
        pub price_cents: i64,
    }

    pub struct OrderLines;

    #[navis::resource(input = StoreOrderLine, relations(order, product))]
    impl Resource for OrderLines {
        type Model = OrderLine;
        const IN_MENU: bool = false;
    }

    #[laravel::input(fills = Product)]
    #[validate(anyone)]
    pub struct StoreProduct {
        #[validate(required, max_length(80))]
        pub name: String,
        #[validate(required, max_length(20))]
        pub sku: String,
        pub category: Category,
        pub status: Status,
        #[validate(min_value(0))]
        pub price_cents: i64,
        pub released_on: Option<Date>,
        pub sale_ends_at: Option<Timestamp>,
        #[fill(skip)]
        #[validate(max_items(10))]
        pub collections: Vec<i64>,
    }

    pub struct Products;

    #[navis::resource(input = StoreProduct, sync(collections(join = Placement)))]
    impl Resource for Products {
        type Model = Product;

        /// Clerks don't see archived products, in this table or anywhere else.
        fn query(query: Builder<Product>, user: &User) -> Builder<Product> {
            if user.is_admin {
                query
            } else {
                query.filter(Product::status.ne(Status::Archived))
            }
        }

        fn table(table: Table<Product>) -> Table<Product> {
            table
                .column(Product::name)
                .searchable()
                .sortable()
                .column(Product::category)
                .badge()
                .column(Product::collections)
                .at_most(2)
                .column(Product::sale_ends_at)
                .label("Sale ends")
                .date()
                .filter(Product::category)
                .filter(Product::collections)
                .chip_values(3)
        }

        fn form(form: Form<Product>) -> Form<Product> {
            form.columns(Columns::Two)
                .field(Product::name)
                .field(Product::sku)
                .suffix_action(Action::new("Generate a SKU").icon(Icon::WandSparkles).run_form(
                    async |_product: Option<Product>, form: Values<Product>| {
                        let Some(category) = form.text(Product::category) else {
                            return Ok(Filled::invalid(Product::category, "Choose a category first."));
                        };
                        let letters: String = category.chars().take(3).collect();
                        Ok(Filled::set(Product::sku, format!("{}-001", letters.to_uppercase())))
                    },
                ))
                .field(Product::category)
                .searchable()
                .field(Product::status)
                .section("Price and dates")
                .columns(Columns::Three)
                .field(Product::price_cents)
                .label("Price")
                .money_minor(Currency::USD)
                .field(Product::released_on)
                .label("Released")
                .field(Product::sale_ends_at)
                .label("Sale ends")
                .section("Where it shows")
                .field(Product::collections)
                .wide()
        }
    }

    #[laravel::input(fills = Collection)]
    #[validate(anyone)]
    pub struct StoreCollection {
        #[validate(required, max_length(60))]
        pub name: String,
    }

    pub struct Collections;

    #[navis::resource(input = StoreCollection, relations(products(join = Placement)))]
    impl Resource for Collections {
        type Model = Collection;

        fn table(table: Table<Collection>) -> Table<Collection> {
            table
                .column(Collection::name)
                .column(Collection::products)
                .without_expanding()
                .column(Collection::products)
                .count()
                .label("Products")
                .page_sizes([PageSize::Rows(20), PageSize::Rows(50), PageSize::All])
                .per_page(PageSize::Rows(20))
                .extreme_page_links(true)
                .filter(Collection::products)
                .presence()
        }

        fn form(form: Form<Collection>) -> Form<Collection> {
            form.create_in(Place::Modal).field(Collection::name)
        }

        fn relations(relations: Relations<Collection>) -> Relations<Collection> {
            relations
                .list(Collection::products)
                .join_toggle(Placement::featured, |featured| joined!(Placement { featured }))
        }
    }

    #[laravel::input(fills = Review)]
    #[validate(anyone)]
    pub struct StoreReview {
        pub customer_email: String,
        #[validate(required, max_length(2000))]
        pub body: String,
    }

    pub struct Reviews;

    #[navis::resource(input = StoreReview, relations(customer(owner = Customer::email)))]
    impl Resource for Reviews {
        type Model = Review;
    }

    fn groups(table: Table<Order>) -> Table<Order, impl Complete> {
        table
            .group_rows_by(Order::status)
            .group_rows_by(Order::customer)
            .group_rows_by(Order::placed_at)
    }
}

/// Rows in the order users give them.
mod row_order {
    use laravel::db::Transaction;
    use laravel::model::model;
    use navis::Table;
    use navis::table::Complete;

    #[model]
    pub struct Collection {
        pub id: i64,
        pub name: String,
        pub position: Option<i32>,
    }

    fn nothing_yet(table: Table<Collection>) -> Table<Collection, impl Complete> {
        table.empty_state("No products yet", "Add the first one or import a list.")
    }

    fn row_order(table: Table<Collection>) -> Table<Collection, impl Complete> {
        table.column(Collection::name).reorderable_rows(Collection::position)
    }

    async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
        tx.schema()
            .alter("collections", |table| {
                table.integer("position").nullable();
            })
            .await
    }
}

/// A relation whose related model has two relations back.
mod forum {
    use laravel::model::{BelongsTo, HasMany, model};
    use navis::Resource;

    #[model]
    pub struct Topic {
        pub id: i64,
        pub title: String,
        #[has_many]
        pub replies: HasMany<Reply>,
    }

    /// A reply belongs to its topic and may quote another one.
    #[model]
    pub struct Reply {
        pub id: i64,
        pub topic_id: i64,
        pub quoted_topic_id: Option<i64>,
        pub body: String,
        #[belongs_to]
        pub topic: BelongsTo<Topic>,
        #[belongs_to(foreign_key = "quoted_topic_id")]
        pub quoted: BelongsTo<Option<Topic>>,
    }

    pub struct Topics;

    #[navis::resource(relations(replies(by = Reply::topic)))]
    impl Resource for Topics {
        type Model = Topic;
    }

    pub struct Replies;

    #[navis::resource(relations(topic, quoted))]
    impl Resource for Replies {
        type Model = Reply;
    }
}

/// A morph-to and what it leads to, from `docs/relations.md`.
mod comments {
    use laravel::model::{MorphTo, MorphType, model, morph};
    use navis::{Form, MorphKind, Resource, Table};

    use super::rows_guide::Quote;
    use super::shop::Collection;

    #[morph]
    pub enum Commentable {
        Collection(Collection),
        Quote(Quote),
    }

    #[model]
    pub struct Comment {
        pub id: i64,
        pub body: String,
        pub commentable_type: MorphType<Commentable>,
        pub commentable_id: i64,
        #[morph_to]
        pub commentable: MorphTo<Commentable>,
    }

    #[laravel::input(fills = Comment)]
    #[validate(anyone)]
    pub struct StoreComment {
        #[validate(required)]
        pub body: String,
        pub commentable_type: MorphKind<MorphType<Commentable>>,
        pub commentable_id: i64,
    }

    pub struct Comments;

    #[navis::resource(input = StoreComment, relations(commentable))]
    impl Resource for Comments {
        type Model = Comment;

        fn table(table: Table<Comment>) -> Table<Comment> {
            table
                .column(Comment::body)
                .column(Comment::commentable)
                .label("On")
                .filter(Comment::commentable)
        }

        fn form(form: Form<Comment>) -> Form<Comment> {
            form.field(Comment::commentable).label("On").field(Comment::body)
        }
    }
}

/// Pictures and colours in a table, from `docs/tables.md`.
mod pictures {
    use laravel::db::Json;
    use laravel::model::model;
    use navis::csp::{Csp, Source};
    use navis::{Complete, Panel, Table};

    use crate::support::User;

    #[model]
    pub struct Product {
        pub id: i64,
        pub name: String,
        pub photo: Option<String>,
        pub gallery: Option<Json<Vec<String>>>,
        pub color: Option<String>,
    }

    fn table(table: Table<Product>) -> Table<Product, impl Complete> {
        table
            .column(Product::photo)
            .image()
            .round()
            .column(Product::name)
            .column(Product::gallery)
            .image()
            .column(Product::color)
            .swatch()
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new().content_security_policy(Csp::new().img(Source::host("images.example.com")))
    }
}

/// A colour from the row and code in a cell, from `docs/tables.md`.
mod visits {
    use laravel::model::model;
    use navis::block::CodeLanguage;
    use navis::{Color, Complete, Table};

    #[model]
    pub struct Visit {
        pub id: i64,
        pub method: String,
        pub status: i32,
    }

    #[model]
    pub struct SlowQuery {
        pub id: i64,
        pub sql: String,
        pub path: Option<String>,
    }

    fn visits(table: Table<Visit>) -> Table<Visit, impl Complete> {
        table
            .column(Visit::method)
            .badge()
            .color_for("GET", Color::Success)
            .color_for("DELETE", Color::Danger)
            .column(Visit::status)
            .badge()
            .color_by(|visit: &Visit| match visit.status {
                500.. => Some(Color::Danger),
                400..500 => Some(Color::Warning),
                _ => None,
            })
    }

    fn slow_queries(table: Table<SlowQuery>) -> Table<SlowQuery, impl Complete> {
        table
            .column(SlowQuery::sql)
            .label("Query")
            .code(CodeLanguage::Sql)
            .wrap()
            .column(SlowQuery::path)
            .code(CodeLanguage::Text)
            .limit(60)
    }
}

/// The panel's settings the guides show.
mod settings {
    use laravel::time::Weekday;
    use navis::{AfterSave, Columns, Panel, Place, RelatedLayout};

    use crate::support::User;

    fn panel() -> Panel<User> {
        Panel::<User>::new()
            .form_columns(Columns::Three)
            .first_day(Weekday::Monday)
            .chip_values(3)
            .creatable_pickers(true)
            .editable_pickers(true)
    }

    fn quiet() -> Panel<User> {
        Panel::<User>::new().close_on_click_away(false).warn_unsaved(false)
    }

    fn checked() -> Panel<User> {
        Panel::<User>::new().precognitive(true)
    }

    fn stacked() -> Panel<User> {
        Panel::<User>::new().related_layout(RelatedLayout::Stacked)
    }

    fn panel_views() -> Panel<User> {
        Panel::<User>::new().view_in(Place::Modal)
    }

    fn after_saving() -> Panel<User> {
        Panel::<User>::new()
            .after_create(AfterSave::Edit)
            .after_update(AfterSave::View)
    }
}

/// Empty values on a record's page, for the panel and for a page.
mod empty_values {
    use navis::{Complete, Empty, Panel, RecordView};

    use crate::shop::Product;
    use crate::support::User;

    fn panel() -> Panel<User> {
        Panel::<User>::new().view_empty(Empty::Hide)
    }

    fn view(view: RecordView<Product>) -> RecordView<Product, impl Complete> {
        view.empty(Empty::Hide)
            .detail(Product::name)
            .detail(Product::released_on)
            .detail(Product::sale_ends_at)
            .empty(Empty::Placeholder)
    }
}

/// Tabs over a list, filters that start set and footers, from `docs/tables.md`.
mod tabs_guide {
    use laravel::model::model;
    use laravel::prelude::ToSpan;
    use laravel::time::Timestamp;
    use navis::{Complete, Currency, PageContext, Resource, Table};

    use super::shop::OrderStatus;
    use crate::support::User;

    #[model]
    pub struct Order {
        pub id: i64,
        pub status: OrderStatus,
        pub seller_id: i64,
        pub total_cents: i64,
        pub placed_at: Timestamp,
    }

    pub struct SellersOrders;

    #[navis::resource]
    impl Resource for SellersOrders {
        type Model = Order;

        fn table(table: Table<Order>) -> Table<Order> {
            table
                .tab("Unpaid", Order::status.eq(OrderStatus::Placed))
                .tab(
                    "On its way",
                    Order::status.eq(OrderStatus::Paid) | Order::status.eq(OrderStatus::Shipped),
                )
                .tab_using("Mine", async |cx: PageContext<User>| {
                    Ok(Order::seller_id.eq(cx.user().id))
                })
        }
    }

    fn starting(table: Table<Order>) -> Table<Order, impl Complete> {
        table
            .filter(Order::status)
            .default_value(OrderStatus::Placed)
            .default_value(OrderStatus::Paid)
            .filter(Order::placed_at)
            .default_range(|today| today.saturating_sub(30.days())..=today)
    }

    fn footers(table: Table<Order>) -> Table<Order, impl Complete> {
        table
            .column(Order::total_cents)
            .money_minor(Currency::USD)
            .footer_sum()
            .footer_avg()
            .column(Order::placed_at)
            .footer_range()
    }

    fn remembered(table: Table<Order>) -> Table<Order, impl Complete> {
        table.remember(true)
    }
}

/// Rows that aren't records, from `docs/tables.md`. The DuckDB example is in
/// `navis-duckdb/tests/docs.rs`.
mod rows_from_elsewhere_guide {
    use laravel::Enum;
    use laravel::time::Timestamp;
    use navis::block::DataTable;
    use navis::{
        AllRows, CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Currency, Icon, Page, PageContext, Rows,
        Table, TableAsk, TableData,
    };
    use serde::{Deserialize, Serialize};

    use crate::support::User;

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Carrier {
        Post,
        Courier,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Zone {
        Domestic,
        World,
    }

    #[derive(Clone, Debug, navis::TableRow)]
    pub struct Rate {
        #[table_row(key)]
        pub code: String,
        pub carrier: Carrier,
        pub zone: Zone,
        pub price_cents: i64,
        pub days: i64,
        pub tracked: bool,
    }

    fn rate_card() -> Vec<Rate> {
        let rate = |code: &str, carrier, zone, price_cents, days, tracked| Rate {
            code: code.to_owned(),
            carrier,
            zone,
            price_cents,
            days,
            tracked,
        };
        vec![
            rate("R-1", Carrier::Post, Zone::Domestic, 450, 3, false),
            rate("R-2", Carrier::Courier, Zone::World, 6990, 4, true),
        ]
    }

    /// What a tab of the rates keeps.
    pub enum Kept {
        Tracked,
    }

    #[derive(Default)]
    pub struct ShippingRates;

    #[navis::table_data]
    impl TableData for ShippingRates {
        type Row = Rate;
        type Narrow = Kept;

        fn table(table: Table<ShippingRates>) -> Table<ShippingRates> {
            table
                .column(Rate::carrier)
                .badge()
                .searchable()
                .sortable()
                .column(Rate::zone)
                .sortable()
                .column(Rate::price_cents)
                .money_minor(Currency::USD)
                .sortable()
                .footer_range()
                .column(Rate::days)
                .sortable()
                .footer_avg()
                .filter(Rate::carrier)
                .filter(Rate::price_cents)
                .tab("Tracked", Kept::Tracked)
                .group_rows_by(Rate::carrier)
        }

        async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Rate>> {
            Ok(AllRows::new(in_tab(&ask)).rows(&ask))
        }

        async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
            Ok(Some(AllRows::new(in_tab(&ask)).count(&ask)))
        }
    }

    impl CanSearch for ShippingRates {}
    impl CanSort for ShippingRates {}
    impl CanFilter for ShippingRates {}
    impl CanTab for ShippingRates {}
    impl CanTotal for ShippingRates {}
    impl CanGroup for ShippingRates {}

    /// The rates of the tab open.
    fn in_tab(ask: &TableAsk<'_, ShippingRates>) -> Vec<Rate> {
        let tracked_only = matches!(ask.tab(), Some(Kept::Tracked));
        rate_card()
            .into_iter()
            .filter(|rate| rate.tracked || !tracked_only)
            .collect()
    }

    #[navis::page(icon = Icon::Truck, label = "Shipping rates")]
    async fn shipping_rates(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Shipping rates").add(DataTable::<ShippingRates>::new()))
    }

    #[derive(Clone, Debug, navis::TableRow)]
    pub struct Mail {
        #[table_row(key)]
        pub id: String,
        pub to: String,
        pub subject: String,
        pub sent_at: Timestamp,
    }

    /// A page of the mail service's answer.
    struct Sent {
        mails: Vec<Mail>,
        more: bool,
    }

    /// The mail service, as its client would be.
    struct MailApi;

    impl MailApi {
        async fn sent(_search: Option<&str>, _offset: u64, _limit: u64) -> navis::Result<Sent> {
            Ok(Sent {
                mails: Vec::new(),
                more: false,
            })
        }
    }

    #[derive(Default)]
    pub struct SentMail;

    #[navis::table_data]
    impl TableData for SentMail {
        type Row = Mail;
        type Narrow = ();

        fn table(table: Table<SentMail>) -> Table<SentMail> {
            table
                .column(Mail::to)
                .searchable()
                .column(Mail::subject)
                .column(Mail::sent_at)
                .since()
                .without_count()
        }

        async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Mail>> {
            let page = MailApi::sent(ask.search(), ask.offset(), ask.limit()).await?;
            Ok(Rows::more(page.mails, page.more))
        }
    }

    impl CanSearch for SentMail {}
}

/// Columns, fields and details some users don't get, from `docs/tables.md`, `docs/forms.md` and
/// `docs/record-pages.md`.
mod allowed_guide {
    use laravel::model::model;
    use navis::{Complete, Currency, Form, PageContext, RecordView, Table};

    use crate::shop::Category;
    use crate::support::User;

    #[model]
    pub struct Product {
        pub id: i64,
        pub name: String,
        pub category: Category,
        pub price_cents: i64,
        pub cost_cents: Option<i64>,
    }

    fn table(table: Table<Product>) -> Table<Product, impl Complete> {
        table
            .column(Product::name)
            .column(Product::cost_cents)
            .money_minor(Currency::USD)
            .sortable()
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .filter(Product::cost_cents)
            .filter(Product::category)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }

    fn form(form: Form<Product>) -> Form<Product, impl Complete> {
        form.field(Product::price_cents)
            .field(Product::cost_cents)
            .money_minor(Currency::USD)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }

    fn view(view: RecordView<Product>) -> RecordView<Product, impl Complete> {
        view.detail(Product::name)
            .detail(Product::cost_cents)
            .money_minor(Currency::USD)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }
}

/// Cells edited in the table, from `docs/tables.md`.
mod editable_guide {
    use laravel::model::model;
    use navis::{Complete, Currency, Table};

    use crate::shop::OrderStatus;

    #[model]
    pub struct Product {
        pub id: i64,
        pub name: String,
        pub stock: i32,
        pub status: OrderStatus,
        pub is_featured: bool,
        pub price_cents: i64,
    }

    fn table(table: Table<Product>) -> Table<Product, impl Complete> {
        table
            .column(Product::name)
            .column(Product::stock)
            .editable()
            .column(Product::status)
            .badge()
            .editable()
            .column(Product::is_featured)
            .editable()
            .column(Product::price_cents)
            .money_minor(Currency::USD)
            .editable()
    }
}

/// The application starts with every resource of the guides: their relations, lists, cards,
/// columns and filters pass the checks the panel makes at start.
#[tokio::test]
async fn the_guides_resources_start_the_panel() -> laravel::Result<()> {
    let (_app, _admin, _customer) = support::app(sqlite()).await?;
    Ok(())
}

/// A plugin from its first page to its settings, and the application's changes to it, from
/// `docs/plugins.md`.
mod plugin_start_guide {
    mod written {
        use laravel::foundation::ServiceProvider;
        use navis::block::Text;
        use navis::{Extension, Page, PageContext, PanelUser, Plugin};

        pub struct Reviews;

        impl ServiceProvider for Reviews {}

        impl<U: PanelUser> Plugin<U> for Reviews {
            const NAME: &'static str = "navis-reviews";

            fn extend(&self, panel: Extension<U>) -> Extension<U> {
                panel.page::<reviews>()
            }
        }

        #[navis::page(plugin)]
        pub async fn reviews<U: PanelUser>(_cx: PageContext<U>) -> navis::Result<Page> {
            Ok(Page::new("Reviews").add(Text::new("Nothing here yet.")))
        }
    }

    use std::marker::PhantomData;

    use laravel::foundation::ServiceProvider;
    use laravel::model::model;
    use navis::{Extension, Operation, PageContext, PageSize, Panel, PanelUser, Plugin, Resource};

    use crate::support::User;

    #[model]
    pub struct Review {
        pub id: i64,
        pub author: String,
        pub stars: i32,
    }

    pub struct Reviews {
        per_page: u16,
    }

    impl Reviews {
        pub fn new() -> Self {
            Self { per_page: 25 }
        }

        pub fn per_page(mut self, rows: u16) -> Self {
            self.per_page = rows;
            self
        }
    }

    impl ServiceProvider for Reviews {}

    impl<U: PanelUser> Plugin<U> for Reviews {
        const NAME: &'static str = "navis-reviews";

        fn extend(&self, panel: Extension<U>) -> Extension<U> {
            let rows = PageSize::Rows(self.per_page);
            panel
                .resource::<ReviewList<U>>()
                .adjust::<ReviewList<U>>(|reviews| reviews.table(move |table| table.per_page(rows)))
        }
    }

    pub struct ReviewList<U>(PhantomData<fn() -> U>);

    #[navis::resource(plugin)]
    impl<U: PanelUser> Resource for ReviewList<U> {
        type Model = Review;
        const PLURAL_LABEL: Option<&'static str> = Some("Reviews");

        async fn allowed(cx: &PageContext<U>, operation: Operation<'_, Review>) -> bool {
            match operation {
                Operation::Delete(review) => review.author == cx.user().name(),
                _ => true,
            }
        }
    }

    fn with_its_settings() -> Panel<User> {
        Panel::<User>::new().plugin(Reviews::new().per_page(50))
    }

    async fn only_admins(cx: &PageContext<User>, operation: Operation<'_, Review>) -> bool {
        cx.user().is_admin && !matches!(operation, Operation::Create)
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new()
            .plugin(Reviews::new())
            .adjust::<ReviewList<User>>(|reviews| {
                reviews
                    .plural_label("What customers say")
                    .table(|table| table.column(Review::stars).sortable())
                    .allowed(only_admins)
            })
    }

    /// The panel of the guide starts, so its plugin and its changes agree.
    #[tokio::test]
    async fn the_panel_of_the_guide_starts() -> laravel::Result<()> {
        for panel in [with_its_settings(), panel()] {
            crate::support::app_with(super::sqlite(), move |_| panel).await?;
        }
        Ok(())
    }
}

/// The kind and its option of `docs/plugins.md`, as a plugin crate writes them.
mod plugin_guide {
    use laravel::model::model;
    use navis::{Action, Actions, Icon, Permission, Resource, url};

    #[model]
    pub struct Product {
        pub id: i64,
        pub name: String,
        pub stock: i32,
    }

    use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
    use navis::{Align, Color, WholeNumber};

    /// How many are left: a red badge at none, an amber one at `low` or fewer.
    pub struct StockLevel {
        low: f64,
    }

    impl StockLevel {
        pub fn new(low: u32) -> Self {
            Self { low: f64::from(low) }
        }
    }

    impl<T: WholeNumber> ColumnKind<T> for StockLevel {
        fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
            let Some(left) = value.as_number() else {
                return CellContent::text(value.plain());
            };
            let text = cx.number(left, 0);
            if left <= 0.0 {
                CellContent::badge(text).color(Color::Danger)
            } else if left <= self.low {
                CellContent::badge(text).color(Color::Warning)
            } else {
                CellContent::text(text)
            }
        }

        fn align(&self) -> Align {
            Align::End
        }
    }

    use laravel::model::Model;
    use navis::record_view::SingleValueCursor;
    use navis::table::ColumnCursor;
    use navis::{RecordView, Table};

    pub trait StockLevelColumns<T> {
        #[must_use]
        fn stock_level(self, low: u32) -> Self
        where
            T: WholeNumber;
    }

    impl<M: Model, C: ColumnCursor<Value = T>, T> StockLevelColumns<T> for Table<M, C> {
        fn stock_level(self, low: u32) -> Self
        where
            T: WholeNumber,
        {
            self.kind(StockLevel::new(low))
        }
    }

    impl<M: Model, C: SingleValueCursor<Value = T>, T> StockLevelColumns<T> for RecordView<M, C> {
        fn stock_level(self, low: u32) -> Self
        where
            T: WholeNumber,
        {
            self.kind(StockLevel::new(low))
        }
    }

    pub struct StockedProducts;

    #[navis::resource]
    impl Resource for StockedProducts {
        type Model = Product;

        fn table(table: Table<Product>) -> Table<Product> {
            table.column(Product::name).column(Product::stock).stock_level(5)
        }
    }

    /// A copy of a record from the guide's public parts.
    pub struct CopiedProducts;

    #[navis::resource]
    impl Resource for CopiedProducts {
        type Model = Product;

        fn actions(actions: Actions<Product>) -> Actions<Product> {
            actions.row(
                Action::new("copy")
                    .label("Duplicate")
                    .icon(Icon::Copy)
                    .permission(Permission::Replicate)
                    .link(|product: &Product| url::replicate::<CopiedProducts>(product).except([Product::name])),
            )
        }
    }

    /// The filter kind and its option of the guide.
    mod filters {
        use super::Product;
        use laravel::model::Model;
        use navis::{Resource, Table};

        use laravel::db::{Condition, Expr};
        use navis::WholeNumber;
        use navis::kind::{FilterContext, FilterControl, FilterKind};

        /// The rows with `low` or fewer left: `?stock=low`.
        pub struct LowStock {
            low: i64,
        }

        impl<T: WholeNumber> FilterKind<T> for LowStock {
            type Chosen = bool;

            fn read(&self, text: &str) -> Option<bool> {
                (text == "low").then_some(true)
            }

            fn write(&self, _: &bool) -> String {
                "low".to_owned()
            }

            fn condition(&self, column: Expr, _: &bool, _: &FilterContext<'_>) -> Option<Condition> {
                Some(column.le(self.low))
            }

            fn control(&self, chosen: Option<&bool>, cx: &FilterContext<'_>) -> FilterControl {
                FilterControl::choices([("low", cx.text("Few left"))]).ticked(chosen.map(|_| "low"))
            }

            fn chip(&self, _: &bool, cx: &FilterContext<'_>) -> String {
                cx.text("Few left")
            }
        }

        use navis::table::FilterCursor;

        pub trait StockLevelFilters<T> {
            #[must_use]
            fn low_stock(self, low: u32) -> Self
            where
                T: WholeNumber;
        }

        impl<M: Model, C: FilterCursor<Value = T>, T> StockLevelFilters<T> for Table<M, C> {
            fn low_stock(self, low: u32) -> Self
            where
                T: WholeNumber,
            {
                self.kind(LowStock { low: i64::from(low) })
            }
        }

        pub struct LowProducts;

        #[navis::resource]
        impl Resource for LowProducts {
            type Model = Product;

            fn table(table: Table<Product>) -> Table<Product> {
                table.column(Product::name).filter(Product::stock).low_stock(5)
            }
        }
    }

    /// The field kind and its option of the guide.
    mod fields {
        use super::Product;

        use navis::WholeNumber;
        use navis::kind::{Control, FieldContext, FieldKind, Sent};

        /// A count typed as people write it, `1,200` or `1 200`, with "pcs" after the box.
        pub struct StockCount;

        impl<T: WholeNumber> FieldKind<T> for StockCount {
            fn control(&self, cx: &FieldContext<'_>) -> Control {
                Control::text().decimal_keys().suffix(cx.text("pcs"))
            }

            fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
                // What groups thousands goes; the reader's decimal separator stays, and fails.
                let decimal = cx.decimal_separator();
                let digits: String = sent
                    .chars()
                    .filter(|c| !c.is_whitespace() && (*c == decimal || !matches!(c, ',' | '.')))
                    .collect();
                if digits.is_empty() {
                    return Sent::value("");
                }
                match digits.parse::<i64>() {
                    Ok(count) => Sent::value(count.to_string()),
                    Err(_) => Sent::invalid(cx.text("Not a number of items.")),
                }
            }
        }

        use laravel::model::Model;
        use navis::form::cursor::FieldCursor;
        use navis::{Form, InputForm};

        pub trait StockCountFields<T> {
            #[must_use]
            fn stock_count(self) -> Self
            where
                T: WholeNumber;
        }

        impl<M: Model, C: FieldCursor<Value = T>, T, I> StockCountFields<T> for Form<M, C, I> {
            fn stock_count(self) -> Self
            where
                T: WholeNumber,
            {
                self.kind(StockCount)
            }
        }

        impl<I, C: FieldCursor<Value = T>, T, R> StockCountFields<T> for InputForm<I, C, R> {
            fn stock_count(self) -> Self
            where
                T: WholeNumber,
            {
                self.kind(StockCount)
            }
        }

        #[laravel::input(fills = Product)]
        #[validate(anyone)]
        pub struct StoreProduct {
            pub name: String,
            pub stock: i32,
        }

        pub struct CountedProducts;

        #[navis::resource(input = StoreProduct)]
        impl navis::Resource for CountedProducts {
            type Model = Product;

            fn form(form: Form<Product>) -> Form<Product> {
                form.field(Product::stock).stock_count()
            }
        }
    }
}

/// A plugin that draws a block and a control with templates of its own, from `docs/plugins.md`.
mod plugin_views_guide {
    use std::marker::PhantomData;

    use laravel::foundation::ServiceProvider;
    use navis::kind::{Control, FieldContext, FieldKind};
    use navis::{Extension, Language, PanelUser, Plugin, Textual};

    pub struct ActivityLog<U>(PhantomData<fn() -> U>);

    impl<U: PanelUser> ServiceProvider for ActivityLog<U> {}

    impl<U: PanelUser> Plugin<U> for ActivityLog<U> {
        const NAME: &'static str = "navis-activity";

        fn extend(&self, panel: Extension<U>) -> Extension<U> {
            panel
                .templates(laravel::embed!("resources/views"))
                .assets(laravel::embed!("public"))
                .translations(Language::Uk, include_str!("../lang/uk.json"))
        }
    }

    use laravel::view::data;
    use navis::block::{Block, Template};

    #[derive(serde::Serialize)]
    pub struct Change {
        pub what: String,
        pub by: String,
    }

    pub struct Timeline(Template);

    impl Timeline {
        pub fn new(changes: Vec<Change>) -> Self {
            Self(
                Template::new("navis-activity::timeline", data! { changes })
                    .stylesheet("navis-activity", "timeline.css")
                    .script("navis-activity", "timeline.js"),
            )
        }
    }

    impl From<Timeline> for Block {
        fn from(timeline: Timeline) -> Self {
            timeline.0.into()
        }
    }

    pub struct Counted {
        most: u32,
    }

    impl<T: Textual> FieldKind<T> for Counted {
        fn control(&self, _: &FieldContext<'_>) -> Control {
            let most = self.most;
            Control::template(
                Template::new("navis-activity::counted", data! { most }).script("navis-activity", "counted.js"),
            )
        }
    }
}

/// A plugin's page for the application's records, and an action it adds to one of its resources.
mod plugin_records_guide {
    use std::marker::PhantomData;

    use laravel::foundation::ServiceProvider;
    use laravel::model::model;
    use navis::block::Text;
    use navis::{
        Action, AnyRecord, Done, Extension, Page, PageContext, Panel, PanelUser, Plugin, RecordContext, Records,
    };

    use super::shop::{Order, Orders, Products};
    use crate::support::User;

    #[model]
    pub struct Activity {
        pub id: i64,
        pub what: String,
        pub subject_type: Option<String>,
        pub subject_id: Option<i64>,
    }

    #[navis::page(label = "History")]
    async fn history<U: PanelUser>(_cx: PageContext<U>, record: AnyRecord) -> navis::Result<Page> {
        let changes = Activity::query()
            .filter(Activity::subject_type.eq(record.morph_name()))
            .filter(Activity::subject_id.eq(record.key().parse::<i64>().ok()))
            .latest(Activity::id)
            .get()
            .await?;
        let mut page = Page::new(format!("History of {}", record.title()));
        for change in changes {
            page = page.add(Text::new(change.what));
        }
        Ok(page)
    }

    pub struct History<U> {
        on: Records,
        user: PhantomData<fn() -> U>,
    }

    impl<U: PanelUser> History<U> {
        pub fn on(records: Records) -> Self {
            Self {
                on: records,
                user: PhantomData,
            }
        }
    }

    impl<U: PanelUser> ServiceProvider for History<U> {}

    impl<U: PanelUser> Plugin<U> for History<U> {
        const NAME: &'static str = "navis-history";

        fn extend(&self, panel: Extension<U>) -> Extension<U> {
            panel.record_page::<history>(self.on.clone())
        }
    }

    fn with_the_plugin() -> Panel<User> {
        Panel::<User>::new().plugin(History::on(Records::of::<Orders>().and::<Products>()))
    }

    async fn print(_cx: RecordContext<User, Order>) -> navis::Result<Done> {
        Ok(Done::notice("Printed"))
    }

    fn with_an_action() -> Panel<User> {
        Panel::<User>::new().adjust::<Orders>(|orders| {
            orders.actions(|actions| {
                actions
                    .row(Action::new("Print").on_record().run(print))
                    .without_delete()
            })
        })
    }
}

/// Every Rust block of the guides is code of this file, compared without white space.
#[test]
fn every_rust_block_of_the_guides_is_in_this_file() {
    let squeeze = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    // The DuckDB example is compiled by `navis-duckdb`, which builds DuckDB.
    let here = squeeze(
        &[
            include_str!("docs.rs"),
            include_str!("../../navis-duckdb/tests/docs.rs"),
        ]
        .concat(),
    );
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
    let mut checked = 0;
    let mut missing = Vec::new();
    let mut pages: Vec<_> = std::fs::read_dir(&docs)
        .expect("the docs directory")
        .map(|entry| entry.expect("a docs entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    pages.sort();
    for page in pages {
        let text = std::fs::read_to_string(&page).expect("a guide");
        let mut block: Option<String> = None;
        for line in text.lines() {
            match (&mut block, line.trim_start()) {
                (None, "```rust") => block = Some(String::new()),
                (Some(code), "```") => {
                    checked += 1;
                    if !here.contains(&squeeze(code)) {
                        missing.push(format!("{}:\n{code}", page.display()));
                    }
                    block = None;
                }
                (Some(code), _) => {
                    code.push_str(line);
                    code.push('\n');
                }
                (None, _) => {}
            }
        }
    }
    assert!(checked > 0, "no Rust blocks found in {}", docs.display());
    assert!(
        missing.is_empty(),
        "blocks not in tests/docs.rs:\n\n{}",
        missing.join("\n\n")
    );
}

/// What a table shows of an encrypted column, from `docs/forms.md`.
mod encrypted_guide {
    use laravel::crypt::Encrypted;
    use laravel::model::model;
    use navis::{Complete, Table};

    #[model]
    pub struct Account {
        pub id: i64,
        #[serde(skip)]
        pub iban: Encrypted<String>,
    }

    #[rustfmt::skip]
    fn table(table: Table<Account>) -> Table<Account, impl Complete> {
        table
            .computed("iban", |account: &Account| account.iban.chars().take(4).collect::<String>() + "…")
    }
}

/// Fields per form, replicate, and the built-in actions taken away, from `docs/forms.md` and
/// `docs/actions.md`.
mod per_form_guide {
    use laravel::model::{BelongsTo, CreateBuilder, model};
    use laravel::validation::Sometimes;
    use navis::{Action, Actions, Original, PageContext};

    use crate::support::User;

    #[model]
    pub struct Post {
        pub id: i64,
        pub title: String,
        pub slug: String,
        pub author_id: Option<i64>,
        pub password: Option<String>,
        pub notes: Option<String>,
        #[belongs_to]
        pub author: BelongsTo<Option<User>>,
    }

    #[model]
    pub struct Tag {
        pub id: i64,
        pub name: String,
    }

    #[laravel::input(fills = Post)]
    #[validate(anyone)]
    pub struct PostInput {
        #[validate(required)]
        pub title: String,
        #[validate(required)]
        pub slug: Sometimes<String>,
        pub author_id: Sometimes<Option<i64>>,
        pub password: Sometimes<Option<String>>,
        pub notes: Sometimes<Option<String>>,
    }

    mod fields {
        use super::Post;
        use navis::{Complete, Form};

        #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
        fn form(form: Form<Post>) -> Form<Post, impl Complete> {
            form.field(Post::slug)
                .disabled_on_edit()
                .field(Post::author)
                .disabled()
                .field(Post::password)
                .only_on_create()
                .field(Post::notes)
                .only_on_edit()
        }
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn actions(actions: Actions<Post>) -> Actions<Post> {
        actions.row(Action::replicate().except([Post::slug]).on_record())
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    async fn store(
        _cx: PageContext<User>,
        original: Option<Original<Post>>,
        _input: &PostInput,
        create: CreateBuilder<Post>,
    ) -> navis::Result<Post> {
        match original {
            Some(original) => {
                create
                    .set(Post::notes, Some(format!("A copy of {}", original.title)))
                    .await
            }
            None => create.await,
        }
    }

    mod taken_away {
        use super::Tag;
        use navis::Actions;

        #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
        fn actions(actions: Actions<Tag>) -> Actions<Tag> {
            actions.without_delete().without_create().without_edit()
        }
    }
}

/// The block among a form's fields, from `docs/forms.md`.
mod form_block {
    use navis::block::Callout;
    use navis::{Complete, Form};

    use super::shop::Product;

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn form(form: Form<Product>) -> Form<Product, impl Complete> {
        form.field(Product::name)
            .block(Callout::new("Prices include tax"))
            .field(Product::price_cents)
    }
}

/// Choices laid out on the form, suggestions and the first field, from `docs/forms.md`.
mod choices_guide {
    use navis::{Complete, Form};

    use super::shop::{Customer, Product};

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn product(form: Form<Product>) -> Form<Product, impl Complete> {
        form.field(Product::status).buttons().field(Product::category).radio()
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn customer(form: Form<Customer>) -> Form<Customer, impl Complete> {
        form.field(Customer::name)
            .autofocus()
            .field(Customer::city)
            .suggestions(["Odesa", "Gdansk", "Rotterdam"])
    }
}

/// Fields shown on a condition, from `docs/forms.md`.
mod condition_guide {
    use laravel::time::civil::Date;
    use laravel::validation::Sometimes;
    use navis::{Complete, Form};

    use crate::shop::{Product, Status};

    #[laravel::input(fills = Product)]
    #[validate(anyone)]
    pub struct StoreProduct {
        pub status: Status,
        #[validate(required_if(status, "active"))]
        pub released_on: Sometimes<Option<Date>>,
    }

    fn form(form: Form<Product>) -> Form<Product, impl Complete> {
        form.field(Product::status)
            .field(Product::released_on)
            .visible_when(Product::status, Status::Active)
    }
}

/// Options that fit another field, from `docs/forms.md`.
mod options_for_guide {
    use laravel::Enum;
    use laravel::model::{BelongsTo, model};
    use navis::{Complete, Form};
    use serde::{Deserialize, Serialize};

    use super::shop::Customer;

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    pub enum Category {
        Rope,
        Sails,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    pub enum Size {
        Small,
        Large,
    }

    impl Category {
        fn sizes(self) -> Vec<Size> {
            match self {
                Self::Rope => vec![Size::Small, Size::Large],
                Self::Sails => vec![Size::Large],
            }
        }
    }

    #[model]
    pub struct Address {
        pub id: i64,
        pub customer_id: i64,
        pub street: String,
    }

    #[model]
    pub struct Parcel {
        pub id: i64,
        pub customer_id: i64,
        pub address_id: Option<i64>,
        pub category: Category,
        pub size: Option<Size>,
        #[belongs_to]
        pub customer: BelongsTo<Customer>,
        #[belongs_to]
        pub address: BelongsTo<Option<Address>>,
    }

    fn form(form: Form<Parcel>) -> Form<Parcel, impl Complete> {
        form.field(Parcel::customer)
            .field(Parcel::address)
            .options_for(Parcel::customer, |addresses, customer: i64| {
                addresses.filter(Address::customer_id.eq(customer))
            })
            .field(Parcel::category)
            .field(Parcel::size)
            .choices_for(Parcel::category, |category: Category| category.sizes())
    }
}

/// Fields checked as they are filled in, from `docs/forms.md`.
mod precognitive_guide {
    use navis::{Complete, Form};

    use super::shop::Order;

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn form(form: Form<Order>) -> Form<Order, impl Complete> {
        form.precognitive(true).field(Order::number).field(Order::customer)
    }
}

/// Tabs, steps and fieldsets, from `docs/forms.md`.
mod form_layout_guide {
    use navis::{Columns, Complete, Form, Icon};

    use super::shop::Product;

    mod tabs {
        use super::*;

        #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
        fn form(form: Form<Product>) -> Form<Product, impl Complete> {
            form.field(Product::name)
                .tab("General")
                .icon(Icon::FileText)
                .field(Product::sku)
                .field(Product::category)
                .tab("Pricing")
                .icon(Icon::Tag)
                .field(Product::status)
                .fieldset("Price")
                .columns(Columns::Two)
                .field(Product::price_cents)
                .field(Product::released_on)
                .section("Sale")
                .collapsed()
                .field(Product::sale_ends_at)
        }
    }

    mod steps {
        use super::*;

        #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
        fn form(form: Form<Product>) -> Form<Product, impl Complete> {
            form.step("Product")
                .description("What it is and how it is called.")
                .field(Product::name)
                .field(Product::sku)
                .field(Product::category)
                .step("Price")
                .field(Product::status)
                .field(Product::price_cents)
        }
    }
}

/// A file field, named through the input struct, from `docs/forms.md`.
mod files_guide {
    use laravel::http::UploadedFile;
    use laravel::model::model;
    use navis::{Complete, FileKind, Form};

    #[model]
    pub struct Manual {
        pub id: i64,
        pub title: String,
        pub file: Option<String>,
    }

    #[laravel::input(fills = Manual)]
    #[validate(anyone)]
    #[derive(navis::Fields)]
    pub struct StoreManual {
        pub title: String,
        #[fill(skip)]
        #[validate(max_kilobytes(8192))]
        pub file: Option<UploadedFile>,
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn form(form: Form<Manual>) -> Form<Manual, impl Complete> {
        form.field(StoreManual::file).accept(FileKind::Pdf).directory("manuals")
    }
}

/// A page form's fields, from `docs/pages.md`.
mod input_fields_guide {
    use navis::{Complete, Done, InputForm, PageContext};

    use crate::support::User;

    #[laravel::input]
    #[validate(anyone)]
    #[derive(navis::Fields)]
    pub struct Message {
        #[validate(required)]
        pub subject: String,
        pub body: String,
    }

    async fn send_message(_cx: PageContext<User>, message: Message) -> navis::Result<Done> {
        let _ = (message.subject, message.body);
        Ok(Done::notice("Sent"))
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn form() -> InputForm<Message, impl Complete> {
        InputForm::new()
            .run(send_message)
            .field(Message::subject)
            .label("Title")
            .placeholder("What it is about")
            .section("Text")
            .field(Message::body)
            .textarea()
            .wide()
            .helper("Plain text")
    }
}

/// A notice, from `docs/pages.md`.
mod notice_guide {
    use std::time::Duration;

    use navis::{Color, Icon, Notice, Size};

    use super::shop::{Order, Orders};

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn tell(order: &Order) {
        Notice::new("Ship delayed")
            .body("Storm in the bay")
            .color(Color::Warning)
            .icon(Icon::Ship)
            .closes_after(Duration::from_secs(10))
            .link("Track it", navis::url::record::<Orders>(order))
            .size(Size::Large)
            .send();
    }
}

/// A notice with Markdown, from `docs/pages.md`.
#[allow(dead_code, reason = "the guide's example, checked by the compiler")]
fn imported() -> navis::Notice {
    use navis::Notice;

    Notice::new("Products imported")
        .markdown("**9,988** saved, **12** to fix:\n\n- 8 without a price\n- 4 with a taken SKU")
}

/// The bell, from `docs/pages.md`.
#[allow(dead_code, reason = "the guide's examples, checked by the compiler")]
mod bell_guide {
    use navis::{Notice, Panel};

    use super::shop::{Order, Orders};
    use crate::support::User;

    mod table {
        navis::notices_table!();
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new().bell()
    }

    async fn tell(order: Order, managers: Vec<User>) -> laravel::Result<()> {
        let notice = Notice::new("New order")
            .body(&order.number)
            .link("Open", navis::url::record::<Orders>(&order));
        for manager in &managers {
            notice.keep_for(manager).await?;
        }
        Ok(())
    }
}

/// The user's account, from `docs/account.md`: a user type of its own, which verifies its email.
mod account_guide {
    use laravel::auth::{Authenticatable, EmailVerification, MustVerifyEmail, RememberToken};
    use laravel::hash::{Password, PasswordHash};
    use laravel::http::Redirect;
    use laravel::model::{model, update};
    use laravel::time::Timestamp;
    use navis::{Done, InputForm, PageContext, Panel};

    #[model]
    #[derive(Authenticatable, MustVerifyEmail)]
    pub struct User {
        pub id: i64,
        pub name: String,
        pub email: String,
        pub email_verified_at: Option<Timestamp>,
        #[serde(skip)]
        pub password: PasswordHash,
        #[serde(skip)]
        pub remember_token: Option<RememberToken>,
    }

    impl navis::PanelUser for User {
        fn name(&self) -> String {
            self.name.clone()
        }
        fn email(&self) -> String {
            self.email.clone()
        }
        fn can_access_panel(&self) -> bool {
            true
        }
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new()
            .password_reset()
            .email_verification()
            .profile(|user: &User| {
                InputForm::new()
                    .run(update_profile)
                    .fill(user)
                    .field(UpdateProfile::name)
                    .field(UpdateProfile::email)
                    .field(UpdateProfile::current_password)
                    .helper("Needed to change your email.")
            })
    }

    /// The second factor of the guide, for a user type with its field.
    mod second_factor {
        use laravel::Application;
        use laravel::auth::{Authenticatable, RememberToken, TwoFactorCredentials};
        use laravel::crypt::Encrypted;
        use laravel::db::Transaction;
        use laravel::foundation::ApplicationBuilder;
        use laravel::hash::PasswordHash;
        use laravel::model::{Users, model};
        use navis::Panel;

        #[model]
        #[derive(Authenticatable)]
        pub struct User {
            pub id: i64,
            pub email: String,
            #[serde(skip)]
            pub password: PasswordHash,
            #[serde(skip)]
            pub remember_token: Option<RememberToken>,
            #[serde(skip)]
            pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
        }

        impl navis::PanelUser for User {
            fn name(&self) -> String {
                self.email.clone()
            }
            fn email(&self) -> String {
                self.email.clone()
            }
            fn can_access_panel(&self) -> bool {
                true
            }
        }

        async fn add_the_column(tx: &mut Transaction<'_>) -> laravel::Result<()> {
            tx.schema()
                .alter("users", |table| {
                    table.text("two_factor").nullable();
                })
                .await
        }

        fn configure() -> ApplicationBuilder {
            Application::configure()
                .with_auth(|auth, _| {
                    auth.session::<Users<User>>().discover("navis");
                })
                .with_providers(|providers| {
                    providers.add(Panel::<User>::new().two_factor());
                })
        }
    }

    #[laravel::auth::page(verify_email)]
    pub async fn verify_email(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
        verification.verify().await?;
        Ok(Redirect::to("/admin"))
    }

    #[laravel::input]
    #[validate(authenticated)]
    #[derive(navis::Fields)]
    pub struct UpdateProfile {
        #[validate(required, max_length(255))]
        name: String,
        #[transform(lowercase)]
        #[validate(required, email, unique(User::email, ignore = user))]
        email: String,
        #[validate(required, current_password)]
        current_password: Password,
    }

    async fn update_profile(cx: PageContext<User>, input: UpdateProfile) -> navis::Result<Done> {
        let mut user = cx.user().clone();
        update!(user {
            name: input.name,
            email: input.email
        })
        .await?;
        Ok(Done::notice("Profile saved."))
    }
}

/// The form on a page, from `docs/pages.md`.
mod page_form_guide {
    use laravel::model::model;
    use navis::{Done, InputForm, Page, PageContext};

    use crate::support::User;

    #[model]
    pub struct Settings {
        pub id: i64,
        pub site_name: String,
    }

    #[laravel::input]
    #[validate(anyone)]
    pub struct SiteSettings {
        #[validate(required)]
        pub site_name: String,
    }

    impl SiteSettings {
        async fn save(self) -> navis::Result<()> {
            let _ = self.site_name;
            Ok(())
        }
    }

    #[navis::page(slug = "settings")]
    async fn settings(_cx: PageContext<User>) -> navis::Result<Page> {
        let current = Settings::find(1).await?;
        Ok(Page::new("Settings").add(InputForm::new().run(save_settings).fill(current)))
    }

    async fn save_settings(_cx: PageContext<User>, input: SiteSettings) -> navis::Result<Done> {
        input.save().await?;
        Ok(Done::notice("Saved"))
    }
}

/// Two forms on a record's page, each with its handler, from `docs/pages.md`.
mod page_forms_guide {
    use laravel::prelude::Inject;
    use navis::{Done, InputForm, Page, RecordContext};

    use super::shop::{Customer, Customers};
    use crate::support::User;

    pub struct Mailer;

    impl Mailer {
        fn send(&self, to: &str, body: &str) {
            let _ = (to, body);
        }
    }

    #[laravel::input]
    #[validate(anyone)]
    #[derive(navis::Fields)]
    pub struct CustomerMessage {
        #[validate(required)]
        pub body: String,
    }

    #[laravel::input]
    #[validate(anyone)]
    pub struct ChangeEmail {
        #[validate(required, email)]
        pub email: String,
    }

    #[navis::page(resource = Customers, slug = "message")]
    async fn message(_cx: RecordContext<User, Customer>) -> navis::Result<Page> {
        Ok(Page::new("Message")
            .add(
                InputForm::new()
                    .run(send_message)
                    .field(CustomerMessage::body)
                    .textarea()
                    .wide(),
            )
            .add(InputForm::new().run(change_email).submit_label("Change")))
    }

    async fn send_message(
        cx: RecordContext<User, Customer>,
        mailer: Inject<Mailer>,
        input: CustomerMessage,
    ) -> navis::Result<Done> {
        mailer.send(&cx.record().email, &input.body);
        Ok(Done::notice("Sent"))
    }

    async fn change_email(cx: RecordContext<User, Customer>, input: ChangeEmail) -> navis::Result<Done> {
        let mut customer = cx.record().clone();
        customer.update().email(input.email).await?;
        Ok(Done::notice(cx.text("Changed")))
    }
}

/// The page of a record, from `docs/pages.md`.
mod record_page_guide {
    use navis::block::{Button, Detail};
    use navis::{Page, RecordContext};

    use super::pages_guide::reports;
    use super::shop::{Order, OrderStatus, Orders};
    use crate::support::User;

    #[navis::page(resource = Orders, slug = "packing", label = "Packing", allowed = packable)]
    async fn packing(cx: RecordContext<User, Order>) -> navis::Result<Page> {
        let order = cx.record();
        Ok(Page::new(format!("Packing {}", order.number)).add(Detail::new("Lines", order.number.clone())))
    }

    fn packable(cx: &RecordContext<User, Order>) -> bool {
        cx.record().status == OrderStatus::Paid
    }

    fn links(order: &Order) -> Vec<Button> {
        vec![
            Button::link("Orders", navis::url::list::<Orders>()),
            Button::link("New order", navis::url::create::<Orders>()),
            Button::link("Open", navis::url::record::<Orders>(order)),
            Button::link("Edit", navis::url::edit::<Orders>(order)),
            Button::link("Pack", navis::url::record_page::<packing>(order)),
            Button::link("Reports", navis::url::page::<reports>()),
        ]
    }

    fn ship(order: &Order, tracking: Option<String>) -> Button {
        Button::link("Ship", navis::url::record_page::<packing>(order))
            .when(order.status != OrderStatus::Paid, Button::disabled)
            .when_some(tracking, |button, number| button.tooltip(number))
    }
}

/// The example of `docs/pages.md`.
mod pages_guide {
    use super::screens_guide::Orders;
    use super::support::{Order, User};

    use navis::block::{Button, Grid, Section, Stat, Text, Trend};
    use navis::{Color, Columns, Currency, Icon, Look, MenuGroup, Page, PageContext, Space};

    pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet).sort(1);

    #[navis::page(icon = Icon::ChartColumn, group = SALES, allowed = admins)]
    pub async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
        let orders = Order::query().count().await?;
        Ok(Page::new("Reports")
            .description("How the shop is doing")
            .actions([Button::link("All orders", navis::url::list::<Orders>()).look(Look::Outline)])
            .add(
                Grid::new(Columns::Three)
                    .gap(Space::Large)
                    .add(
                        Stat::new("Orders", orders)
                            .trend(Trend::up("12%"))
                            .color(Color::Success),
                    )
                    .add(Stat::new("Paid", cx.money(2061.5, Currency::USD))),
            )
            .add(Section::new("Low stock").add(Text::new("Braided dock line — 0"))))
    }

    fn admins(cx: &PageContext<User>) -> bool {
        cx.user().is_admin
    }
}

/// A chart, from `docs/pages.md`.
mod charts_guide {
    use navis::block::Chart;
    use navis::block::chart::Bars;
    use navis::{Color, Currency};

    struct Month {
        name: String,
        paid: f64,
        refunded: f64,
    }

    fn sales(months: Vec<Month>) -> Chart<Month, Bars> {
        Chart::bar("Sales", months, |month| month.name.clone())
            .series("Paid", |month| month.paid)
            .color(Color::Success)
            .series("Refunded", |month| month.refunded)
            .color(Color::Danger)
            .stacked()
            .money(Currency::USD)
    }
}

/// Time, code and data, from `docs/pages.md`.
mod time_code_and_data_guide {
    use std::time::Duration;

    use navis::block::{Badge, Bar, Code, CodeLanguage, HtmlPreview, JsonView, Waterfall};
    use navis::{Color, Height, Page, PageContext};

    use crate::support::User;

    struct Import {
        query: String,
        payload: serde_json::Value,
        email: String,
    }

    impl Import {
        async fn latest() -> navis::Result<Self> {
            Ok(Self {
                query: "select 1".into(),
                payload: serde_json::json!({ "number": "A-1042" }),
                email: "<p>Thank you</p>".into(),
            })
        }
    }

    #[navis::page(label = "Import log")]
    async fn import_log(_cx: PageContext<User>) -> navis::Result<Page> {
        let import = Import::latest().await?;
        let ms = Duration::from_millis;
        Ok(Page::new("Import log")
            .add(
                Waterfall::new(ms(1840))
                    .bar(Bar::new("Download the feed", ms(0), ms(310)))
                    .bar(
                        Bar::new("Insert an order", ms(310), ms(1360))
                            .depth(1)
                            .badge(Badge::new("×48"))
                            .note("INSERT INTO orders …"),
                    )
                    .bar(Bar::new("Send the emails", ms(1670), ms(170)).color(Color::Warning)),
            )
            .add(Code::new(import.query).language(CodeLanguage::Sql).copyable())
            .add(JsonView::new(&import.payload).folded_from(2))
            .add(HtmlPreview::new(import.email).height(Height::Large)))
    }
}

/// Pages with a key, from `docs/pages.md`.
mod pages_with_a_key_guide {
    use std::time::Duration;

    use laravel::routing::Params;
    use navis::block::{Button, Waterfall};
    use navis::{Page, PageContext};

    use crate::support::User;

    struct Trace {
        name: String,
        took: Duration,
    }

    impl Trace {
        async fn find(id: &str) -> navis::Result<Option<Self>> {
            Ok((id == "t1").then(|| Self {
                name: "GET /orders".into(),
                took: Duration::from_millis(120),
            }))
        }
    }

    #[navis::page(label = "Trace")]
    async fn trace(_cx: PageContext<User>, Params(id): Params<String>) -> navis::Result<Page> {
        let trace = Trace::find(&id).await?.ok_or_else(|| laravel::abort(404))?;
        Ok(Page::new(trace.name).add(Waterfall::new(trace.took)))
    }

    fn open(id: &str) -> Button {
        Button::link("Open", navis::url::page_for::<trace>(id))
    }
}

/// Blocks with handlers of their own, from `docs/pages.md`.
mod live_guide {
    use std::time::Duration;

    use navis::block::{Block, Heading, Live, Stat};
    use navis::{Currency, Height, Page, PageContext};

    use crate::support::{Order, User};

    #[navis::page(label = "Today")]
    async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Today in the shop")
            .add(Live::new(waiting).refresh(Duration::from_secs(30)))
            .add(Live::new(sales).lazy().placeholder_height(Height::Medium)))
    }

    async fn waiting() -> navis::Result<Stat> {
        let orders = Order::query().count().await?;
        Ok(Stat::new("Waiting", orders))
    }

    async fn sales(cx: PageContext<User>) -> navis::Result<Vec<Block>> {
        Ok(vec![
            Heading::new("Sales").into(),
            Stat::new("Paid", cx.money(2061.5, Currency::USD)).into(),
        ])
    }
}

/// A resource's records as a block, from `docs/pages.md`.
mod record_list_guide {
    use navis::block::{Button, Live, RecordList, Section};
    use navis::{Direction, Page, PageContext, PageSize};

    use super::screens_guide::Orders;
    use crate::support::{Order, User};

    #[navis::page(label = "Unpaid")]
    async fn unpaid_orders(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Unpaid").add(Live::new(unpaid)))
    }

    async fn unpaid() -> navis::Result<Section> {
        Ok(Section::new("Unpaid orders")
            .actions([Button::link("All orders", navis::url::list::<Orders>())])
            .add(
                RecordList::<Orders>::new()
                    .query(|orders| orders.filter(Order::is_paid.eq(false)))
                    .columns((Order::reference, Order::created_at))
                    .default_sort(Order::created_at, Direction::Descending)
                    .per_page(PageSize::Rows(5)),
            ))
    }
}

/// The dashboard and its filters, from `docs/pages.md`.
mod dashboard_guide {
    use std::time::Duration;

    use laravel::Enum;
    use laravel::prelude::Query;
    use navis::block::{Block, Chart, Live, Shortcuts, Stat};
    use navis::{Currency, InputForm, Page, PageContext};
    use serde::{Deserialize, Serialize};

    use crate::support::{Order, User};

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum Period {
        Week,
        Month,
        Year,
    }

    #[laravel::query]
    #[derive(Serialize, navis::Fields)]
    pub struct SalesPeriod {
        #[default = Period::Month]
        pub period: Period,
    }

    #[navis::page(dashboard)]
    pub async fn home(cx: PageContext<User>, Query(chosen): Query<SalesPeriod>) -> navis::Result<Page> {
        Ok(Page::new("Today in the shop")
            .add(InputForm::new().filters(&chosen).field(SalesPeriod::period).buttons())
            .add(Live::new(waiting).refresh(Duration::from_secs(30)))
            .when(cx.user().is_admin, |page| page.add(Live::new(sales).lazy()))
            .add(Shortcuts::new()))
    }

    async fn waiting() -> navis::Result<Stat> {
        Ok(Stat::new("Waiting", Order::query().count().await?))
    }

    async fn sales(Query(chosen): Query<SalesPeriod>) -> navis::Result<Block> {
        let days = sales_by_day(chosen.period).await?;
        Ok(Chart::line("Sales", days, |day| day.name.clone())
            .series("Paid", |day| day.paid)
            .money(Currency::USD)
            .into())
    }

    struct Day {
        name: String,
        paid: f64,
    }

    async fn sales_by_day(period: Period) -> navis::Result<Vec<Day>> {
        Ok(vec![Day {
            name: format!("{period:?}"),
            paid: 2061.5,
        }])
    }
}

/// Entries under others and links of the application's own, from `docs/pages.md`.
mod menu_guide {
    use laravel::model::model;
    use navis::block::Badge;
    use navis::{Icon, MenuGroup, MenuItem, MenuParent, Page, PageContext, Panel, Resource};

    use super::screens_guide::Orders;
    use crate::support::User;

    const SYSTEM: MenuGroup = MenuGroup::new("System").collapsed();

    #[model]
    pub struct Refund {
        pub id: i64,
        pub reason: String,
    }

    pub struct Refunds;

    #[navis::resource]
    impl Resource for Refunds {
        type Model = Refund;
        const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());
    }

    #[navis::page(under = Orders)]
    async fn returns(cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new(cx.text("Returns")))
    }

    #[navis::page]
    async fn help(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Help"))
    }

    async fn failed_jobs(_cx: &PageContext<User>) -> navis::Result<Option<Badge>> {
        Ok(None)
    }

    pub fn panel() -> Panel<User> {
        Panel::<User>::new()
            .menu([
                MenuItem::link("Shop", "https://shop.example.com")
                    .icon(Icon::Store)
                    .new_tab(),
                MenuItem::link("Queue", "/horizon")
                    .group(SYSTEM)
                    .sort(9)
                    .allowed(|cx: &PageContext<User>| cx.user().is_admin)
                    .badge_using(async |cx: PageContext<User>| failed_jobs(&cx).await),
            ])
            .user_menu([MenuItem::link("Help", navis::url::page::<help>()).icon(Icon::CircleQuestionMark)])
    }
}

/// A page taking a service beside its context, from `docs/pages.md`.
mod extractors_guide {
    use laravel::prelude::Inject;
    use navis::block::Stat;
    use navis::{Page, PageContext};

    use crate::support::User;

    pub struct Mailer;

    impl Mailer {
        fn waiting(&self) -> usize {
            0
        }
    }

    #[navis::page(slug = "mailing")]
    async fn mailing(_cx: PageContext<User>, mailer: Inject<Mailer>) -> navis::Result<Page> {
        Ok(Page::new("Mailing").add(Stat::new("Waiting", mailer.waiting())))
    }
}

/// The second example of `docs/pages.md`: blocks on a resource's screens.
mod screens_guide {
    use super::support::{Order, User};

    use navis::block::{Button, Callout, Stat};
    use navis::{Color, RecordContext, Resource, Screens, Width};

    use super::pages_guide::reports;

    pub struct Orders;

    #[navis::resource]
    impl Resource for Orders {
        type Model = Order;
        const SLUG: Option<&'static str> = Some("guide-orders");

        fn screens(screens: Screens<Order>) -> Screens<Order> {
            screens
                .list(|list| {
                    list.header(Button::link("Reports", navis::url::page::<reports>()))
                        .above_using(async || {
                            let placed = Order::query().count().await?;
                            Ok(vec![Stat::new("Orders", placed).into()])
                        })
                })
                .record(|record| {
                    record
                        .aside_width(Width::Medium)
                        .aside_using(async |cx: RecordContext<User, Order>| {
                            let number = cx.record().reference.clone();
                            Ok(vec![Callout::new(number).color(Color::Info).into()])
                        })
                })
        }
    }
}

/// The actions of `docs/actions.md`.
mod actions_guide {
    use laravel::model::model;
    use laravel::prelude::Inject;
    use laravel::queue;
    use navis::FieldAction;
    use navis::{Action, Actions, Color, Done, Filled, Icon, PageContext, RecordContext, Values};

    use super::shop::{Product, Status};
    use crate::support::User;

    /// The stock the restock action adds to.
    pub struct Stock;

    impl Stock {
        async fn add(&self, _product: &Product, _amount: i64) -> laravel::Result<()> {
            Ok(())
        }
    }

    #[derive(laravel::queue::Queueable)]
    pub struct SendCatalogue {
        pub to: i64,
        pub products: Vec<i64>,
    }

    #[queue::job]
    impl SendCatalogue {
        async fn handle(self) {}
    }

    #[laravel::input]
    #[validate(anyone)]
    #[derive(navis::Fields)]
    pub struct Restock {
        #[validate(min_value(1))]
        pub amount: i64,
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::new("Restock")
                    .icon(Icon::PackagePlus)
                    .confirm("How many :title came in?")
                    .run(
                        async |cx: RecordContext<User, Product>, stock: Inject<Stock>, input: Restock| {
                            stock.add(cx.record(), input.amount).await?;
                            Ok(Done::notice(cx.text("Restocked")))
                        },
                    )
                    .form(|form| form.field(Restock::amount).label("Boxes")),
            )
            .row(
                Action::new("Archive")
                    .color(Color::Danger)
                    .allowed(|cx: &RecordContext<User, Product>| {
                        cx.user().is_admin || cx.record().status == Status::Draft
                    })
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status(Status::Archived).await?;
                        Ok(Done::notice("Archived"))
                    }),
            )
            .bulk(
                Action::new("Send the catalogue").run_many(async |cx: PageContext<User>, products: Vec<Product>| {
                    let ids = products.iter().map(|product| product.id).collect();
                    SendCatalogue {
                        to: cx.user().id,
                        products: ids,
                    }
                    .dispatch()
                    .await?;
                    Ok(Done::notice("The catalogue is on its way"))
                }),
            )
    }

    #[model]
    pub struct Post {
        pub id: i64,
        pub author_id: i64,
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn top_up() -> Action<Product> {
        Action::new("restock").label("Top up")
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn publish() -> Action<Post> {
        Action::new("Publish").allowed(|cx: &RecordContext<User, Post>| cx.record().author_id == cx.user().id)
    }

    #[allow(dead_code, reason = "the guide's example, checked by the compiler")]
    fn generate() -> impl FieldAction<Product> {
        Action::new("Generate a SKU").run_form(
            async |cx: PageContext<User>, product: Option<Product>, form: Values<Product>| {
                let letters: String = form.text(Product::name).unwrap_or_default().chars().take(3).collect();
                let number = product.map_or(cx.user().id, |product| product.id);
                Ok(Filled::set(
                    Product::sku,
                    format!("{}-{number:03}", letters.to_uppercase()),
                ))
            },
        )
    }
}

/// What an action and a policy refuse with a reason, from `docs/actions.md`.
mod refusals_guide {
    use laravel::auth::{Access, policy};
    use navis::{Action, RecordContext};

    use super::shop::{Order, OrderStatus};
    use crate::support::User;

    fn refund() -> Action<Order> {
        Action::new("refund").allowed(|cx: &RecordContext<User, Order>| match cx.record().status {
            OrderStatus::Paid => Access::allow(),
            OrderStatus::Placed => Access::deny("Nothing has been paid yet"),
            _ => false.into(),
        })
    }

    pub struct OrderPolicy;

    #[policy]
    impl OrderPolicy {
        pub fn delete(user: &User, order: &Order) -> Access {
            if order.status == OrderStatus::Paid {
                return Access::deny("Paid orders can't be deleted");
            }
            user.is_admin.into()
        }
    }
}

/// An action run from a notice, from `docs/actions.md` and `docs/pages.md`.
mod buttons_guide {
    use navis::block::Button;
    use navis::{Action, ActionName, Actions, Done, Notice, RecordContext, url};

    use super::shop::{Product, Products, Status};
    use crate::support::User;

    pub const UNARCHIVE: ActionName<Products> = ActionName::new("unarchive");

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(Action::new("archive").run(async |cx: RecordContext<User, Product>| {
                let mut product = cx.record().clone();
                product.update().status(Status::Archived).await?;
                Ok(Done::notice(
                    Notice::new("Archived").actions([Button::action(UNARCHIVE, &product).label("Undo")]),
                ))
            }))
            .row(
                Action::new(UNARCHIVE)
                    .label("Put back on sale")
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status == Status::Archived)
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status(Status::Active).await?;
                        Ok(Done::notice("Back on sale"))
                    }),
            )
    }

    fn archived(product: Product) -> Notice {
        Notice::new("Archived").actions([
            Button::action(UNARCHIVE, &product).label("Undo"),
            Button::link("All products", url::list::<Products>()),
        ])
    }
}

/// A notice that follows a batch, from `docs/actions.md`, and the bar on a page, from
/// `docs/pages.md`.
mod progress_guide {
    use std::time::Duration;

    use laravel::prelude::Inject;
    use laravel::queue::{self, BatchId};
    use navis::block::{Block, Live, Progress, Text};
    use navis::{Action, BulkAction, Done, Notice, Page, RecordContext};

    use super::shop::{Order, Orders};
    use crate::support::User;

    #[derive(laravel::queue::Queueable)]
    pub struct SendInvoice {
        pub order: i64,
    }

    #[queue::job]
    impl SendInvoice {
        async fn handle(self) {}
    }

    /// Where the shop keeps its last batch of invoices.
    pub struct Invoices;

    impl Invoices {
        fn batch(&self) -> Option<BatchId> {
            None
        }
    }

    fn send_invoices() -> impl BulkAction<Order> {
        Action::new("send-invoices")
            .label("Email the invoices")
            .run_many(async |orders: Vec<Order>| {
                let invoices = orders.iter().map(|order| SendInvoice { order: order.id });
                let batch = queue::batch(invoices).allow_failures().await?;
                Ok(Done::notice(
                    Notice::new("Emailing the invoices")
                        .progress(batch)
                        .then("The invoices are sent")
                        .cancellable(),
                ))
            })
    }

    #[navis::page(resource = Orders, slug = "invoices", label = "Invoices")]
    async fn invoices(cx: RecordContext<User, Order>) -> navis::Result<Page> {
        Ok(Page::new(format!("Invoices of {}", cx.record().number))
            .add(Progress::new("Paid", 61, 93))
            .add(Live::new(sending).refresh(Duration::from_secs(5))))
    }

    async fn sending(invoices: Inject<Invoices>) -> navis::Result<Block> {
        let batch = match invoices.batch() {
            Some(id) => queue::find_batch(id).await?,
            None => None,
        };
        Ok(match batch {
            Some(batch) => Progress::of("Sent", &batch).into(),
            None => Text::new("Not sent yet").into(),
        })
    }
}

/// A resource's own handlers when saving, from `docs/forms.md`.
#[allow(unused_variables, reason = "the guide's handlers leave the input to the builder")]
mod controller_guide {
    use laravel::model::{BelongsToMany, CreateBuilder, UpdateBuilder, model};
    use laravel::validation::Sometimes;
    use navis::{Operation, PageContext, RecordContext, Resource};

    use crate::support::User;

    #[model]
    pub struct Post {
        pub id: i64,
        pub title: String,
        pub author_id: i64,
        pub password: Option<String>,
        #[belongs_to_many]
        pub tags: BelongsToMany<Tag>,
    }

    #[model]
    pub struct Tag {
        pub id: i64,
        pub name: String,
    }

    #[laravel::input(fills = Post)]
    #[validate(anyone)]
    pub struct StorePost {
        #[validate(required)]
        pub title: String,
        #[validate(required)]
        pub password: String,
        #[fill(skip)]
        pub tags: Vec<i64>,
    }

    #[laravel::input(fills = Post)]
    #[validate(anyone)]
    pub struct UpdatePost {
        #[validate(required)]
        pub title: String,
        pub password: Sometimes<String>,
        #[fill(skip)]
        pub tags: Vec<i64>,
    }

    pub struct Posts;

    #[navis::resource(sync(tags))]
    impl Resource for Posts {
        type Model = Post;

        async fn store(cx: PageContext<User>, input: &StorePost, create: CreateBuilder<Post>) -> navis::Result<Post> {
            create.set(Post::author_id, cx.user().id).await
        }

        async fn update(
            cx: RecordContext<User, Post>,
            input: &UpdatePost,
            update: UpdateBuilder<'_, Post>,
        ) -> navis::Result<()> {
            update.await
        }

        async fn destroy(cx: RecordContext<User, Post>, post: Post) -> navis::Result<()> {
            post.delete().await
        }
    }

    pub struct Tags;

    #[navis::resource]
    impl Resource for Tags {
        type Model = Tag;
        const SLUG: Option<&'static str> = Some("guide-tags");
        const IN_MENU: bool = false;
    }

    /// Posts again, who may change them said by the resource.
    pub struct OwnPosts;

    #[navis::resource(input = UpdatePost, sync(tags))]
    impl Resource for OwnPosts {
        type Model = Post;
        const SLUG: Option<&'static str> = Some("own-posts");

        async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool {
            match operation {
                Operation::Update(post) | Operation::Delete(post) => post.author_id == cx.user().id,
                Operation::ViewAny | Operation::View(_) | Operation::Create => true,
            }
        }
    }
}

/// What a form starts with and where it goes once saved, from `docs/forms.md`.
mod form_start_guide {
    use laravel::model::model;
    use navis::{AfterSave, Form, PageContext, RecordContext, Resource};
    use serde::Serialize;

    use crate::support::User;

    #[model]
    pub struct Post {
        pub id: i64,
        pub title: String,
        pub status: String,
        pub author_id: i64,
    }

    #[laravel::input(fills = Post)]
    #[validate(anyone)]
    pub struct PostInput {
        #[validate(required)]
        pub title: String,
        pub status: String,
        pub author_id: i64,
    }

    pub struct Posts;

    #[navis::resource(input = PostInput)]
    impl Resource for Posts {
        type Model = Post;
        const SLUG: Option<&'static str> = Some("started-posts");
        const IN_MENU: bool = false;

        fn form(form: Form<Post>) -> Form<Post> {
            form.after_create(AfterSave::View).after_update(AfterSave::Back)
        }

        async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize> {
            Ok(serde_json::json!({ "status": "draft", "author_id": cx.user().id }))
        }

        async fn edit(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize> {
            Ok(cx.into_record())
        }
    }
}

/// The panel's search, from `docs/search.md`.
mod search_guide {
    use laravel::container::Inject;
    use laravel::model::model;
    use laravel::time::civil::Date;
    use navis::{Icon, Panel, Resource, SearchResult, SearchTerm};

    use crate::support::User;

    #[model]
    pub struct Shipment {
        pub id: i64,
        pub number: String,
        pub city: String,
        pub sent_on: Date,
    }

    pub struct Shipments;

    #[navis::resource]
    impl Resource for Shipments {
        type Model = Shipment;

        /// The panel's search shows it under the shipment's number.
        fn description(shipment: &Shipment) -> Option<String> {
            Some(format!("Sent to {} on {}", shipment.city, shipment.sent_on))
        }
    }

    #[model]
    pub struct AuditLine {
        pub id: i64,
        pub what: String,
    }

    pub struct AuditLines;

    #[navis::resource]
    impl Resource for AuditLines {
        type Model = AuditLine;
        const IN_SEARCH: bool = false;
    }

    pub struct DocsPage {
        pub title: String,
        pub url: String,
    }

    /// The application's documentation.
    #[derive(Default)]
    pub struct Docs;

    impl Docs {
        async fn find(&self, _term: &str) -> laravel::Result<Vec<DocsPage>> {
            Ok(Vec::new())
        }
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new().search_using(async |term: SearchTerm, docs: Inject<Docs>| {
            Ok(docs
                .find(&term)
                .await?
                .into_iter()
                .map(|page| {
                    SearchResult::new(page.title, page.url)
                        .icon(Icon::BookOpen)
                        .group("Help")
                })
                .collect())
        })
    }

    fn quiet() -> Panel<User> {
        Panel::<User>::new().without_search()
    }
}

/// How windows look, from `docs/actions.md` and `docs/forms.md`.
mod windows_guide {
    use navis::{Action, Done, Form, Icon, Notice, Place, RecordContext, RowAction, Width, Window};

    use crate::shop::{Order, OrderStatus, Product};
    use crate::support::User;

    #[laravel::input]
    #[validate(anyone)]
    pub struct Refund {
        pub reason: String,
    }

    fn refund() -> impl RowAction<Order> {
        Action::new("refund")
            .description("The customer gets the money in three to five days.")
            .run(async |cx: RecordContext<User, Order>, input: Refund| {
                let mut order = cx.into_record();
                order.update().status(OrderStatus::Cancelled).await?;
                Ok(Done::notice(Notice::new("Refunded").body(input.reason)))
            })
            .window(
                Window::new()
                    .heading("Refund :title")
                    .icon(Icon::Wallet)
                    .width(Width::Wide),
            )
            .open_in(Place::Drawer)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.create_in(Place::Modal).edit_in(Place::Drawer).window(
            Window::new()
                .description("What the shop shows of it.")
                .icon(Icon::Package)
                .width(Width::Wide)
                .sticky_footer(),
        )
    }
}

/// What the guide's models are to the file `navis:resource` writes, which looks for them here.
mod models {
    use laravel::model::model;
    use laravel::time::civil::Date;

    #[model]
    pub struct Supplier {
        pub id: i64,
        pub name: String,
        pub code: String,
        pub country_id: i64,
        pub partner_since: Option<Date>,
    }
}

/// "Attaching to a has-many", from `docs/relations.md`.
mod attached_guide {
    use laravel::model::{BelongsTo, HasMany, model};
    use navis::{Relations, Resource};

    #[model]
    pub struct Customer {
        pub id: i64,
        pub name: String,
        #[has_many]
        pub orders: HasMany<Order>,
    }

    #[model]
    pub struct Order {
        pub id: i64,
        pub customer_id: Option<i64>,
        #[belongs_to]
        pub customer: BelongsTo<Option<Customer>>,
    }

    pub struct Clients;

    #[navis::resource(relations(orders))]
    impl Resource for Clients {
        type Model = Customer;

        fn relations(relations: Relations<Customer>) -> Relations<Customer> {
            relations.list(Customer::orders).attachable().detachable()
        }
    }

    #[laravel::input(fills = Order)]
    #[validate(anyone)]
    pub struct StoreOrder {
        pub customer_id: Option<i64>,
    }

    pub struct Purchases;

    #[navis::resource(input = StoreOrder, relations(customer))]
    impl Resource for Purchases {
        type Model = Order;
    }
}

/// Records written in the parent's form, from `docs/relations.md`.
mod rows_guide {
    use laravel::http::Request;
    use laravel::model::{BelongsTo, HasMany, model};
    use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
    use navis::{Currency, Form, Resource, RowForm};

    use crate::shop::{Product, Status};

    #[model]
    pub struct Quote {
        pub id: i64,
        pub number: String,
        #[has_many]
        pub lines: HasMany<QuoteLine>,
    }

    #[model]
    pub struct QuoteLine {
        pub id: i64,
        pub quote_id: i64,
        pub product_id: i64,
        pub quantity: i32,
        pub price_cents: i64,
        pub barcode: Option<String>,
        #[default]
        pub position: i32,
        #[belongs_to]
        pub quote: BelongsTo<Quote>,
        #[belongs_to]
        pub product: BelongsTo<Product>,
    }

    #[laravel::input(fills = QuoteLine)]
    pub struct StoreLine {
        #[fill(skip)]
        pub id: Option<i64>,
        pub product_id: i64,
        #[validate(min_value(1))]
        pub quantity: i32,
        pub price_cents: i64,
        pub barcode: Option<String>,
    }

    #[laravel::input(fills = Quote)]
    pub struct StoreQuote {
        #[validate(required, max_length(20))]
        pub number: String,
        #[fill(skip)]
        #[validate(required, max_items(50))]
        pub lines: Vec<StoreLine>,
    }

    pub struct Quotes;

    #[navis::resource(input = StoreQuote, rows(lines(position = QuoteLine::position)))]
    impl Resource for Quotes {
        type Model = Quote;

        fn form(form: Form<Quote>) -> Form<Quote> {
            form.field(Quote::number)
                .field(Quote::lines)
                .row(|line: RowForm<QuoteLine, StoreLine>| {
                    line.field(QuoteLine::product)
                        .options(|products| products.filter(Product::status.eq(Status::Active)))
                        .field(QuoteLine::quantity)
                        .label("Qty")
                        .field(QuoteLine::price_cents)
                        .label("Price")
                        .money_minor(Currency::USD)
                        .field(QuoteLine::barcode)
                })
        }
    }

    impl ValidatesRequest for StoreQuote {
        async fn authorize(_request: &Request) -> laravel::Result<bool> {
            Ok(true)
        }

        async fn rules(&self, _request: &Request, rules: Rules) -> laravel::Result<Rules> {
            Ok(self.lines.iter().enumerate().fold(rules, |rules, (at, line)| {
                let barcode = Rule::unique(QuoteLine::barcode).ignore(line.id);
                rules.field(format!("lines.{at}.barcode"), [barcode])
            }))
        }
    }

    pub struct QuoteLines;

    #[navis::resource(relations(quote, product))]
    impl Resource for QuoteLines {
        type Model = QuoteLine;
        const IN_MENU: bool = false;
    }
}

/// What the commands write, from `docs/commands.md`: the file of `navis:resource`.
mod commands_guide {
    use laravel::http::Request;
    use laravel::time::civil::Date;
    use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
    use navis::Resource;

    use crate::models::Supplier;

    #[laravel::input(fills = Supplier)]
    pub struct StoreSupplier {
        #[validate(required, max_length(80))]
        pub name: String,
        #[validate(required, max_length(20))]
        pub code: String,
        #[validate(exists("countries", "id"))]
        pub country_id: i64,
        pub partner_since: Option<Date>,
        // `contacts` (json): add it with the type your form takes.
    }

    impl ValidatesRequest for StoreSupplier {
        async fn authorize(_request: &Request) -> laravel::Result<bool> {
            Ok(true)
        }

        async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
            // The record being changed keeps its own value; a new one has no key.
            let key: Option<i64> = request.route_as("key")?;
            Ok(rules.field("code", [Rule::unique(Supplier::code).ignore(key)]))
        }
    }

    pub struct Suppliers;

    #[navis::resource(input = StoreSupplier)]
    impl Resource for Suppliers {
        type Model = Supplier;
    }
}

/// The page of `navis:page` and `make_user`, from `docs/commands.md`.
mod commands_page_guide {
    use laravel::model::create;
    use navis::block::Text;
    use navis::{NewUser, Page, PageContext, Panel};

    use crate::support::User;

    #[navis::page]
    pub async fn sales_report(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Sales report").add(Text::new("Nothing here yet.")))
    }

    fn panel() -> Panel<User> {
        Panel::<User>::new().make_user(async |new: NewUser| {
            create!(User {
                name: new.name,
                email: new.email,
                password: new.password,
                is_admin: true,
            })
            .await
        })
    }
}

/// An application's tests of its panel, from `docs/testing.md`, run here.
mod testing_guide {
    use laravel::Application;
    use laravel::auth::Access;
    use laravel::db::Transaction;
    use laravel::model::{create, model};
    use navis::testing::PanelTesting;
    use navis::{
        Action, ActionName, Actions, Currency, Done, Form, PageContext, Panel, RecordContext, Resource, Table,
    };

    use super::pages_guide::reports;
    use crate::support::{self, User};

    #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
    #[serde(rename_all = "snake_case")]
    pub enum OrderStatus {
        Placed,
        Paid,
    }

    #[model(table = "tested_orders")]
    pub struct Order {
        pub id: i64,
        pub number: String,
        pub status: OrderStatus,
        pub total_cents: i64,
        #[default]
        pub margin_cents: i64,
        pub note: Option<String>,
    }

    #[laravel::input(fills = Order)]
    #[validate(anyone)]
    #[derive(navis::Fields)]
    pub struct StoreOrder {
        #[validate(required)]
        pub number: String,
        pub status: OrderStatus,
        pub total_cents: i64,
        pub note: Option<String>,
    }

    pub const REFUND: ActionName<Orders> = ActionName::new("refund");
    pub const ARCHIVE: ActionName<Orders> = ActionName::new("archive");

    pub struct Orders;

    #[navis::resource(input = StoreOrder)]
    impl Resource for Orders {
        type Model = Order;
        const SLUG: Option<&'static str> = Some("tested-orders");

        fn table(table: Table<Order>) -> Table<Order> {
            table
                .column(Order::number)
                .column(Order::margin_cents)
                .allowed(|cx: &PageContext<User>| cx.user().is_admin)
                .tab("Unpaid", Order::status.eq(OrderStatus::Placed))
                .filter(Order::status)
                .filter(Order::total_cents)
        }

        fn form(form: Form<Order>) -> Form<Order> {
            form.field(Order::total_cents).label("Total").money_minor(Currency::USD)
        }

        fn actions(actions: Actions<Order>) -> Actions<Order> {
            actions
                .row(
                    Action::new(REFUND)
                        .confirm("Refund :title?")
                        .allowed(|cx: &RecordContext<User, Order>| match cx.user().is_admin {
                            true => Access::allow(),
                            false => Access::deny("Ask an admin"),
                        })
                        .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Refunded"))),
                )
                .bulk(Action::new(ARCHIVE).run_many(async |_: Vec<Order>| Ok(Done::notice("Archived"))))
        }
    }

    struct Shop {
        clerk: User,
        placed: Order,
        paid: Order,
    }

    fn create() -> Application {
        Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_views(support::views)
            .with_config(|config, _| {
                config.database.default = "app".into();
                config.database.add_connection("app", support::sqlite());
            })
            .with_auth(|auth, _| {
                auth.session::<laravel::model::Users<User>>();
            })
            .with_providers(|providers| {
                providers.add(Panel::<User>::new());
            })
            .create()
    }

    async fn tables(tx: &mut Transaction<'_>) -> laravel::Result<()> {
        support::tables(tx).await?;
        tx.schema()
            .create("tested_orders", |table| {
                table.id();
                table.string("number");
                table.string("status");
                table.big_integer("total_cents");
                table.big_integer("margin_cents").default(0);
                table.text("note").nullable();
            })
            .await
    }

    async fn shop() -> laravel::Result<Shop> {
        laravel::db::transaction(async |tx| tables(tx).await).await?;
        let order = async |number: &str, status| {
            create!(Order {
                number: number.to_owned(),
                status,
                total_cents: 12_000,
                note: None
            })
            .await
        };
        Ok(Shop {
            clerk: create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "secret"
            })
            .await?,
            placed: order("A-1", OrderStatus::Placed).await?,
            paid: order("A-2", OrderStatus::Paid).await?,
        })
    }

    #[laravel::test(app = create)]
    async fn a_clerk_takes_orders_and_refunds_nothing(app: Application) -> laravel::Result<()> {
        let Shop { clerk, placed, paid } = shop().await?;
        let panel = app.panel_as(&clerk);

        panel
            .list::<Orders>()
            .tab("Unpaid")
            .await
            .assert_shows([&placed])
            .assert_missing([&paid])
            .assert_column_missing(Order::margin_cents);

        panel
            .create::<Orders>()
            .fill(StoreOrder::number, "A-3")
            .await
            .assert_invalid(&["total_cents"]);
        panel
            .edit::<Orders>(&placed)
            .fill(StoreOrder::note, "Call first")
            .await
            .assert_saved();

        panel.run(REFUND, &paid).await.assert_forbidden();
        panel.visit::<reports>().await.assert_forbidden();
        Ok(())
    }

    #[laravel::test(app = create)]
    async fn an_admin_changes_and_refunds_orders(app: Application) -> laravel::Result<()> {
        let Shop { placed, paid, .. } = shop().await?;
        let admin = create!(User {
            name: "Admin",
            email: "admin@example.com",
            is_admin: true,
            password: "secret"
        })
        .await?;
        let panel = app.panel_as(&admin);

        panel
            .list::<Orders>()
            .tab("Unpaid")
            .filter(Order::status, [OrderStatus::Placed])
            .filter(Order::total_cents, 10_000..)
            .await
            .assert_shows([&placed]);
        panel
            .edit::<Orders>(&placed)
            .fill(StoreOrder::total_cents, 12_550)
            .fill(StoreOrder::note, "Call first")
            .await
            .assert_saved()
            .assert_notice("Saved");
        assert_eq!(Order::find_or_fail(placed.id).await?.total_cents, 12_550);

        panel.run(REFUND, &paid).await.assert_notice("Refunded");
        panel.run_on(ARCHIVE, [&placed, &paid]).await.assert_notice("Archived");
        Ok(())
    }
}
