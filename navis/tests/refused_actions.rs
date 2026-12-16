//! What the user may not do now: refused with a reason, `Access::deny("..")`, its button shows
//! disabled and says why; refused plainly, it isn't shown; and either way the server refuses it.

mod support;

use laravel::auth::Access;
use laravel::testing::prelude::*;
use navis::block::{Button, RecordList, Section};
use navis::{
    Action, ActionName, Actions, Done, Filled, Form, Icon, Language, Notice, Page, PageContext, Permission,
    RecordContext, Resource, Shown, Values,
};
use support::{Order, Product, QueryLog, User, app_with, products, sqlite};

const PAID: &str = "Paid orders can't be <changed>";
const PAID_HTML: &str = "Paid orders can&#039;t be &lt;changed&gt;";

pub struct OrderPolicy;

#[laravel::auth::policy]
impl OrderPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _order: &Order) -> bool {
        true
    }
    pub fn create(user: &User) -> Access {
        if user.name == "Full" {
            return Access::deny("The order book is full");
        }
        user.is_admin.into()
    }
    pub async fn update(user: &User, order: &Order) -> laravel::Result<Access> {
        Ok(if order.is_paid {
            Access::deny(PAID)
        } else {
            user.is_admin.into()
        })
    }
    pub fn delete(user: &User, order: &Order) -> Access {
        if !user.is_admin {
            return Access::from(false);
        }
        if order.is_paid {
            Access::deny(PAID)
        } else {
            Access::allow()
        }
    }
    pub fn ship(user: &User, _order: &Order) -> bool {
        user.is_admin
    }
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required)]
    pub reference: String,
}

const REFUND: ActionName<Orders> = ActionName::new("refund");
const SHIP: ActionName<Orders> = ActionName::new("ship");

pub struct Orders;

#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::reference).suffix_action(
            Action::new("number")
                .permission(Permission::Update)
                .allowed(|cx: &RecordContext<User, Order>| match cx.record().reference.as_str() {
                    "ORD-3" => Access::deny("It has its number"),
                    _ => Access::allow(),
                })
                .run_form(async |_: Option<Order>, _: Values<Order>| Ok(Filled::set(Order::reference, "ORD-9"))),
        )
    }

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            // Its own words, then the policy's plain answer.
            .row(
                Action::new(REFUND)
                    .icon(Icon::Undo2)
                    .shown(Shown::Inline)
                    .on_record()
                    .confirm("Refund :title?")
                    .policy(OrderPolicy::ship)
                    .allowed(|cx: &RecordContext<User, Order>| match cx.record().is_paid {
                        true => Access::allow(),
                        false => Access::deny("Nothing has been paid yet"),
                    })
                    .run(async || Ok(Done::notice("Refunded"))),
            )
            .row(
                Action::new(SHIP)
                    .shown(Shown::Menu)
                    .on_record()
                    .policy(OrderPolicy::ship)
                    .allowed(|cx: &RecordContext<User, Order>| cx.record().is_paid)
                    .run(async |cx: RecordContext<User, Order>| {
                        // The order changes, and with it what its buttons say.
                        let mut order = cx.record().clone();
                        order.update().is_paid(false).await?;
                        Ok(Done::notice(Notice::new("Shipped").actions([
                            Button::action(REFUND, &order),
                            Button::action(SHIP, &order),
                        ])))
                    }),
            )
            .row(Action::replicate().shown(Shown::Inline))
            .bulk(
                Action::new("remind")
                    .allowed(|cx: &RecordContext<User, Order>| !cx.record().reference.is_empty())
                    .policy(OrderPolicy::ship)
                    .allowed(|cx: &RecordContext<User, Order>| match cx.record().is_paid {
                        true => Access::deny("It is paid"),
                        false => Access::allow(),
                    })
                    .run_many(async |orders: Vec<Order>| Ok(Done::notice(format!("{} reminded", orders.len())))),
            )
            .bulk(
                Action::new("never")
                    .allowed(|_: &RecordContext<User, Order>| Access::deny("Not this year"))
                    .policy(OrderPolicy::ship)
                    .run_many(async |_: Vec<Order>| Ok(Done::default())),
            )
    }
}

