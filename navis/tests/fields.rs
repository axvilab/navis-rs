//! Fields beyond one plain box: money, and the others a form offers.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use navis::{Action, Currency, Filled, Form, Resource, Values};
use serde_json::json;
use std::collections::BTreeMap;

use support::{Bundle, Finish, Part, Product, app, on_each_database};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
    /// Only for a product in stock; hidden, it isn't sent.
    pub notes: Option<String>,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .field(Product::notes)
            .markdown()
            .visible_when(Product::in_stock, true)
    }
}

/// A bundle's form: words, finishes ticked, rows of parts and named details.
#[laravel::input(fills = Bundle)]
#[validate(anyone)]
pub struct StoreBundle {
    #[validate(required)]
    pub name: String,
    #[validate(max_items(5), distinct, each(max_length(12)))]
    pub tags: Vec<String>,
    pub finishes: Vec<Finish>,
    pub parts: Vec<Part>,
    #[validate(each(max_length(20)))]
    pub specs: BTreeMap<String, String>,
}

pub struct Bundles;

#[navis::resource(input = StoreBundle)]
impl Resource for Bundles {
    type Model = Bundle;
}

/// Bundles again, whose name a field action tidies while the form holds words.
pub struct Kits;

#[navis::resource(input = StoreBundle)]
impl Resource for Kits {
    type Model = Bundle;
    const SLUG: Option<&'static str> = Some("kits");

    fn form(form: Form<Bundle>) -> Form<Bundle> {
        form.field(Bundle::name)
            .suffix_action(
                Action::new("Shout").run_form(async |_: Option<Bundle>, form: Values<Bundle>| {
                    let name = form.text(Bundle::name).unwrap_or_default();
                    Ok(Filled::set(Bundle::name, name.to_uppercase()))
                }),
            )
            .field(Bundle::tags)
            .split_keys([navis::SplitKey::Tab, navis::SplitKey::Text(";;")])
    }
}

async fn bundle(app: &Application, id: i64) -> laravel::Result<Bundle> {
    Ok(app.scope(async || Bundle::find(id).await).await?.expect("the bundle"))
}

fn fields(price: &str) -> [(&str, &str); 5] {
    [
        ("name", "Rope"),
        ("sku", "SKU-1"),
        ("price_cents", price),
        ("status", "active"),
        ("in_stock", "0"),
    ]
}

async fn money_is_typed_in_whole_units_and_kept_in_cents(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        // The currency's code, not its symbol, beside a box to type an amount in.
        .assert_see("<span class=\"nv-affix is-prefix\"><span>USD</span></span>")
        .assert_see("name=\"price_cents\" id=\"nv-field-price_cents\" type=\"text\"")
        .assert_see("inputmode=\"decimal\"");

    // Written as people write it, with a group space and a decimal comma.
    app.post("/admin/products")
        .acting_as(&admin)
        .form(fields("1 234,50"))
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "sku": "SKU-1", "price_cents": 123_450 }))
        .await;
    // In English a comma before three digits groups thousands.
    let mut grouped = fields("1,234");
    grouped[1] = ("sku", "SKU-2");
    app.post("/admin/products")
        .acting_as(&admin)
        .form(grouped)
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "sku": "SKU-2", "price_cents": 123_400 }))
        .await;

    // Edited in dollars again.
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("value=\"1234.50\"");

    // In Ukrainian and German the code stands after the box, as they write the currency.
    for lang in ["uk", "de"] {
        let picked = app
            .post("/admin/language")
            .acting_as(&admin)
            .from("/admin")
            .form([("lang", lang)])
            .await;
        app.get("/admin/products/1/edit")
            .acting_as(&admin)
            .with_cookies_from(&picked)
            .await
            .assert_see("<span class=\"nv-affix is-suffix\"><span>USD</span></span>")
            .assert_dont_see("$</span>");
    }
    Ok(())
}

