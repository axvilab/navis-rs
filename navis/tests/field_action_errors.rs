//! A field's action that can't run on what the form holds says why at the field, as a broken
//! rule does; a real failure stays a failure.

mod support;

use laravel::testing::prelude::*;
use navis::{Action, Filled, Form, Resource, Values};
use support::{Product, app, app_configured, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku)
            .suffix_action(
                Action::new("Generate").run_form(async |_: Option<Product>, form: Values<Product>| {
                    let Some(name) = form.text(Product::name).filter(|name| !name.trim().is_empty()) else {
                        return Ok(Filled::invalid(Product::name, "Type a name first."));
                    };
                    let letters: String = name.chars().take(3).collect();
                    Ok(Filled::set(Product::sku, format!("{}-001", letters.to_uppercase())))
                }),
            )
            .prefix_action(
                Action::new("Break")
                    .run_form(async |_: Option<Product>, _: Values<Product>| Err::<Filled, _>(laravel::abort(500))),
            )
    }
}

/// With the script the form comes back in place, a 422, the message at the field and what was
/// typed kept; nothing else is set.
#[tokio::test]
async fn an_action_that_cant_run_says_why_at_the_field() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.post("/admin/products/fields/sku/generate")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("name", ""), ("sku", "MINE"), ("price_cents", ""), ("status", "")])
        .await
        .assert_status(422)
        .assert_see_in_order(&[
            "id=\"nv-field-name\"",
            "<p class=\"nv-field-error\" id=\"nv-field-name-error\">",
            "Type a name first.",
        ])
        .assert_see("name=\"sku\" id=\"nv-field-sku\" type=\"text\" value=\"MINE\"");

    // With a name it runs.
    app.post("/admin/products/fields/sku/generate")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("name", "rope"), ("sku", ""), ("price_cents", ""), ("status", "")])
        .await
        .assert_ok()
        .assert_see("value=\"ROP-001\"")
        .assert_dont_see("nv-field-error");
    Ok(())
}

/// Without the script the browser goes back to the form, which shows the message.
#[tokio::test]
async fn without_the_script_the_form_shows_why_again() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let sent = app
        .post("/admin/products/fields/sku/generate")
        .acting_as(&admin)
        .from("/admin/products/create")
        .form([("name", ""), ("sku", "MINE"), ("price_cents", ""), ("status", "")])
        .await;
    sent.assert_redirect_to("/admin/products/create");
    app.get("/admin/products/create")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_ok()
        .assert_see("Type a name first.")
        .assert_see("value=\"MINE\"");
    Ok(())
}

/// A real failure is still one: the script shows its notice for it.
#[tokio::test]
async fn a_failure_stays_a_failure() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.post("/admin/products/fields/sku/break")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("name", ""), ("sku", ""), ("price_cents", ""), ("status", "")])
        .await
        .assert_status(500);
    Ok(())
}

/// In debug a failure's page is the framework's own, with what went wrong, which writes its style
/// and script in the page with the request's nonce: it is sent under the panel's policy and
/// still shows styled. Without debug the panel draws its own page, under the policy.
#[tokio::test]
async fn a_failure_in_debug_shows_the_frameworks_page() -> laravel::Result<()> {
    for debug in [true, false] {
        let (app, admin, _) = app_configured(
            sqlite(),
            |panel| panel,
            |_| {},
            move |config| {
                config.app.debug = debug;
            },
        )
        .await?;
        let sent = app
            .post("/admin/products/fields/sku/break")
            .acting_as(&admin)
            .form([("name", ""), ("sku", ""), ("price_cents", ""), ("status", "")])
            .await;
        sent.assert_status(500);
        let policy = sent.header("content-security-policy").unwrap_or_default().to_owned();
        let nonce = policy
            .split("'nonce-")
            .nth(1)
            .and_then(|rest| rest.split('\'').next())
            .unwrap_or_default()
            .to_owned();
        assert!(!nonce.is_empty(), "debug: {debug}, no policy with a nonce: {policy}");
        assert!(
            policy.contains(&format!("style-src 'self' 'nonce-{nonce}';")),
            "{policy}"
        );
        if debug {
            sent.assert_dont_see("nv-error-page");
            // Every style and script of the framework's page may run under the policy.
            let page = sent.text();
            let inline = page.matches("<style").count() + page.matches("<script").count();
            let allowed = page.matches(&format!(" nonce=\"{nonce}\">")).count();
            assert!(
                inline > 0 && allowed == inline,
                "{inline} styles and scripts, {allowed} with the nonce"
            );
        } else {
            sent.assert_see("class=\"nv-error-page\"")
                .assert_see("Something went wrong");
        }
    }
    Ok(())
}