/// A resource whose own `allowed` says why.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    async fn allowed(cx: &PageContext<User>, operation: navis::Operation<'_, Product>) -> Access {
        match operation {
            navis::Operation::Delete(product) if product.status == "active" => Access::deny("It is on sale"),
            navis::Operation::Delete(_) => cx.user().is_admin.into(),
            navis::Operation::View(product) if product.name == "Secret" => Access::deny_as_not_found(),
            _ => Access::allow(),
        }
    }
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

#[navis::page]
async fn desk(_cx: PageContext<User>) -> navis::Result<Page> {
    let orders = Order::query().order_by(Order::id).get().await?;
    let buttons: Vec<navis::block::Block> = orders
        .iter()
        .flat_map(|order| [Button::action(REFUND, order), Button::action(SHIP, order)])
        .map(Into::into)
        .collect();
    let mut section = Section::new("Orders");
    for button in buttons {
        section = section.add(button);
    }
    Ok(Page::new("Desk")
        .actions(orders.first().map(|order| Button::action(REFUND, order)))
        .add(section))
}

#[navis::page]
async fn book(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Book").add(RecordList::<Orders>::new()))
}

const TRANSLATIONS: &str = r#"{ "Nothing has been paid yet": "Ще нічого не сплачено", "It is paid": "Вже сплачено" }"#;

/// Orders 1 and 3, not paid, and 2, paid; an admin and a clerk.
async fn shop() -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.translations(Language::Uk, TRANSLATIONS)).await?;
    let clerk = app
        .scope(async || {
            for (reference, is_paid) in [("ORD-1", false), ("ORD-2", true), ("ORD-3", false)] {
                laravel::model::create!(Order { reference, is_paid }).await?;
            }
            laravel::model::create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password",
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn page(app: &Application, user: &User, address: &str) -> String {
    let page = app.get(address).acting_as(user).header("accept-language", "en").await;
    page.assert_ok();
    page.text()
}

/// The table's row of the order with this key.
fn row<'a>(html: &'a str, key: &str) -> &'a str {
    let row = html.split(&format!("data-key=\"{key}\"")).nth(1).expect("the row");
    row.split("</tr>").next().unwrap_or_default()
}

/// The disabled things in `html`, each as its markup up to its end.
fn refused(html: &str) -> Vec<&str> {
    html.split("data-refused")
        .skip(1)
        .map(|rest| rest.split("</button>").next().unwrap_or_default())
        .collect()
}

/// The opening tag around each `data-refused`.
fn tags(html: &str) -> Vec<String> {
    html.match_indices("data-refused")
        .map(|(at, _)| {
            let start = html[..at].rfind('<').unwrap_or(0);
            let end = at + html[at..].find('>').unwrap_or(0);
            html[start..end].to_owned()
        })
        .collect()
}