async fn an_amount_that_cant_be_kept_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "SKU-1",
            price_cents: 100,
            status: "active"
        })
        .await
    })
    .await?;
    for typed in ["19.999", "ten", "-1"] {
        app.post("/admin/products/1")
            .acting_as(&admin)
            .from("/admin/products/1/edit")
            .form(fields(typed))
            .await
            .assert_redirect_back_with_errors(&["price_cents"]);
    }
    // What was typed comes back as typed.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(fields("19.999"))
        .await
        .assert_status(422)
        .assert_see("value=\"19.999\"")
        // Not "an integer": the cents the struct holds are nothing the user sees.
        .assert_see("The Price field must be a valid amount.");
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(fields("-1"))
        .await
        .assert_status(422)
        .assert_see("The Price field must be at least 0.00.");
    // A good amount comes back as typed too when another field is wrong.
    let mut wrong = fields("19,99");
    wrong[0] = ("name", "");
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(wrong)
        .await
        .assert_status(422)
        .assert_see("value=\"19,99\"");
    // And on the form's own page, which gets it back through the session.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .from("/admin/products/1/edit")
        .form(wrong)
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("id=\"nv-field-name-error\"")
        .assert_see("value=\"19,99\"");
    app.assert_database_has("products", json!({ "id": 1, "price_cents": 100 }))
        .await;
    Ok(())
}

async fn lists_are_edited_and_kept_as_json(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/bundles/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        // Words: a box that adds chips.
        .assert_see("name=\"tags[]\" id=\"nv-field-tags\"")
        .assert_see("data-tags-input")
        .assert_see(r#"data-tags='[","]'"#)
        // Finishes: a box to tick for each.
        .assert_see("name=\"finishes[]\" id=\"nv-field-finishes-brass\" value=\"brass\"")
        // Parts: rows from a template, with a field per field of `Part`.
        .assert_see("name=\"parts[__index__][quantity]\"")
        .assert_see("No rows yet.")
        // Details: a name and a value.
        .assert_see("name=\"specs[__index__][key]\"");

    app.post("/admin/bundles")
        .acting_as(&admin)
        .form([
            ("name", "Mooring kit"),
            ("tags[]", "rope"),
            ("tags[]", " "),
            ("tags[]", "knot"),
            ("finishes[]", "brass"),
            ("finishes[]", "bronze"),
            ("parts[0][name]", "Shackle"),
            ("parts[0][quantity]", "2"),
            ("parts[1][name]", ""),
            ("parts[1][quantity]", ""),
            ("parts[2][name]", "Line"),
            ("parts[2][quantity]", "1"),
            ("specs[0][key]", "Colour"),
            ("specs[0][value]", "Red"),
            ("specs[1][key]", ""),
            ("specs[1][value]", "lost"),
        ])
        .await
        .assert_redirect_to("/admin/bundles");
    let kit = bundle(&app, 1).await?;
    assert_eq!(kit.tags.0, vec!["rope", "knot"]);
    assert_eq!(kit.finishes.0, vec![Finish::Brass, Finish::Bronze]);
    assert_eq!(
        kit.parts.0,
        vec![
            Part {
                name: "Shackle".into(),
                quantity: 2
            },
            Part {
                name: "Line".into(),
                quantity: 1
            }
        ]
    );
    assert_eq!(kit.specs.0, BTreeMap::from([("Colour".to_owned(), "Red".to_owned())]));

    // The form shows them again.
    app.get("/admin/bundles/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<span class=\"nv-tag-text\">knot</span>")
        .assert_see("name=\"tags[]\" value=\"knot\"")
        .assert_see("value=\"brass\" checked")
        .assert_dont_see("value=\"steel\" checked")
        .assert_see("name=\"parts[1][name]\" id=\"nv-field-parts-1-name\" value=\"Line\"")
        .assert_see("name=\"specs[0][key]\" id=\"nv-field-specs-0-key\" value=\"Colour\"");

    // Nothing ticked and nothing typed empties them.
    app.post("/admin/bundles/1")
        .acting_as(&admin)
        .form([("name", "Mooring kit")])
        .await
        .assert_redirect_to("/admin/bundles");
    let kit = bundle(&app, 1).await?;
    assert!(kit.tags.0.is_empty() && kit.finishes.0.is_empty() && kit.parts.0.is_empty() && kit.specs.0.is_empty());
    Ok(())
}

async fn what_is_wrong_in_a_list_is_shown_where_it_is(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.post("/admin/bundles")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form([
            ("name", "Mooring kit"),
            ("tags[]", "rope"),
            ("tags[]", "much-too-long-word"),
            ("parts[0][name]", ""),
            ("parts[0][quantity]", ""),
            ("parts[1][name]", "Shackle"),
            ("parts[1][quantity]", "0"),
            ("specs[0][key]", "Colour"),
            ("specs[0][value]", "a value far too long to keep"),
        ])
        .await
        .assert_status(422)
        // The word, by itself.
        .assert_see("<li class=\"nv-tag is-invalid\" data-tag>")
        .assert_see("«much-too-long-word»:")
        // The blank row went; the row with the wrong quantity is now the first, and says so.
        .assert_see("name=\"parts[0][quantity]\" id=\"nv-field-parts-0-quantity\" value=\"0\" aria-invalid=\"true\"")
        .assert_dont_see("name=\"parts[1][name]\"")
        // The value, beside its name.
        .assert_see("name=\"specs[0][value]\" id=\"nv-field-specs-0-value\" value=\"a value far too long to keep\" aria-invalid=\"true\"");
    app.assert_database_count("bundles", 0).await;
    Ok(())
}

async fn a_field_shows_while_another_holds_a_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let notes = "data-visible-when=\"in_stock\" data-visible-values='[\"1\"]'";
    // A new product isn't in stock, so its notes wait.
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_see(&format!("{notes} hidden>"));

    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "SKU-1",
            price_cents: 100,
            status: "active",
            in_stock: true
        })
        .await
    })
    .await?;
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_see(&format!("{notes}>"));

    // A form sent back follows what was sent, not the record.
    let mut sent = fields("1").to_vec();
    sent[0] = ("name", "");
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(sent)
        .await
        .assert_status(422)
        .assert_see(&format!("{notes} hidden>"));

    // Hidden, it isn't sent, and the struct lets it be missing.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .form(fields("1"))
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "id": 1, "in_stock": false, "notes": null }))
        .await;
    Ok(())
}

