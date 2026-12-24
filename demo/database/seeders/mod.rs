use laravel::db::seeder;
use laravel::model::{MorphType, create, joined, update};
use laravel::storage;
use laravel::time::civil::date;
use navis::{Color, Icon, Notice};

use crate::models::{
    Address, Category, Collection, Customer, Note, Order, OrderLine, OrderStatus, Origin, Placement, Product, Status,
    User,
};

/// The demo's data: two accounts and a shop's worth of products.
#[seeder(default)]
pub async fn demo() -> laravel::Result<()> {
    users().await?;
    products().await?;
    collections().await?;
    customers().await?;
    addresses().await?;
    order_lines().await?;
    wishlists().await?;
    notes().await?;
    notices().await
}

/// An admin who may enter the panel, one who doesn't see what the products cost the shop, a
/// customer who may not enter, and an admin who hasn't verified their email address yet, whom the
/// panel asks to.
async fn users() -> laravel::Result<()> {
    let now = Some(laravel::time::Timestamp::now());
    for (name, email, is_admin, email_verified_at) in [
        ("Demo Admin", "demo@example.com", true, now),
        ("Sam Storekeeper", "storekeeper@example.com", true, now),
        ("Casey Customer", "customer@example.com", false, now),
        ("Nova Newcomer", "new@example.com", true, None),
    ] {
        User::first_or_create(
            User::email.eq(email),
            create!(User {
                name,
                is_admin,
                sees_costs: email == "demo@example.com",
                email_verified_at,
                password: "demo",
                ..
            }),
        )
        .await?;
    }
    Ok(())
}

const CATEGORIES: [Category; 4] = [
    Category::Rope,
    Category::Anchors,
    Category::Navigation,
    Category::Safety,
];
const ORIGINS: [Origin; 13] = [
    Origin::Denmark,
    Origin::Finland,
    Origin::France,
    Origin::Germany,
    Origin::Italy,
    Origin::Japan,
    Origin::Netherlands,
    Origin::Norway,
    Origin::Poland,
    Origin::Portugal,
    Origin::Spain,
    Origin::Sweden,
    Origin::Ukraine,
];
/// What the shop sells, each with a picture drawn for the demo.
const GOODS: [(&str, &[u8]); 12] = [
    ("Braided dock line", include_bytes!("photos/braided-dock-line.png")),
    ("Admiralty anchor", include_bytes!("photos/admiralty-anchor.png")),
    ("Brass compass", include_bytes!("photos/brass-compass.png")),
    ("Life jacket", include_bytes!("photos/life-jacket.png")),
    ("Mooring rope", include_bytes!("photos/mooring-rope.png")),
    ("Folding grapnel", include_bytes!("photos/folding-grapnel.png")),
    ("Chart plotter", include_bytes!("photos/chart-plotter.png")),
    ("Signal flare", include_bytes!("photos/signal-flare.png")),
    ("Halyard", include_bytes!("photos/halyard.png")),
    ("Plough anchor", include_bytes!("photos/plough-anchor.png")),
    ("Sextant", include_bytes!("photos/sextant.png")),
    ("Throw bag", include_bytes!("photos/throw-bag.png")),
];

/// Sixty products, the same on every run.
async fn products() -> laravel::Result<()> {
    if Product::query().count().await? > 0 {
        return Ok(());
    }
    for number in 0..60_i64 {
        let at = usize::try_from(number).unwrap_or(0);
        let size = ["S", "M", "L", "XL", "XXL"][at / GOODS.len()];
        let (name, picture) = GOODS[at % GOODS.len()];
        let sku = format!("HS-{:04}", 1000 + number * 7);
        // A file of its own each, as deleting a product deletes its photo; a few have none.
        let mut photo = None;
        if number % 8 != 7 {
            let path = format!("products/{}.png", sku.to_lowercase());
            storage::disk("public")?.put(&path, picture).await?;
            photo = Some(path);
        }
        create!(Product {
            name: format!("{name} {size}"),
            sku,
            photo,
            category: CATEGORIES[at % CATEGORIES.len()],
            origin: (number % 9 != 0).then(|| ORIGINS[(at * 5) % ORIGINS.len()]),
            price_cents: 1_299 + number * 1_875,
            cost_cents: 700 + number * 1_120,
            stock: i32::try_from((number * 37) % 240).unwrap_or(0),
            status: [
                Status::Active,
                Status::Active,
                Status::Draft,
                Status::Active,
                Status::Archived
            ][at % 5],
            is_featured: number % 6 == 0,
            released_on: (number % 7 != 0).then(|| date(2026, i8::try_from(number % 12 + 1).unwrap_or(1), 5)),
        })
        .await?;
    }
    Ok(())
}

