//! Fields shown only while another field holds some value: the server reads the condition from
//! what was sent, and a value sent for a hidden field anyway is never written.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::model::{create, model};
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::{Action, Actions, Complete, Currency, Done, Form, PageContext, RecordContext, Resource};
use serde::Serialize;
use serde_json::json;
use support::{User, app, on_each_database};

#[model]
pub struct Refund {
    pub id: i64,
    pub status: String,
    pub is_partial: bool,
    pub amount_cents: Option<i64>,
    pub reason: Option<String>,
    pub details: Option<String>,
    pub tags: Json<Vec<String>>,
    pub receipt: Option<String>,
}

#[laravel::input(fills = Refund)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct RefundInput {
    #[validate(one_of("open", "refused"))]
    pub status: Sometimes<String>,
    pub is_partial: bool,
    /// Written empty while hidden.
    #[validate(required_if_accepted(is_partial))]
    pub amount_cents: Option<i64>,
    /// Kept as the record has it while hidden.
    #[validate(required_if(status, "refused"))]
    pub reason: Sometimes<Option<String>>,
    pub details: Sometimes<Option<String>>,
    #[fill(skip)]
    pub tags: Vec<String>,
    #[fill(skip)]
    pub receipt: Option<UploadedFile>,
}

/// A refused refund has a reason, and a reason "other" has details.
fn fields(form: Form<Refund>) -> Form<Refund, impl Complete> {
    form.field(Refund::amount_cents)
        .money_minor(Currency::USD)
        .visible_when(Refund::is_partial, true)
        .field(Refund::reason)
        .visible_when(Refund::status, "refused".to_owned())
        .field(Refund::details)
        .visible_when(Refund::reason, Some("other".to_owned()))
        .field(Refund::tags)
        .visible_when(Refund::is_partial, true)
        .field(RefundInput::receipt)
        .visible_when(Refund::is_partial, true)
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Close {
    pub notify: bool,
    #[validate(required_if_accepted(notify))]
    pub message: Option<String>,
}

pub struct Refunds;

#[navis::resource(input = RefundInput, json(tags), files(receipt))]
impl Resource for Refunds {
    type Model = Refund;

    fn form(form: Form<Refund>) -> Form<Refund> {
        fields(form)
    }

    fn actions(actions: Actions<Refund>) -> Actions<Refund> {
        actions.row(
            Action::new("Close")
                .run(async |cx: RecordContext<User, Refund>, close: Close| {
                    cx.into_record().update().details(close.message).await?;
                    Ok(Done::notice("Closed"))
                })
                .form(|form| {
                    form.field(Close::notify)
                        .field(Close::message)
                        .visible_when(Close::notify, true)
                }),
        )
    }
}

/// The same refunds, whose status the form shows and never sends; a new one starts refused.
pub struct FrozenRefunds;

#[navis::resource(input = RefundInput, json(tags), files(receipt))]
impl Resource for FrozenRefunds {
    type Model = Refund;
    const SLUG: Option<&'static str> = Some("frozen-refunds");

    fn form(form: Form<Refund>) -> Form<Refund> {
        fields(form).field(Refund::status).disabled()
    }

    async fn create(_cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(json!({ "status": "refused" }))
    }

    async fn store(
        _cx: PageContext<User>,
        _input: &RefundInput,
        create: laravel::model::CreateBuilder<Refund>,
    ) -> navis::Result<Refund> {
        create.set(Refund::status, "refused").await
    }
}

/// The application with a refused refund (1), its reason "late".
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("refunds", |table| {
                    table.id();
                    table.string("status");
                    table.boolean("is_partial");
                    table.big_integer("amount_cents").nullable();
                    table.string("reason").nullable();
                    table.string("details").nullable();
                    table.json("tags");
                    table.string("receipt").nullable();
                })
                .await
        })
        .await?;
        create!(Refund {
            status: "refused",
            is_partial: false,
            amount_cents: None,
            reason: Some("late".to_owned()),
            details: None,
            tags: Json(Vec::new()),
            receipt: Some("refunds/old.pdf".to_owned()),
        })
        .await
    })
    .await?;
    Ok((app, admin))
}

async fn refund(app: &Application, id: i64) -> laravel::Result<Refund> {
    Ok(app.scope(async || Refund::find(id).await).await?.expect("the refund"))
}

