//! A page of one order, beside its own page and its form: what goes in the box.

use navis::block::{Callout, Grid, Row, Section, Stat, Step, Steps, Text};
use navis::{Color, Columns, Currency, Done, Icon, InputForm, Justify, Page, RecordContext, Weight};

use crate::admin::{Customers, Orders};
use crate::models::{Customer, Order, OrderLine, OrderStatus, Product, User};

/// The order's packing list, for orders that are paid or on their way.
#[navis::page(resource = Orders, slug = "packing", label = "Packing", allowed = packable)]
async fn packing(cx: RecordContext<User, Order>) -> navis::Result<Page> {
    let order = cx.record();
    let lines: Vec<OrderLine> = OrderLine::query()
        .get()
        .await?
        .into_iter()
        .filter(|line| line.order_id == order.id)
        .collect();
    let products = Product::query().get().await?;
    let items: i32 = lines.iter().map(|line| line.quantity).sum();
    #[allow(clippy::cast_precision_loss, reason = "a demo's order totals")]
    let total = order.total_cents as f64 / 100.0;

    // A line a product: its name, and how many at the end of the line.
    let mut list = Section::new("In the box");
    for line in &lines {
        let name = products
            .iter()
            .find(|product| product.id == line.product_id)
            .map_or_else(|| format!("#{}", line.product_id), |product| product.name.clone());
        list = list.add(
            Row::new()
                .justify(Justify::Between)
                .add(Text::new(name).weight(Weight::Medium))
                .add(Text::new(format!("× {}", line.quantity)).color(Color::Neutral)),
        );
    }
    let mut page = Page::new(format!("{} {}", cx.text("Packing"), order.number))
        .description("What goes in the box")
        .add(
            Grid::new(Columns::Two)
                .add(Stat::new("Items", items).icon(Icon::Package))
                .add(Stat::new("Total", cx.money(total, Currency::USD)).icon(Icon::Wallet)),
        )
        .add(list);
    if order.status == OrderStatus::Shipped {
        page = page.add(Callout::new("This order has shipped").color(Color::Info));
    }
    Ok(page)
}

fn packable(cx: &RecordContext<User, Order>) -> bool {
    matches!(cx.record().status, OrderStatus::Paid | OrderStatus::Shipped)
}

/// Where the order is: placed, paid, shipped from Odesa, delivered, or cancelled after it was
/// placed. The marker between two steps says what happens now.
#[navis::page(resource = Orders, slug = "delivery", label = "Delivery")]
async fn delivery(cx: RecordContext<User, Order>) -> navis::Result<Page> {
    let order = cx.record();
    let placed = Step::new("Placed").note(cx.date(order.placed_at));
    let shipped = Step::new("Shipped");
    let (about, steps) = match order.status {
        OrderStatus::Placed => (
            "Waiting for the customer to pay",
            route(placed, shipped).reached(1).moving(Icon::Clock),
        ),
        OrderStatus::Paid => (
            "Paid, being packed in Odesa",
            route(placed, shipped).reached(2).moving(Icon::Package),
        ),
        OrderStatus::Shipped => (
            "On its way to the customer",
            route(placed, shipped.note("From Odesa")).reached(3).moving(Icon::Ship),
        ),
        OrderStatus::Delivered => (
            "With the customer",
            route(placed, shipped.note("From Odesa")).reached(4),
        ),
        OrderStatus::Cancelled => (
            "Cancelled, nothing ships",
            Steps::new()
                .add(placed)
                .add(Step::new("Cancelled").icon(Icon::X))
                .reached(2)
                .color(Color::Neutral),
        ),
    };
    Ok(Page::new(format!("{} {}", cx.text("Delivery"), order.number))
        .description(about)
        .add(Section::new("Route").add(steps)))
}

/// The way of an order that goes ahead.
fn route(placed: Step, shipped: Step) -> Steps {
    Steps::new()
        .add(placed)
        .step("Paid", "")
        .add(shipped)
        .step("Delivered", "")
}

/// A message to the customer: a form on a page of the customer's own.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct CustomerMessage {
    #[validate(required, max_length(120))]
    pub subject: String,
    #[validate(required)]
    pub body: String,
}

#[navis::page(resource = Customers, slug = "message", label = "Message")]
async fn message(cx: RecordContext<User, Customer>) -> navis::Result<Page> {
    let customer = cx.record();
    Ok(Page::new(format!("{} {}", cx.text("Message to"), customer.name))
        .description(customer.email.clone())
        .add(
            Section::new("New message")
                .add(Text::new(cx.text("It goes out from the shop's address.")))
                .add(
                    InputForm::new()
                        .run(send_message)
                        .field(CustomerMessage::subject)
                        .wide()
                        .field(CustomerMessage::body)
                        .textarea()
                        .wide()
                        .submit_label("Send"),
                ),
        ))
}

async fn send_message(cx: RecordContext<User, Customer>, message: CustomerMessage) -> navis::Result<Done> {
    let _ = (&message.subject, &message.body);
    Ok(Done::notice(format!(
        "{} {}",
        cx.text("Message sent to"),
        cx.record().email
    )))
}
