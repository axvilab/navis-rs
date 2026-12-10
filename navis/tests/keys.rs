//! Records whose keys are text, with anything in them: each stays one part of an address.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Action, Actions, Done, RecordContext, Resource};
use support::{User, app, on_each_database};

#[model]
pub struct Coupon {
    #[key]
    pub code: String,
    pub label: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[laravel::input(fills = Coupon)]
#[validate(anyone)]
pub struct StoreCoupon {
    #[validate(required)]
    pub label: String,
}

pub struct Coupons;

#[navis::resource(input = StoreCoupon)]
impl Resource for Coupons {
    type Model = Coupon;

    fn actions(actions: Actions<Coupon>) -> Actions<Coupon> {
        actions.row(Action::new("Shout").run(async |cx: RecordContext<User, Coupon>| {
            let mut coupon = cx.record().clone();
            let label = coupon.label.to_uppercase();
            coupon.update().label(label).await?;
            Ok(Done::notice("Shouted"))
        }))
    }
}

/// The keys that would break an address written as it is.
const KEYS: [(&str, &str); 7] = [
    ("a/b", "a%2Fb"),
    ("what?", "what%3F"),
    ("#1", "%231"),
    ("100%", "100%25"),
    ("two words", "two%20words"),
    ("columns", "columns"),
    ("..", "%2E%2E"),
];

async fn coupons(connection: ConnectionConfig) -> laravel::Result<(Application, support::User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("coupons", |table| {
                    table.string("code").primary();
                    table.string("label");
                    table.timestamps();
                })
                .await
        })
        .await?;
        for (key, _) in KEYS {
            create!(Coupon {
                code: key,
                label: format!("Coupon {key}")
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

async fn a_text_key_stays_one_part_of_the_address(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = coupons(connection).await?;
    let list = app.get("/admin/coupons").acting_as(&admin).await;
    list.assert_ok();
    for (key, encoded) in KEYS {
        // The table links to the record's form with the key encoded.
        list.assert_see(&format!("href=\"/admin/coupons/{encoded}/edit\""));
        // Its form opens, and is sent back to the record's own address.
        app.get(format!("/admin/coupons/{encoded}/edit"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see(&format!("action=\"/admin/coupons/{encoded}\""))
            .assert_see(&format!("value=\"Coupon {key}\""));
        // Saving it changes that record, even one named like a page of the table.
        app.post(format!("/admin/coupons/{encoded}"))
            .acting_as(&admin)
            .form([("label", format!("Saved {key}"))])
            .await
            .assert_redirect_to("/admin/coupons");
        app.assert_database_has(
            "coupons",
            serde_json::json!({ "code": key, "label": format!("Saved {key}") }),
        )
        .await;
        // An action finds it by the key it sends as it is.
        app.post("/admin/coupons/actions/shout")
            .acting_as(&admin)
            .form([("records[]", key)])
            .await
            .assert_redirect_to("/admin/coupons");
        app.assert_database_has(
            "coupons",
            serde_json::json!({ "code": key, "label": format!("SAVED {}", key.to_uppercase()) }),
        )
        .await;
    }
    Ok(())
}

on_each_database! {
    a_text_key_stays_one_part_of_the_address => "navis_keys_1",
}