async fn a_value_sent_for_a_hidden_field_is_not_written(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    // Open and not partial: no amount, reason, details, tags or receipt. The amount isn't even
    // one, which a hidden field says nothing about.
    app.post("/admin/refunds/1")
        .acting_as(&admin)
        .form([
            ("status", "open"),
            ("is_partial", "0"),
            ("amount_cents", "lots"),
            ("reason", "other"),
            ("details", "forged"),
            ("tags[]", "forged"),
            ("_remove[]", "receipt"),
        ])
        .attach("receipt", Attachment::fake("new.pdf", 1))
        .await
        .assert_redirect_to("/admin/refunds");
    let saved = refund(&app, 1).await?;
    assert_eq!(saved.status, "open");
    assert_eq!(saved.amount_cents, None);
    // Left out, a `Sometimes` keeps what the record has.
    assert_eq!(saved.reason.as_deref(), Some("late"));
    assert_eq!(saved.details, None);
    assert!(saved.tags.0.is_empty());
    assert_eq!(saved.receipt.as_deref(), Some("refunds/old.pdf"));

    // A new record, the same.
    app.post("/admin/refunds")
        .acting_as(&admin)
        .form([
            ("status", "open"),
            ("is_partial", "0"),
            ("amount_cents", "5"),
            ("reason", "other"),
            ("tags[]", "forged"),
        ])
        .attach("receipt", Attachment::fake("new.pdf", 1))
        .await
        .assert_redirect_to("/admin/refunds");
    let created = refund(&app, 2).await?;
    assert_eq!((created.amount_cents, created.reason), (None, None));
    assert!(created.tags.0.is_empty());
    assert_eq!(created.receipt, None);
    let stored = app.scope(async || disk.directory_exists("refunds").await).await?;
    assert!(!stored, "a file sent for a hidden field is stored");
    Ok(())
}

async fn a_shown_field_is_written_and_its_rules_hold(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    let _disk = app.scope(async || storage::fake("public")).await?;
    app.post("/admin/refunds/1")
        .acting_as(&admin)
        .from("/admin/refunds/1/edit")
        .form([("status", "refused"), ("is_partial", "1"), ("reason", "")])
        .await
        .assert_redirect_back_with_errors(&["amount_cents", "reason"]);
    // The box to tick sends its "0" first; a client may write it another way.
    for flag in ["1", "true", "on"] {
        app.post("/admin/refunds/1")
            .acting_as(&admin)
            .form([
                ("status", "refused"),
                ("is_partial", "0"),
                ("is_partial", flag),
                ("amount_cents", "12.50"),
                ("reason", "other"),
                ("details", "Lost at sea"),
                ("tags[]", "sea"),
            ])
            .await
            .assert_redirect_to("/admin/refunds");
        let saved = refund(&app, 1).await?;
        assert_eq!(saved.amount_cents, Some(1250), "{flag}");
        assert_eq!(saved.reason.as_deref(), Some("other"));
        assert_eq!(saved.details.as_deref(), Some("Lost at sea"));
        assert_eq!(saved.tags.0, ["sea"]);
    }
    Ok(())
}

async fn a_field_waiting_for_a_hidden_one_is_hidden_too(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    app.post("/admin/refunds/1")
        .acting_as(&admin)
        .form([
            ("status", "open"),
            ("is_partial", "0"),
            ("reason", "other"),
            ("details", "forged"),
        ])
        .await
        .assert_redirect_to("/admin/refunds");
    assert_eq!(refund(&app, 1).await?.details, None);
    Ok(())
}

/// Whether the page shows the field `name`.
fn shows(html: &str, name: &str) -> bool {
    let at = html.find(&format!("id=\"nv-field-{name}\"")).expect("the field");
    let item = html[..at].rfind("<div class=\"nv-form-item\"").expect("its place");
    let tag = &html[item..item + html[item..].find('>').expect("the tag's end")];
    !tag.ends_with(" hidden")
}