/// The collections, each with the colour of its labels in the shop.
const COLLECTIONS: [(&str, Option<&str>); 12] = [
    ("Bestsellers", Some("#fc3820")),
    ("New arrivals", Some("#1f7a4d")),
    ("Racing", Some("#15232d")),
    ("Cruising", Some("#9fd0e6")),
    ("Safety first", Some("#ef6a2a")),
    ("Gifts", Some("#be123c")),
    ("Winter storage", Some("#ffffff")),
    ("Sale", Some("#eab308")),
    ("Liveaboard", Some("#6a55a8")),
    ("Day sailing", Some("#2f6f95")),
    ("Club picks", None),
    ("Refit", Some("#b48a4e")),
];

/// Twelve collections of about fifteen products each, more than a form ticks in boxes: every
/// product is in two to four of them, but for a few that are in none. Every fifth product of a
/// collection is featured there.
async fn collections() -> laravel::Result<()> {
    if Collection::query().count().await? > 0 {
        return Ok(());
    }
    let products: Vec<i64> = Product::query().get().await?.iter().map(|product| product.id).collect();
    for (at, (name, color)) in COLLECTIONS.into_iter().enumerate() {
        let collection = create!(Collection {
            name,
            color: color.map(str::to_owned),
            position: i32::try_from(at + 1).ok(),
        })
        .await?;
        let held: Vec<_> = products
            .iter()
            .enumerate()
            .filter(|(number, _)| (number * 5 + at * 3) % 8 < 2 && number % 13 != 5)
            .enumerate()
            .map(|(place, (_, id))| {
                let featured = place % 5 == 0;
                (*id, joined!(Placement { featured }))
            })
            .collect();
        collection.products().attach(held).await?;
    }
    Ok(())
}

const FIRST_NAMES: [&str; 12] = [
    "Olena", "Marta", "Ivan", "Taras", "Sofia", "Andrii", "Iryna", "Mykola", "Daria", "Petro", "Nadia", "Bohdan",
];
const LAST_NAMES: [&str; 6] = ["Koval", "Bondar", "Melnyk", "Shevchuk", "Tkach", "Hrytsenko"];
const CITIES: [&str; 6] = ["Odesa", "Kyiv", "Mykolaiv", "Izmail", "Kherson", "Lviv"];

/// Seventy-two customers, more than a form lists at once, with one to four orders each but for
/// every seventh, who hasn't ordered yet.
async fn customers() -> laravel::Result<()> {
    if Customer::query().count().await? > 0 {
        return Ok(());
    }
    for number in 0..72_i64 {
        let at = usize::try_from(number).unwrap_or(0);
        let first = FIRST_NAMES[at % FIRST_NAMES.len()];
        let last = LAST_NAMES[(at / FIRST_NAMES.len()) % LAST_NAMES.len()];
        let customer = create!(Customer {
            name: format!("{first} {last}"),
            email: format!("{}.{}@example.com", first.to_lowercase(), last.to_lowercase()),
            city: CITIES[(at * 5 + at / FIRST_NAMES.len()) % CITIES.len()],
        })
        .await?;
        let orders = if number % 7 == 6 { 0 } else { 1 + number % 4 };
        for order in 0..orders {
            let day = i8::try_from((number + order * 11) % 27 + 1).unwrap_or(1);
            let placed = date(2026, i8::try_from((number + order) % 11 + 1).unwrap_or(1), day).at(10, 30, 0, 0);
            create!(Order {
                number: format!("HS-{:05}", 20_000 + number * 4 + order),
                customer_id: customer.id,
                status: [
                    OrderStatus::Placed,
                    OrderStatus::Paid,
                    OrderStatus::Shipped,
                    OrderStatus::Delivered,
                    OrderStatus::Cancelled
                ][usize::try_from((number + order) % 5).unwrap_or(0)],
                total_cents: 2_499 + number * 1_310 + order * 4_200,
                placed_at: laravel::time::tz::TimeZone::UTC.to_timestamp(placed)?,
            })
            .await?;
        }
    }
    Ok(())
}

/// One to three addresses of every customer, the first in their own city, which their orders go to.
async fn addresses() -> laravel::Result<()> {
    const STREETS: [&str; 5] = [
        "Harbor Street",
        "Quay Road",
        "Lighthouse Lane",
        "Dock Street",
        "Anchor Alley",
    ];
    if Address::query().count().await? > 0 {
        return Ok(());
    }
    for customer in Customer::query().get().await? {
        let mut first = None;
        for number in 0..1 + customer.id % 3 {
            let at = usize::try_from(customer.id + number).unwrap_or(0);
            let city = if number == 0 {
                customer.city.as_str()
            } else {
                CITIES[at % CITIES.len()]
            };
            let address = create!(Address {
                customer_id: customer.id,
                street: format!("{} {}", STREETS[at % STREETS.len()], 3 + customer.id + number * 8),
                city,
            })
            .await?;
            first.get_or_insert(address.id);
        }
        for mut order in customer.orders().get().await? {
            update!(order { address_id: first }).await?;
        }
    }
    Ok(())
}

