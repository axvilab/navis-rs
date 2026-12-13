//! Field kinds from outside the panel, as a plugin writes them: the control a field is edited
//! with, what it starts with, and what was sent read before the input struct reads it.

mod support;

use std::sync::Mutex;

use laravel::model::create;
use laravel::testing::prelude::*;
use navis::kind::{CellValue, Control, FieldContext, FieldKind, InputType, Sent};
use navis::{Done, Form, InputForm, Page, PageContext, Resource, Textual, WholeNumber};
use serde_json::json;
use support::{Product, User, app, sqlite};

/// A code kept in capitals, typed in any case; one with a space can't be read.
pub struct Code;

impl<T: Textual> FieldKind<T> for Code {
    fn control(&self, cx: &FieldContext<'_>) -> Control {
        Control::text()
            .prefix("#")
            .data("case", "upper")
            .data("Bad name", cx.name())
    }

    fn fill(&self, value: &CellValue, _: &FieldContext<'_>) -> String {
        value.plain().to_lowercase()
    }

    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        if sent.contains(' ') {
            return Sent::invalid(cx.text("A code has no spaces."));
        }
        Sent::value(sent.to_uppercase())
    }
}

/// Stars, one to five, on a slider.
pub struct Stars;

impl<T: WholeNumber> FieldKind<T> for Stars {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        Control::input(InputType::Range).range(1.0, 5.0).step(1.0)
    }
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku)
            .kind(Code)
            .field(Product::price_cents)
            .kind(Stars)
    }
}

static CODE: Mutex<String> = Mutex::new(String::new());

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Coupon {
    #[validate(required)]
    pub code: String,
}

#[navis::page(slug = "coupon")]
async fn coupon(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Coupon").add(InputForm::new().run(save_coupon).field(Coupon::code).kind(Code)))
}

async fn save_coupon(_cx: PageContext<User>, input: Coupon) -> navis::Result<Done> {
    *CODE.lock().expect("the code") = input.code;
    Ok(Done::notice("Saved"))
}

fn sent(sku: &str) -> [(&'static str, String); 5] {
    [
        ("name", "Rope".to_owned()),
        ("sku", sku.to_owned()),
        ("price_cents", "4".to_owned()),
        ("status", "active".to_owned()),
        ("in_stock", "0".to_owned()),
    ]
}

#[tokio::test]
async fn a_field_is_drawn_filled_and_read_by_its_kind() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "AB-1",
            price_cents: 3,
            status: "active"
        })
        .await
    })
    .await?;

    // Drawn with the kind's control and filled as it says; a data name it can't take is left out.
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<span class=\"nv-affix is-prefix\"><span>#</span></span>")
        .assert_see("value=\"ab-1\"")
        .assert_see("data-case=\"upper\"")
        .assert_dont_see("data-Bad")
        .assert_see("type=\"range\"")
        .assert_see("min=\"1\" max=\"5\" step=\"1\"");

    // Read before the input struct reads it.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .from("/admin/products/1/edit")
        .form(sent("cd-2"))
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "id": 1, "sku": "CD-2", "price_cents": 4 }))
        .await;

    // What it can't read is said under the field, nothing is saved, and the form shows what
    // was typed.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .from("/admin/products/1/edit")
        .form(sent("e f"))
        .await
        .assert_redirect_back_with_errors(&["sku"]);
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(sent("e f"))
        .await
        .assert_status(422)
        .assert_see("A code has no spaces.")
        .assert_see("value=\"e f\"");
    app.assert_database_has("products", json!({ "id": 1, "sku": "CD-2" }))
        .await;
    Ok(())
}

#[tokio::test]
async fn a_page_form_reads_a_field_by_its_kind() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.post("/admin/coupon")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/coupon")
        .form([("_form", "save_coupon"), ("code", "x 1")])
        .await
        .assert_redirect_back()
        .assert_invalid_in("save_coupon", &["code"]);
    assert_eq!(*CODE.lock().expect("the code"), "");

    app.post("/admin/coupon")
        .acting_as(&admin)
        .form([("_form", "save_coupon"), ("code", "spring")])
        .await
        .assert_redirect_to("/admin/coupon");
    assert_eq!(*CODE.lock().expect("the code"), "SPRING");
    Ok(())
}