/// The page draws a chain of conditions as the server reads it: a field whose own condition
/// holds, but whose other field is hidden, is hidden too.
async fn a_chain_is_drawn_as_the_server_reads_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    let page = async |url: &'static str| app.get(url).acting_as(&admin).await.assert_ok().text();
    app.scope(async || {
        Refund::find(1)
            .await?
            .expect("the refund")
            .update()
            .status("open")
            .reason("other".to_owned())
            .await
    })
    .await?;
    let html = page("/admin/refunds/1/edit").await;
    assert!(!shows(&html, "reason"));
    assert!(!shows(&html, "details"));
    // Nor does the record's page show them.
    let html = page("/admin/refunds/1").await;
    assert!(!html.contains("Reason") && !html.contains("Details"), "{html}");
    // The status is only shown there, and decides the same.
    let html = page("/admin/frozen-refunds/1/edit").await;
    assert!(!shows(&html, "reason") && !shows(&html, "details"));

    app.scope(async || {
        Refund::find(1)
            .await?
            .expect("the refund")
            .update()
            .status("refused")
            .await
    })
    .await?;
    let html = page("/admin/refunds/1/edit").await;
    assert!(shows(&html, "reason") && shows(&html, "details"));

    // Sent back with what is wrong, the form shows what the server read in it.
    for (status, shown) in [("open", false), ("refused", true)] {
        let html = app
            .post("/admin/refunds/1")
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-dialog-form")
            .form([
                ("status", status),
                ("is_partial", "1"),
                ("reason", "other"),
                ("details", ""),
            ])
            .await
            .assert_unprocessable()
            .text();
        assert_eq!(
            (shows(&html, "reason"), shows(&html, "details")),
            (shown, shown),
            "{status}"
        );
    }
    Ok(())
}

async fn a_field_not_sent_holds_what_the_record_has(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    // The status isn't sent, so the record stays refused, and its reason shows.
    app.post("/admin/refunds/1")
        .acting_as(&admin)
        .form([("is_partial", "0"), ("reason", "damaged")])
        .await
        .assert_redirect_to("/admin/refunds");
    assert_eq!(refund(&app, 1).await?.reason.as_deref(), Some("damaged"));

    // Shown and never sent: the record's value decides, whatever is sent for it.
    app.post("/admin/frozen-refunds/1")
        .acting_as(&admin)
        .form([("status", "open"), ("is_partial", "0"), ("reason", "broken")])
        .await
        .assert_redirect_to("/admin/frozen-refunds");
    assert_eq!(refund(&app, 1).await?.reason.as_deref(), Some("broken"));

    // In the form for a new record, what the form starts with.
    app.post("/admin/frozen-refunds")
        .acting_as(&admin)
        .form([("is_partial", "0"), ("reason", "wet"), ("details", "forged")])
        .await
        .assert_redirect_to("/admin/frozen-refunds");
    let created = refund(&app, 2).await?;
    assert_eq!((created.reason.as_deref(), created.details), (Some("wet"), None));
    Ok(())
}

async fn a_step_and_an_action_read_the_condition_too(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = shop(connection).await?;
    // A step's "Next" says nothing of a hidden field, and checks a shown one.
    let next = |status: &'static str, partial: &'static str| {
        app.post("/admin/refunds")
            .acting_as(&admin)
            .header("precognition", "true")
            .header("precognition-validate-only", "status,is_partial,amount_cents,reason")
            .header("hx-request", "true")
            .header("hx-target", "nv-page-form")
            .form([
                ("status", status),
                ("is_partial", partial),
                ("amount_cents", "lots"),
                ("reason", ""),
            ])
    };
    next("open", "0").await.assert_no_content();
    next("open", "1").await.assert_unprocessable();
    next("refused", "0").await.assert_unprocessable();

    let close = |notify: &'static str| {
        app.post("/admin/refunds/actions/close").acting_as(&admin).form([
            ("records[]", "1"),
            ("_run", "1"),
            ("notify", notify),
            ("message", "Sorry"),
        ])
    };
    close("0").await.assert_redirect();
    assert_eq!(refund(&app, 1).await?.details, None);
    close("1").await.assert_redirect();
    assert_eq!(refund(&app, 1).await?.details.as_deref(), Some("Sorry"));
    Ok(())
}

on_each_database! {
    a_value_sent_for_a_hidden_field_is_not_written => "navis_visible_when_hidden",
    a_shown_field_is_written_and_its_rules_hold => "navis_visible_when_shown",
    a_field_waiting_for_a_hidden_one_is_hidden_too => "navis_visible_when_chain",
    a_chain_is_drawn_as_the_server_reads_it => "navis_visible_when_drawn",
    a_field_not_sent_holds_what_the_record_has => "navis_visible_when_not_sent",
    a_step_and_an_action_read_the_condition_too => "navis_visible_when_step",
}