async fn markdown_is_written_with_marks_and_previewed_safely(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_see("data-markdown-tool=\"bold\"")
        .assert_see("data-markdown-input=\"\"")
        .assert_see("name=\"notes\" id=\"nv-field-notes\" rows=\"10\"")
        // Its part of the script comes with the field, and only there.
        .assert_see("data-part=\"markdown\" data-script=\"http://localhost/vendor/navis/js/markdown.js?id=")
        .assert_see("<script defer src=\"http://localhost/vendor/navis/js/markdown.js?id=");
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("markdown.js");
    app.get("/vendor/navis/js/markdown.js").await.assert_ok();

    // The browser drops the first newline of a text box, so one the text begins with is kept.
    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "NT-1",
            price_cents: 2490,
            status: "published",
            notes: Some("\nDry rope".to_owned()),
        })
        .await
    })
    .await?;
    let page = app.get("/admin/products/1/edit").acting_as(&admin).await;
    assert!(page.assert_ok().text().contains(">\n\nDry rope</textarea>"));

    // The preview is the panel's: cleaned, and only for people inside it.
    app.post("/admin/markdown")
        .acting_as(&admin)
        .form([(
            "text",
            "**Dry** rope <script>alert(1)</script> [x](javascript:alert(1))",
        )])
        .await
        .assert_ok()
        .assert_see("<strong>Dry</strong>")
        .assert_dont_see("<script")
        .assert_dont_see("javascript:");
    app.post("/admin/markdown")
        .form([("text", "**Dry**")])
        .await
        .assert_redirect_to("/admin/login");
    // A box someone typed is a task list's box, never a field.
    app.post("/admin/markdown")
        .acting_as(&admin)
        .form([("text", "- [x] coiled\n\n<input type=\"text\" name=\"card\">")])
        .await
        .assert_ok()
        .assert_see("type=\"checkbox\"")
        .assert_dont_see("type=\"text\"")
        .assert_dont_see("name=\"card\"");
    Ok(())
}

/// Without the script, the field's Preview button sends the form to a page that shows the field
/// it names, for people inside the panel, with the form's token.
async fn markdown_is_previewed_on_a_page_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_see("formaction=\"/admin/markdown/page\"")
        .assert_see("formenctype=\"application/x-www-form-urlencoded\"")
        .assert_see("name=\"_preview\" value=\"notes\"")
        .assert_see("data-markdown-mode=\"side\"");
    let sent = [
        ("name", "Rope"),
        ("notes", "**Dry** rope <script>alert(1)</script>"),
        ("_preview", "notes"),
    ];
    app.post("/admin/markdown/page")
        .acting_as(&admin)
        .form(sent)
        .await
        .assert_ok()
        .assert_see("<strong>Dry</strong> rope")
        .assert_see("nv-markdown-page-text")
        .assert_dont_see("<script>alert");
    app.post("/admin/markdown/page")
        .acting_as(&admin)
        .form([("notes", ""), ("_preview", "notes")])
        .await
        .assert_ok()
        .assert_see("Nothing to preview yet.");
    app.post("/admin/markdown/page")
        .form(sent)
        .await
        .assert_redirect_to("/admin/login");
    app.post("/admin/markdown/page")
        .acting_as(&admin)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "stale"), ("notes", "**Dry**"), ("_preview", "notes")])
        .await
        .assert_status(403)
        .assert_header("x-csrf-error", "token-mismatch");
    Ok(())
}

