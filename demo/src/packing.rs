//! A page of one order, beside its own page and its form: what goes in the box.

use navis::block::{Callout, Detail, Grid, Section, Step, Steps, Text};
use navis::{Color, Columns, Currency, Done, Icon, InputForm, Notice, Page, RecordContext};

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

    let mut list = Grid::new(Columns::Two);
    for line in &lines {
        let name = products
            .iter()
            .find(|product| product.id == line.product_id)
            .map_or_else(|| format!("#{}", line.product_id), |product| product.name.clone());
        list = list.add(Detail::new(name, format!("× {}", line.quantity)));
    }
    let mut page = Page::new(format!("{} {}", cx.text("Packing"), order.number))
        .description(cx.text("What goes in the box"))
        .add(
            Grid::new(Columns::Three)
                .add(Detail::new(cx.text("Items"), items.to_string()))
                .add(Detail::new(cx.text("Lines"), lines.len().to_string()))
                .add(Detail::new(cx.text("Total"), cx.money(total, Currency::USD))),
        )
        .add(Section::new(cx.text("In the box")).add(list));
    if order.status == OrderStatus::Shipped {
        page = page.add(Callout::new(cx.text("This order has shipped")).color(Color::Success));
    }
    Ok(page)
}

fn packable(_user: &User, order: &Order) -> bool {
    matches!(order.status, OrderStatus::Paid | OrderStatus::Shipped)
}

/// Where the order is: placed, paid, at sea, delivered.
#[navis::page(resource = Orders, slug = "delivery", label = "Delivery")]
async fn delivery(cx: RecordContext<User, Order>) -> navis::Result<Page> {
    let order = cx.record();
    let placed = order.placed_at.strftime("%b %-d").to_string();
    let (reached, moving) = match order.status {
        OrderStatus::Placed => (1, false),
        OrderStatus::Paid => (2, false),
        OrderStatus::Shipped => (3, true),
        OrderStatus::Cancelled => (1, false),
    };
    let mut steps = Steps::new().step(cx.text("Placed"), placed);
    steps = if order.status == OrderStatus::Cancelled {
        steps.add(Step::new(cx.text("Cancelled")).icon(Icon::X).color(Color::Danger))
    } else {
        steps
            .step(cx.text("Paid"), "")
            .step(cx.text("At sea"), cx.text("Harbor Supplies, Odesa"))
            .step(cx.text("Delivered"), "")
    };
    steps = steps.reached(if order.status == OrderStatus::Cancelled {
        2
    } else {
        reached
    });
    if moving {
        steps = steps.moving(Icon::Ship);
        Notice::new(cx.text("At sea"))
            .body(cx.text("The ship left Odesa"))
            .color(Color::Info)
            .icon(Icon::Ship)
            .send();
    }
    let mut page = Page::new(format!("{} {}", cx.text("Delivery"), order.number))
        .description(cx.text("Where the order is now"))
        .add(Section::new(cx.text("On its way")).add(steps));
    if order.status == OrderStatus::Cancelled {
        page = page.add(Callout::new(cx.text("This order was cancelled")).color(Color::Danger));
    }
    Ok(page)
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
            Section::new(cx.text("New message"))
                .add(Text::new(cx.text("It goes out from the shop's address.")))
                .add(
                    InputForm::new()
                        .run(send_message)
                        .field(CustomerMessage::subject)
                        .wide()
                        .field(CustomerMessage::body)
                        .textarea()
                        .wide()
                        .submit_label(cx.text("Send")),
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