#[tokio::test]
async fn a_row_shows_what_it_refuses_with_the_reason() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    let html = page(&app, &admin, "/admin/orders").await;

    let unpaid = row(&html, "1");
    let found = refused(unpaid);
    // As the button, and in the menu it folds into on a phone.
    assert_eq!(found.len(), 2, "{unpaid}");
    for part in &found {
        assert!(
            part.contains("Refund") && part.contains("Nothing has been paid yet"),
            "{part}"
        );
    }
    assert!(!unpaid.contains("actions/ship"), "a plain no hides it: {unpaid}");
    assert!(unpaid.contains("/admin/orders/1/edit"), "{unpaid}");

    let paid = row(&html, "2");
    assert!(paid.contains("formaction=\"/admin/orders/actions/refund\""), "{paid}");
    assert!(!paid.contains("/admin/orders/2/edit"), "{paid}");
    assert!(!paid.contains("formaction=\"/admin/orders/actions/delete\""), "{paid}");
    let found = refused(paid);
    assert!(
        found
            .iter()
            .any(|part| part.contains(">Edit<") && part.contains(PAID_HTML)),
        "{paid}"
    );
    assert!(
        found
            .iter()
            .any(|part| part.contains(">Delete<") && part.contains(PAID_HTML)),
        "{paid}"
    );
    assert!(!html.contains("be <changed>"), "the reason is escaped");

    // It keeps the focus and sends nothing, with the script or without.
    for tag in tags(&html) {
        assert!(tag.contains("aria-disabled=\"true\""), "{tag}");
        assert!(!tag.contains(" disabled"), "{tag}");
        assert!(tag.starts_with("<span") || tag.contains("type=\"button\""), "{tag}");
        for sent in [
            "formaction",
            "form=",
            "name=",
            "data-confirm",
            "data-keys",
            "href",
            "hx-",
        ] {
            assert!(!tag.contains(sent), "{sent} in {tag}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_reason_is_only_for_who_could_do_it_otherwise() -> laravel::Result<()> {
    let (app, _, clerk) = shop().await?;
    let html = page(&app, &clerk, "/admin/orders").await;
    for (key, html) in [("1", row(&html, "1")), ("2", row(&html, "2"))] {
        for action in ["Refund", "Delete", "actions/ship", "Duplicate"] {
            assert!(!html.contains(action), "{action} of order {key}: {html}");
        }
    }
    // The policy tells everyone why a paid order can't be changed.
    assert!(row(&html, "2").contains(PAID_HTML));
    assert!(!row(&html, "1").contains("data-refused"));
    Ok(())
}

#[tokio::test]
async fn the_reason_is_translated() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    app.get("/admin/orders")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Ще нічого не сплачено")
        .assert_dont_see("Nothing has been paid yet");
    Ok(())
}

#[tokio::test]
async fn a_records_header_shows_it_too() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    for address in ["/admin/orders/1", "/admin/orders/1/edit"] {
        let html = page(&app, &admin, address).await;
        assert!(
            refused(&html)
                .iter()
                .any(|part| part.contains("Nothing has been paid yet")),
            "{address}"
        );
        assert!(html.contains("nv-delete-record"), "{address}");
    }
    let html = page(&app, &admin, "/admin/orders/2").await;
    let found = refused(&html);
    for label in [">Edit<", ">Delete<"] {
        assert!(
            found
                .iter()
                .any(|part| part.contains(label) && part.contains(PAID_HTML)),
            "{label} in {found:?}"
        );
    }
    assert!(!html.contains("nv-delete-record"));
    assert!(!html.contains("href=\"/admin/orders/2/edit\""));
    Ok(())
}

#[tokio::test]
async fn a_bulk_action_and_a_rows_box_say_why_not() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    let html = page(&app, &admin, "/admin/orders").await;
    let bar = html.split("data-bulk>").nth(1).expect("the bar");
    let bar = bar.split("</form>").next().unwrap_or_default();
    assert!(bar.contains("formaction=\"/admin/orders/bulk/remind\""), "{bar}");
    let found = refused(bar);
    assert_eq!(found.len(), 1, "{bar}");
    assert!(
        found[0].contains("Never") && found[0].contains("Not this year"),
        "{bar}"
    );
    // No bulk action takes the paid order: its box says why.
    assert!(row(&html, "1").contains("data-select-row"));
    let paid = row(&html, "2");
    assert!(!paid.contains("data-select-row"), "{paid}");
    let found = paid.split("role=\"checkbox\"").nth(1).expect("a box that is off");
    let found = found.split("</td>").next().unwrap_or_default();
    assert!(found.contains("It is paid"), "{found}");

    // Sent all the same, it is left out, and the notice says why.
    let answer = app
        .post("/admin/orders/bulk/remind")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .form([("records[]", "1"), ("records[]", "2")])
        .await;
    answer.assert_redirect_to("/admin/orders");
    app.get("/admin/orders")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .with_cookies_from(&answer)
        .await
        .assert_see("1 reminded")
        .assert_see("Вже сплачено");
    Ok(())
}