/// Each user's previews are counted: past 120 a minute they wait.
async fn markdown_previews_are_limited(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    for _ in 0..120 {
        app.post("/admin/markdown")
            .acting_as(&admin)
            .form([("text", "a")])
            .await
            .assert_ok();
    }
    app.post("/admin/markdown/page")
        .acting_as(&admin)
        .form([("notes", "a"), ("_preview", "notes")])
        .await
        .assert_status(429);
    Ok(())
}

/// A field action brings the form back without the empty word its typing box sent, and the
/// record saved after it keeps no empty word.
async fn a_field_action_keeps_no_empty_word(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let form = app
        .post("/admin/kits/fields/name/shout")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", "kit"), ("tags[]", "rope"), ("tags[]", "")])
        .await;
    form.assert_ok()
        .assert_see("value=\"KIT\"")
        .assert_see(r#"data-tags='["\t",";;"]'"#)
        .assert_see("name=\"tags[]\" value=\"rope\"")
        .assert_dont_see("name=\"tags[]\" value=\"\"")
        .assert_dont_see("Remove None");
    // Without the script, the form's page shows what it holds now.
    let back = app
        .post("/admin/kits/fields/name/shout")
        .acting_as(&admin)
        .form([("name", "kit"), ("tags[]", "rope"), ("tags[]", "")])
        .await;
    app.get("/admin/kits/create")
        .acting_as(&admin)
        .with_cookies_from(&back)
        .await
        .assert_ok()
        .assert_see("name=\"tags[]\" value=\"rope\"")
        .assert_dont_see("name=\"tags[]\" value=\"\"")
        .assert_dont_see("Remove None");
    app.post("/admin/kits")
        .acting_as(&admin)
        .form([("name", "KIT"), ("tags[]", "rope"), ("tags[]", "")])
        .await
        .assert_redirect_to("/admin/kits");
    assert_eq!(bundle(&app, 1).await?.tags.0, vec!["rope"]);
    Ok(())
}

#[model]
pub struct Measure {
    pub id: i64,
    pub amount: Decimal,
}

#[laravel::input(fills = Measure)]
#[validate(anyone)]
pub struct StoreMeasure {
    pub amount: Decimal,
}

pub struct Measures;

#[navis::resource(input = StoreMeasure)]
impl Resource for Measures {
    type Model = Measure;
}

/// More digits than a float keeps, where the database keeps them (SQLite doesn't).
async fn a_long_decimal_is_saved_as_it_was(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let before = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("measures", |table| {
                        table.id();
                        table.decimal("amount", 30, 10);
                    })
                    .await
            })
            .await?;
            let amount: Decimal = "12345678901234567.0123456789".parse().unwrap();
            create!(Measure { amount }).await?;
            Measure::find_or_fail(1_i64).await
        })
        .await?
        .amount;
    let page = app.get("/admin/measures/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see(&format!("value=\"{before}\""));
    app.post("/admin/measures/1")
        .acting_as(&admin)
        .form([("amount", before.to_string())])
        .await
        .assert_redirect_to("/admin/measures");
    let after = app.scope(async || Measure::find_or_fail(1_i64).await).await?.amount;
    assert_eq!(after, before);
    Ok(())
}

on_each_database! {
    markdown_is_written_with_marks_and_previewed_safely => "navis_fields_6",
    markdown_is_previewed_on_a_page_without_the_script => "navis_fields_8",
    markdown_previews_are_limited => "navis_fields_9",
    a_field_shows_while_another_holds_a_value => "navis_fields_5",
    lists_are_edited_and_kept_as_json => "navis_fields_3",
    what_is_wrong_in_a_list_is_shown_where_it_is => "navis_fields_4",
    money_is_typed_in_whole_units_and_kept_in_cents => "navis_fields_1",
    an_amount_that_cant_be_kept_is_refused => "navis_fields_2",
    a_field_action_keeps_no_empty_word => "navis_fields_7",
    a_long_decimal_is_saved_as_it_was => "navis_fields_10",
}
