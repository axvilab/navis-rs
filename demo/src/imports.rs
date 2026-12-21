//! The last import of orders from the marketplace: how long each step took, the query it ran,
//! what the marketplace sent and the email a customer got.

use std::time::Duration;

use navis::block::{Badge, Bar, Code, CodeLanguage, Grid, HtmlPreview, JsonView, Section, Waterfall};
use navis::{Color, Columns, Height, Icon, Page, PageContext};
use serde::Serialize;

use crate::admin;
use crate::models::User;

const QUERY: &str = "-- Orders the marketplace sent that the shop doesn't have yet
INSERT INTO orders (number, customer_id, status, total_cents, placed_at)
SELECT incoming.number, customers.id, 'paid', incoming.total_cents, incoming.placed_at
FROM incoming
JOIN customers ON customers.email = incoming.email
WHERE incoming.number NOT IN (SELECT number FROM orders)
LIMIT 500;";

const EMAIL: &str = r#"<style>
  body { margin: 0; font-family: Georgia, serif; color: #1f2933; background: #f6f1ea; }
  .letter { max-width: 32rem; margin: 1.5rem auto; padding: 1.5rem; background: #ffffff; border-radius: 0.5rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; color: #0f4c5c; }
  td { padding: 0.25rem 0; }
  .total { font-weight: bold; border-top: 1px solid #d9d2c5; }
</style>
<div class="letter">
  <h1>Thank you for your order</h1>
  <p>Hello Olena, order <strong>A-1042</strong> is paid and will leave the harbour tomorrow.</p>
  <table style="width: 100%; border-collapse: collapse">
    <tr><td>Braided dock line, 2 ×</td><td style="text-align: right">$38.00</td></tr>
    <tr><td>Brass cleat</td><td style="text-align: right">$12.50</td></tr>
    <tr class="total"><td>Total</td><td style="text-align: right">$50.50</td></tr>
  </table>
  <p><a href="https://shop.example.com/orders/A-1042">Follow your parcel</a></p>
</div>"#;

/// The marketplace's import, for the admins.
#[navis::page(icon = Icon::FileClock, group = admin::SALES, label = "Import log", allowed = admins)]
pub async fn import_log(_cx: PageContext<User>) -> navis::Result<Page> {
    let ms = Duration::from_millis;
    let steps = Waterfall::new(ms(1840))
        .bar(Bar::new("Download the feed", ms(0), ms(310)).color(Color::Info))
        .bar(Bar::new("Read the orders", ms(310), ms(140)))
        .bar(Bar::new("Match customers", ms(450), ms(260)).depth(1))
        .bar(
            Bar::new("Insert an order", ms(710), ms(960))
                .depth(1)
                .badge(Badge::new("×48"))
                .note("INSERT INTO orders …")
                .selected(),
        )
        .bar(
            Bar::new("Send the emails", ms(1670), ms(170))
                .depth(1)
                .color(Color::Warning)
                .note("2 waiting for a retry"),
        );
    let payload = Incoming {
        number: "A-1042",
        paid: true,
        customer: Customer {
            name: "Olena Kovalenko",
            email: "olena@example.com",
        },
        lines: vec![
            Line {
                sku: "DL-12",
                name: "Braided dock line",
                quantity: 2,
                price: 19.0,
            },
            Line {
                sku: "BC-03",
                name: "Brass cleat",
                quantity: 1,
                price: 12.5,
            },
        ],
        coupon: None,
    };
    Ok(Page::new("Import log")
        .description("The marketplace's orders of this morning")
        .add(Section::new("Steps").add(steps))
        .add(Section::new("The query").add(Code::new(QUERY).language(CodeLanguage::Sql).copyable()))
        .add(
            Grid::new(Columns::Two)
                .add(Section::new("What the marketplace sent").add(JsonView::new(&payload).folded_from(2)))
                .add(Section::new("The email the customer got").add(HtmlPreview::new(EMAIL).height(Height::Large))),
        ))
}

/// An order as the marketplace sends it.
#[derive(Serialize)]
struct Incoming {
    number: &'static str,
    paid: bool,
    customer: Customer,
    lines: Vec<Line>,
    coupon: Option<&'static str>,
}

#[derive(Serialize)]
struct Customer {
    name: &'static str,
    email: &'static str,
}

#[derive(Serialize)]
struct Line {
    sku: &'static str,
    name: &'static str,
    quantity: u32,
    price: f64,
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}
