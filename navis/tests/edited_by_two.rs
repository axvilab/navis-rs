//! Two people with the form of one record open: what each changed is kept, and a value both changed is
//! asked about before one replaces the other.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use navis::{Form, Resource};
use support::{Product, User, app_with, on_each_database};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    #[validate(required, max_length(100))]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    #[serde(default)]
    pub in_stock: bool,
    pub released_on: Option<Date>,
    pub notes: Option<String>,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .field(Product::sku)
            .field(Product::price_cents)
            .money_minor(navis::Currency::USD)
            .field(Product::status)
            .field(Product::in_stock)
            .field(Product::released_on)
            .field(Product::notes)
            .textarea()
    }
}

const DRAWN: [(&str, &str); 6] = [
    ("name", "Rope"),
    ("sku", "T-1"),
    ("price_cents", "12.50"),
    ("status", "draft"),
    ("released_on", "2026-05-01"),
    ("notes", "Two\r\nlines"),
];

async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, i64)> {
    let (app, admin, _) = app_with(connection, |panel| panel).await?;
    let id = app
        .scope(async || {
            let product = Product::create()
                .name("Rope")
                .sku("T-1")
                .price_cents(1250)
                .status("draft");
            let released = "2026-05-01".parse::<Date>().ok();
            let product = product
                .released_on(released)
                .notes(Some("Two\nlines".to_owned()))
                .await?;
            Ok::<_, laravel::Error>(product.id)
        })
        .await?;
    Ok((app, admin, id))
}

/// The marks the form of the product carries now.
async fn marks(app: &Application, user: &User, id: i64) -> String {
    let page = app.get(format!("/admin/products/{id}/edit")).acting_as(user).await;
    let html = page.assert_ok().text().to_string();
    let (_, rest) = html.split_once("name=\"_marks\" value=\"").expect("the marks");
    rest.split('"').next().unwrap_or_default().to_owned()
}

/// Saves the form as it was drawn, with `changes` typed into it.
async fn save(app: &Application, user: &User, id: i64, marks: &str, changes: &[(&str, &str)]) -> TestResponse {
    let mut form: Vec<(&str, &str)> = DRAWN.to_vec();
    form.push(("_marks", marks));
    for (name, value) in changes {
        form.retain(|(field, _)| field != name);
        form.push((name, value));
    }
    app.post(format!("/admin/products/{id}"))
        .acting_as(user)
        .from(&format!("/admin/products/{id}/edit"))
        .form(form)
        .await
}

async fn product(app: &Application, id: i64) -> laravel::Result<Product> {
    app.scope(async || Ok(Product::find(id).await?.expect("the product")))
        .await
}

async fn what_each_changed_is_kept(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, id) = shop(connection).await?;
    let drawn = marks(&app, &admin, id).await;
    // Meanwhile everything but the name changes.
    app.scope(async || {
        let mut product = Product::find(id).await?.expect("the product");
        let changed = product
            .update()
            .sku("T-2")
            .price_cents(990)
            .status("active")
            .in_stock(true);
        let released = "2026-06-01".parse::<Date>().ok();
        changed.released_on(released).notes(Some("Other".to_owned())).await
    })
    .await?;
    save(&app, &admin, id, &drawn, &[("name", "Cord")])
        .await
        .assert_redirect();
    let now = product(&app, id).await?;
    assert_eq!(
        (now.name.as_str(), now.sku.as_str(), now.price_cents),
        ("Cord", "T-2", 990)
    );
    assert_eq!(
        (now.status.as_str(), now.in_stock, now.notes.as_deref()),
        ("active", true, Some("Other"))
    );
    assert_eq!(now.released_on, "2026-06-01".parse::<Date>().ok());
    Ok(())
}

async fn a_value_both_changed_is_asked_about(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, id) = shop(connection).await?;
    let drawn = marks(&app, &admin, id).await;
    save(&app, &admin, id, &drawn, &[("price_cents", "9.90"), ("sku", "T-3")])
        .await
        .assert_redirect();
    let mine = [("price_cents", "15.00"), ("name", "Cord")];
    let refused = save(&app, &admin, id, &drawn, &mine).await;
    refused.assert_redirect_back_with_errors(&["price_cents"]);
    let page = app.get(format!("/admin/products/{id}/edit"));
    let page = page.acting_as(&admin).with_cookies_from(&refused).await;
    page.assert_see("Somebody changed this to “9.90” while you were editing. Save again to keep yours.")
        .assert_see("value=\"15.00\"");
    let now = product(&app, id).await?;
    assert_eq!((now.name.as_str(), now.price_cents), ("Rope", 990));

    // Asked and answered: the form drawn again knows what it replaces.
    let drawn = marks(&app, &admin, id).await;
    save(
        &app,
        &admin,
        id,
        &drawn,
        &[("price_cents", "15.00"), ("name", "Cord"), ("sku", "T-3")],
    )
    .await
    .assert_redirect();
    let now = product(&app, id).await?;
    assert_eq!(
        (now.name.as_str(), now.price_cents, now.sku.as_str()),
        ("Cord", 1500, "T-3")
    );
    Ok(())
}

async fn the_same_change_and_a_form_without_marks_are_saved(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, id) = shop(connection).await?;
    let drawn = marks(&app, &admin, id).await;
    for name in ["Cord", "Cord"] {
        save(&app, &admin, id, &drawn, &[("name", name)])
            .await
            .assert_redirect();
    }
    assert_eq!(product(&app, id).await?.name, "Cord");
    // Sent by a program, or marks that make no sense.
    for marks in ["", "name", "name:zz,,:"] {
        save(&app, &admin, id, marks, &[("name", "Line")])
            .await
            .assert_redirect();
        assert_eq!(product(&app, id).await?.name, "Line");
    }
    Ok(())
}

on_each_database! {
    what_each_changed_is_kept => "navis_two_each",
    a_value_both_changed_is_asked_about => "navis_two_both",
    the_same_change_and_a_form_without_marks_are_saved => "navis_two_same",
}