#[tokio::test]
async fn a_list_among_blocks_and_the_button_that_creates() -> laravel::Result<()> {
    let (app, admin, clerk) = shop().await?;
    let html = page(&app, &admin, "/admin/book").await;
    assert!(
        refused(row(&html, "1"))
            .iter()
            .any(|part| part.contains("Nothing has been paid yet"))
    );
    assert!(refused(row(&html, "2")).iter().any(|part| part.contains(PAID_HTML)));

    assert!(
        page(&app, &admin, "/admin/orders")
            .await
            .contains("href=\"/admin/orders/create\"")
    );
    assert!(!page(&app, &clerk, "/admin/orders").await.contains("New order"));
    let full = app
        .scope(async || {
            laravel::model::create!(User {
                name: "Full",
                email: "full@example.com",
                is_admin: true,
                password: "demo-password",
            })
            .await
        })
        .await?;
    let html = page(&app, &full, "/admin/orders").await;
    assert!(!html.contains("href=\"/admin/orders/create\""));
    // The header's button, and each row's "Duplicate", in the row and in its menu.
    let found = refused(&html);
    let full_book = found.iter().filter(|part| part.contains("The order book is full"));
    assert_eq!(full_book.count(), 7, "{found:?}");
    for address in ["/admin/orders/create", "/admin/orders/create?replicate=1"] {
        app.get(address)
            .acting_as(&full)
            .await
            .assert_forbidden()
            .assert_see("The order book is full");
    }
    app.post("/admin/orders")
        .acting_as(&full)
        .form([("reference", "ORD-4")])
        .await
        .assert_forbidden();
    app.assert_database_count("orders", 3).await;
    Ok(())
}

#[tokio::test]
async fn a_button_of_a_page_shows_what_its_action_answers() -> laravel::Result<()> {
    let (app, admin, clerk) = shop().await?;
    let html = page(&app, &admin, "/admin/desk").await;
    // One in the header, two in the section.
    let found = refused(&html);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found
            .iter()
            .all(|part| part.contains("Refund") && part.contains("Nothing has been paid yet"))
    );
    let runs = |action: &str| {
        html.matches(&format!("formaction=\"/admin/orders/actions/{action}\""))
            .count()
    };
    assert_eq!((runs("refund"), runs("ship")), (1, 1));
    // What the user may not press at all isn't there.
    let html = page(&app, &clerk, "/admin/desk").await;
    assert!(!html.contains("Refund") && !html.contains("actions/ship"), "{html}");

    // The records of the buttons are read with one query, however many there are.
    let log = QueryLog::listen(&app).await;
    let (_, queries) = log.count(page(&app, &admin, "/admin/desk")).await;
    let read = queries.iter().filter(|sql| sql.contains("from `orders`"));
    // The page's own, its header's and its section's.
    assert_eq!(read.count(), 3, "{queries:?}");
    Ok(())
}

#[tokio::test]
async fn a_notices_button_is_for_the_record_as_the_action_left_it() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    let shipped = app
        .post("/admin/orders/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "2"), ("back", "/admin/desk")])
        .await;
    let html = app
        .get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "en")
        .with_cookies_from(&shipped)
        .await
        .text();
    let kept = html.split("class=\"nv-kept-notices\"").nth(1).expect("the notice");
    let kept = kept.split("nv-page-header").next().unwrap_or_default();
    let found = refused(kept);
    assert_eq!(found.len(), 1, "{kept}");
    assert!(found[0].contains("Nothing has been paid yet"), "{kept}");
    assert!(!kept.contains("actions/ship"), "{kept}");
    Ok(())
}