/// One to three products on every order, each order's total their sum.
async fn order_lines() -> laravel::Result<()> {
    if OrderLine::query().count().await? > 0 {
        return Ok(());
    }
    let products = Product::query().get().await?;
    if products.is_empty() {
        return Ok(());
    }
    for mut order in Order::query().get().await? {
        let mut total = 0;
        for line in 0..1 + order.id % 3 {
            let at = usize::try_from(order.id * 7 + line * 11).unwrap_or(0) % products.len();
            let product = &products[at];
            let quantity = i32::try_from(1 + (order.id + line) % 3).unwrap_or(1);
            create!(OrderLine {
                order_id: order.id,
                product_id: product.id,
                quantity,
                price_cents: product.price_cents,
            })
            .await?;
            total += product.price_cents * i64::from(quantity);
        }
        update!(order { total_cents: total }).await?;
    }
    Ok(())
}

/// Up to five products on most customers' wishlists, more than a form lists at once to pick
/// from.
async fn wishlists() -> laravel::Result<()> {
    let products: Vec<i64> = Product::query().get().await?.iter().map(|product| product.id).collect();
    if products.is_empty() {
        return Ok(());
    }
    for customer in Customer::query().get().await? {
        if !customer.wishlist().query().get().await?.is_empty() {
            return Ok(());
        }
        let wanted: Vec<i64> = (0..customer.id % 6)
            .map(|at| products[usize::try_from(customer.id * 13 + at * 7).unwrap_or(0) % products.len()])
            .collect();
        customer.wishlist().attach(wanted).await?;
    }
    Ok(())
}

/// Notes on every third product and every fifth order, of which some have the same number.
async fn notes() -> laravel::Result<()> {
    const ON_PRODUCTS: [&str; 4] = [
        "The supplier changes the packaging next month.",
        "Two came back with a loose splice, check the next delivery.",
        "Customers ask for a longer one.",
        "Photograph it again, the colour is off.",
    ];
    const ON_ORDERS: [&str; 4] = [
        "Call before delivery, the gate is locked.",
        "Pack the fragile part on top.",
        "The customer collects it at the shop.",
        "Asked to ship together with the next order.",
    ];
    if Note::query().count().await? > 0 {
        return Ok(());
    }
    let text = |texts: &[&'static str; 4], id: i64| texts[usize::try_from(id).unwrap_or(0) % texts.len()];
    for product in Product::query().get().await? {
        if product.id % 3 == 1 {
            // Written on a day of its own, so the activity shows notes among the orders.
            let written = date(2026, i8::try_from(product.id % 11 + 1).unwrap_or(1), 14).at(16, 0, 0, 0);
            create!(Note {
                body: text(&ON_PRODUCTS, product.id),
                about_type: MorphType::of::<Product>(),
                about_id: product.id,
                created_at: Some(laravel::time::tz::TimeZone::UTC.to_timestamp(written)?),
            })
            .await?;
        }
    }
    for order in Order::query().get().await? {
        if order.id % 5 == 1 {
            // Written the afternoon the order came in.
            let written = order
                .placed_at
                .checked_add(laravel::time::SignedDuration::from_hours(5))
                .unwrap_or(order.placed_at);
            create!(Note {
                body: text(&ON_ORDERS, order.id),
                about_type: MorphType::of::<Order>(),
                about_id: order.id,
                created_at: Some(written),
            })
            .await?;
        }
    }
    Ok(())
}

/// What waits in the demo admin's bell.
async fn notices() -> laravel::Result<()> {
    let Some(admin) = User::query().filter(User::email.eq("demo@example.com")).first().await? else {
        return Ok(());
    };
    if laravel::db::table("navis_notices").count().await? > 0 {
        return Ok(());
    }
    let orders = Order::query().order_by(Order::id.desc()).limit(2).get().await?;
    for order in orders.iter().rev() {
        Notice::new(format!("New order {}", order.number))
            .color(Color::Info)
            .icon(Icon::ShoppingCart)
            .link("Open", format!("/admin/orders/{}", order.id))
            .keep_for(&admin)
            .await?;
    }
    Notice::new("Three products are running low")
        .color(Color::Warning)
        .markdown(
            "**Fewer than five** of each are left:\n\n- Admiralty anchor M\n- Braided dock line S\n- Brass compass L",
        )
        .link("Open", "/admin/products")
        .keep_for(&admin)
        .await?;
    Notice::new("Welcome aboard")
        .body("Notifications kept for you wait here until you read them.")
        .keep_for(&admin)
        .await
}