#[tokio::test]
async fn a_fields_action_says_why_not() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    let html = page(&app, &admin, "/admin/orders/1/edit").await;
    assert!(html.contains("/admin/orders/1/fields/reference/number"), "{html}");
    let html = page(&app, &admin, "/admin/orders/3/edit").await;
    assert!(!html.contains("/admin/orders/3/fields/reference/number"), "{html}");
    assert!(refused(&html).iter().any(|part| part.contains("It has its number")));
    app.post("/admin/orders/3/fields/reference/number")
        .acting_as(&admin)
        .form([("reference", "ORD-3")])
        .await
        .assert_forbidden()
        .assert_see("It has its number");
    Ok(())
}

#[tokio::test]
async fn what_is_refused_is_refused_however_it_is_sent() -> laravel::Result<()> {
    let (app, admin, clerk) = shop().await?;
    let send = async |user: &User, action: &str, key: &str, extra: &[(&str, &str)], script: bool| {
        let mut form = vec![("records[]", key)];
        form.extend_from_slice(extra);
        let request = app
            .post(format!("/admin/orders/actions/{action}"))
            .acting_as(user)
            .header("accept-language", "uk")
            .header("Referer", "http://localhost/admin/desk");
        let request = if script {
            request.header("HX-Request", "true")
        } else {
            request
        };
        request.form(form).await
    };
    // Its question is asked of nobody who can't answer it, and a yes changes nothing.
    for extra in [&[][..], &[("_confirmed", "1")]] {
        let answer = send(&admin, "refund", "1", extra, false).await;
        answer.assert_forbidden().assert_see("Ще нічого не сплачено");
        // The script shows the reason in its notice.
        let answer = send(&admin, "refund", "1", extra, true).await;
        answer.assert_forbidden();
        let said = answer.header("navis-refused").expect("the reason").to_owned();
        assert!(said.is_ascii(), "{said}");
        assert_eq!(serde_json::from_str::<String>(&said).unwrap(), "Ще нічого не сплачено");
    }
    let answer = send(&admin, "delete", "2", &[("_confirmed", "1")], false).await;
    answer.assert_forbidden().assert_see(PAID_HTML);
    app.assert_database_count("orders", 3).await;
    // From a button of a page, back on it with a notice.
    let answer = send(&admin, "refund", "1", &[("_button", "1")], false).await;
    answer.assert_redirect_to("/admin/desk");
    app.get("/admin/desk")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .with_cookies_from(&answer)
        .await
        .assert_see_in_order(&["nv-kept-notices", "Вам це не дозволено", "Ще нічого не сплачено"]);
    // Refused plainly, as before.
    let answer = send(&clerk, "refund", "1", &[], true).await;
    answer.assert_forbidden();
    assert!(answer.header("navis-refused").is_none());
    // The form of a record, opened and sent.
    app.get("/admin/orders/2/edit")
        .acting_as(&admin)
        .await
        .assert_forbidden()
        .assert_see(PAID_HTML);
    app.post("/admin/orders/2")
        .acting_as(&admin)
        .form([("reference", "ORD-5")])
        .await
        .assert_forbidden();
    app.assert_database_has("orders", serde_json::json!({ "id": 2, "reference": "ORD-2" }))
        .await;
    Ok(())
}

#[tokio::test]
async fn a_resources_own_allowed_says_why() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    products(&app, 3).await?;
    let html = page(&app, &admin, "/admin/products").await;
    assert!(
        refused(row(&html, "1"))
            .iter()
            .any(|part| part.contains("It is on sale"))
    );
    assert!(!row(&html, "3").contains("data-refused"));
    Ok(())
}

#[tokio::test]
async fn a_record_hidden_as_not_found_answers_as_one_that_isnt_there() -> laravel::Result<()> {
    let (app, admin, _) = shop().await?;
    products(&app, 1).await?;
    app.scope(async || Product::query().update().name("Secret").await.map(|_| ()))
        .await?;
    for key in ["1", "7"] {
        app.get(format!("/admin/products/{key}"))
            .acting_as(&admin)
            .await
            .assert_not_found();
    }
    Ok(())
}
