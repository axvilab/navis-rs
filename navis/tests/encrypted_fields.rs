//! Columns of the framework's `Encrypted`: a form shows the plain value and saves it as it was,
//! and no other screen shows it, neither plain nor as the text it is kept as.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::crypt::{Cipher, Encrypted, Encrypter};
use laravel::db::{self, values};
use laravel::model::{BelongsTo, create, model, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, Filled, Form, Operation, PageContext, RecordContext, Resource, Table, Values};
use support::{User, app, on_each_database};

const IBAN: &str = "DE89 3704 0044";
const PIN: &str = "4821-77";
/// What stands for an encrypted value outside a form.
const DOTS: &str = "••••••••";

/// Whose account it is: nothing but an encrypted column could name one.
#[model]
pub struct Holder {
    pub id: i64,
    #[serde(skip)]
    pub email: Encrypted<String>,
}

#[model]
pub struct Account {
    pub id: i64,
    pub title: String,
    #[serde(skip)]
    pub iban: Encrypted<String>,
    #[serde(skip)]
    pub pin: Option<Encrypted<String>>,
    /// Encrypted by the application itself, in a column of plain text.
    #[serde(skip)]
    pub by_hand: String,
    pub holder_id: Option<i64>,
    #[belongs_to]
    pub holder: BelongsTo<Option<Holder>>,
}

#[laravel::input(fills = Account)]
#[validate(anyone)]
pub struct StoreAccount {
    #[validate(required)]
    pub title: String,
    #[validate(required)]
    pub iban: String,
    pub pin: Option<String>,
    pub by_hand: String,
    pub holder_id: Option<i64>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Reissue {
    pub iban: String,
}

/// An admin changes accounts; a clerk looks at them and makes new ones.
fn allowed(user: &User, operation: &Operation<'_, Account>) -> bool {
    match operation {
        Operation::Update(_) | Operation::Delete(_) => user.is_admin,
        Operation::ViewAny | Operation::View(_) | Operation::Create => true,
    }
}

/// The table and the record's page as they come from the model and the form.
pub struct Accounts;

#[navis::resource(input = StoreAccount, relations(holder))]
impl Resource for Accounts {
    type Model = Account;

    fn form(form: Form<Account>) -> Form<Account> {
        form.step("Basics")
            .field(Account::title)
            .suffix_action(
                Action::new("Suggest").run_form(async |_: Option<Account>, _: Values<Account>| {
                    Ok(Filled::set(Account::title, "Suggested"))
                }),
            )
            .step("Bank")
            .field(Account::iban)
            .field(Account::holder)
    }

    fn actions(actions: Actions<Account>) -> Actions<Account> {
        actions.row(Action::replicate()).row(
            Action::new("Reissue")
                .permission(navis::Permission::Replicate)
                .run(async |_: RecordContext<User, Account>, _: Reissue| Ok(Done::default())),
        )
    }

    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Account>) -> bool {
        allowed(cx.user(), &operation)
    }
}

/// The same accounts, every column named.
pub struct NamedAccounts;

#[navis::resource(input = StoreAccount, relations(holder))]
impl Resource for NamedAccounts {
    type Model = Account;

    fn table(table: Table<Account>) -> Table<Account> {
        table
            .column(Account::title)
            .searchable()
            .column(Account::iban)
            .sortable()
            .copyable()
            .column(Account::pin)
            .column(Account::holder)
            .show(Holder::email)
            .copyable()
            .computed("iban_starts", |account: &Account| {
                account.iban.chars().take(4).collect::<String>() + "…"
            })
            .export_csv()
    }

    fn view(view: navis::RecordView<Account>) -> navis::RecordView<Account> {
        view.detail(Account::title).detail(Account::iban).detail(Account::pin)
    }
}

/// The same accounts, the record's page drawn as the form.
pub struct FormAccounts;

#[navis::resource(input = StoreAccount)]
impl Resource for FormAccounts {
    type Model = Account;

    fn view(view: navis::RecordView<Account>) -> navis::RecordView<Account> {
        view.style(navis::ViewStyle::DisabledForm)
    }
}

pub struct Holders;

#[navis::resource]
impl Resource for Holders {
    type Model = Holder;
}

/// The application, an account with a pin and one without, an admin and a clerk.
async fn bank(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            db::transaction(async |tx| {
                tx.schema()
                    .create("holders", |table| {
                        table.id();
                        table.text("email");
                    })
                    .await?;
                tx.schema()
                    .create("accounts", |table| {
                        table.id();
                        table.string("title");
                        table.text("iban");
                        table.text("pin").nullable();
                        table.text("by_hand");
                        table.big_integer("holder_id").nullable();
                    })
                    .await
            })
            .await?;
            create!(Holder {
                email: "casey@example.com"
            })
            .await?;
            create!(Account {
                title: "Savings",
                iban: IBAN,
                pin: PIN,
                by_hand: laravel::crypt::encrypt_string("by hand")?,
                holder_id: 1,
            })
            .await?;
            create!(Account {
                title: "Current",
                iban: IBAN,
                by_hand: "plain",
            })
            .await?;
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn account(app: &Application, id: i64) -> laravel::Result<Account> {
    app.scope(async || Account::find_or_fail(id).await).await
}

/// A column of the account as the database keeps it.
async fn kept(app: &Application, id: i64, column: &'static str) -> laravel::Result<Option<String>> {
    app.scope(async || {
        db::table("accounts")
            .filter(db::col("id").eq(id))
            .value::<Option<String>>(column)
            .await
            .map(Option::flatten)
    })
    .await
}

/// The value of the form's field `name`, as a browser sends it back.
fn shown(page: &TestResponse, name: &str) -> String {
    let text = page.text();
    let at = text
        .find(&format!("id=\"nv-field-{name}\""))
        .unwrap_or_else(|| panic!("the form has no field `{name}`"));
    let start = text[..at].rfind('<').unwrap();
    let tag = &text[start..start + text[start..].find('>').unwrap()];
    let Some((_, value)) = tag.split_once(" value=\"") else {
        return String::new();
    };
    value.split('"').next().unwrap().replace("&#x2f;", "/")
}

/// What the form sends when nobody changes anything.
fn unchanged(page: &TestResponse) -> Vec<(&'static str, String)> {
    let mut sent: Vec<_> = ["title", "iban", "pin", "by_hand"]
        .into_iter()
        .map(|name| (name, shown(page, name)))
        .collect();
    sent.push(("holder_id", "1".to_owned()));
    sent
}

/// `sent` with another value for `name`.
fn with(mut sent: Vec<(&'static str, String)>, name: &str, value: &str) -> Vec<(&'static str, String)> {
    for (field, kept) in &mut sent {
        if *field == name {
            *kept = value.to_owned();
        }
    }
    sent
}

/// None of the account's encrypted values is on the page, plain or as they are kept.
async fn shows_none(app: &Application, page: &TestResponse) -> laravel::Result<()> {
    let text = page.text();
    for plain in [IBAN, PIN, "casey@example.com"] {
        assert!(!text.contains(plain), "the page shows `{plain}`");
    }
    for column in ["iban", "pin"] {
        let payload = kept(app, 1, column).await?.unwrap();
        assert!(
            !text.contains(&payload[..40]),
            "the page shows `{column}` as it is kept"
        );
    }
    Ok(())
}

async fn an_unchanged_save_keeps_the_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    for id in [1, 2] {
        let before = account(&app, id).await?;
        let payload = kept(&app, id, "iban").await?;
        let form = format!("/admin/accounts/{id}/edit");
        let page = app.get(&form).acting_as(&admin).await;
        page.assert_ok();
        assert_eq!(shown(&page, "iban"), IBAN);
        assert_eq!(shown(&page, "pin"), before.pin.as_deref().cloned().unwrap_or_default());
        app.post(format!("/admin/accounts/{id}"))
            .acting_as(&admin)
            .form(unchanged(&page))
            .await
            .assert_redirect_to("/admin/accounts");
        let after = account(&app, id).await?;
        assert_eq!(*after.iban, IBAN);
        assert_eq!(after.pin, before.pin);
        assert_eq!(
            after.by_hand, before.by_hand,
            "what the application encrypts stays its own"
        );
        assert_eq!(kept(&app, id, "iban").await?, payload, "nothing was written");
    }
    Ok(())
}

async fn a_changed_value_is_encrypted_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    let page = app.get("/admin/accounts/1/edit").acting_as(&admin).await;
    app.post("/admin/accounts/1")
        .acting_as(&admin)
        .form(with(with(unchanged(&page), "iban", "FR76 3000"), "pin", ""))
        .await
        .assert_redirect_to("/admin/accounts");
    let after = account(&app, 1).await?;
    assert_eq!(*after.iban, "FR76 3000");
    assert_eq!(after.pin, None);
    // Set where there was none.
    let page = app.get("/admin/accounts/2/edit").acting_as(&admin).await;
    app.post("/admin/accounts/2")
        .acting_as(&admin)
        .form(with(unchanged(&page), "pin", "1111"))
        .await
        .assert_redirect_to("/admin/accounts");
    assert_eq!(account(&app, 2).await?.pin.as_deref().map(String::as_str), Some("1111"));
    Ok(())
}

async fn a_form_sent_back_keeps_the_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    let page = app.get("/admin/accounts/1/edit").acting_as(&admin).await;
    let wrong = with(with(unchanged(&page), "title", ""), "pin", "9999");
    // With the script: the form in place, with what was sent.
    let again = app
        .post("/admin/accounts/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form(wrong.clone())
        .await;
    again.assert_unprocessable();
    assert_eq!(shown(&again, "iban"), IBAN);
    assert_eq!(shown(&again, "pin"), "9999");
    // Without it: through the session, which keeps what was typed and not the stored value.
    let sent = app
        .post("/admin/accounts/1")
        .acting_as(&admin)
        .from("/admin/accounts/1/edit")
        .form(wrong)
        .await;
    sent.assert_redirect_back_with_errors(&["title"])
        .assert_session_has_input("pin", "9999")
        .assert_session_missing_input("iban");
    let again = app
        .get("/admin/accounts/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    assert_eq!(shown(&again, "iban"), IBAN);
    assert_eq!(shown(&again, "pin"), "9999");
    app.post("/admin/accounts/1")
        .acting_as(&admin)
        .form(with(unchanged(&again), "title", "Savings"))
        .await
        .assert_redirect_to("/admin/accounts");
    let after = account(&app, 1).await?;
    assert_eq!(*after.iban, IBAN);
    assert_eq!(after.pin.as_deref().map(String::as_str), Some("9999"));
    Ok(())
}

async fn a_fields_action_and_the_next_step_keep_the_value(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    let page = app.get("/admin/accounts/1/edit").acting_as(&admin).await;
    let suggest = "/admin/accounts/1/fields/title/suggest";
    let again = app
        .post(suggest)
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form(unchanged(&page))
        .await;
    again.assert_ok();
    assert_eq!(shown(&again, "title"), "Suggested");
    assert_eq!(shown(&again, "iban"), IBAN);
    // Without the script the form comes back through the session.
    let sent = app.post(suggest).acting_as(&admin).form(unchanged(&page)).await;
    sent.assert_redirect_to("/admin/accounts/1/edit")
        .assert_session_has_input("title", "Suggested")
        .assert_session_missing_input("iban");
    let again = app
        .get("/admin/accounts/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    assert_eq!(shown(&again, "iban"), IBAN);
    // "Next" in a copy's form.
    let copy = app.get("/admin/accounts/create?replicate=1").acting_as(&admin).await;
    app.post("/admin/accounts")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .header("precognition", "true")
        .header("precognition-validate-only", "title,iban")
        .form(unchanged(&copy))
        .await
        .assert_no_content();
    assert_eq!(*account(&app, 1).await?.iban, IBAN, "nothing is saved");
    Ok(())
}

async fn choosing_a_record_keeps_no_secret_in_the_session(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    let page = app.get("/admin/accounts/1/edit").acting_as(&admin).await;
    let sent = app
        .post("/admin/accounts/1/fields/holder_id/pick")
        .acting_as(&admin)
        .form(with(unchanged(&page), "pin", "9999"))
        .await;
    let draft = sent.session("navis.draft").unwrap();
    assert_eq!(draft["input"]["title"], "Savings");
    assert!(draft["input"].get("iban").is_none() && draft["input"].get("pin").is_none());
    let again = app
        .get("/admin/accounts/1/edit?_picked%5Bholder_id%5D=1")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    assert_eq!(shown(&again, "iban"), IBAN);
    Ok(())
}

async fn a_copy_takes_the_value_of_a_record_the_user_may_change(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = bank(connection).await?;
    let copy = app.get("/admin/accounts/create?replicate=1").acting_as(&admin).await;
    copy.assert_ok();
    assert_eq!(shown(&copy, "iban"), IBAN);
    app.post("/admin/accounts")
        .acting_as(&admin)
        .form(unchanged(&copy))
        .await
        .assert_redirect_to("/admin/accounts");
    let copied = account(&app, 3).await?;
    assert_eq!(*copied.iban, IBAN);
    assert_eq!(copied.pin.as_deref().map(String::as_str), Some(PIN));
    // A clerk may copy an account but not change it, so its secrets start empty.
    let copy = app.get("/admin/accounts/create?replicate=1").acting_as(&clerk).await;
    copy.assert_ok().assert_see("value=\"Savings\"");
    assert_eq!(shown(&copy, "iban"), "");
    shows_none(&app, &copy).await?;
    Ok(())
}

async fn a_row_actions_form_takes_the_value_as_the_form_does(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = bank(connection).await?;
    let ask = async |user: &User| {
        app.post("/admin/accounts/actions/reissue")
            .acting_as(user)
            .form([("records[]", "1")])
            .await
    };
    let page = ask(&admin).await;
    page.assert_ok();
    assert_eq!(shown(&page, "iban"), IBAN);
    let page = ask(&clerk).await;
    page.assert_ok();
    assert_eq!(shown(&page, "iban"), "");
    shows_none(&app, &page).await
}

async fn other_screens_show_neither_the_value_nor_its_ciphertext(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    // Made from the model, the table has no such column.
    let page = app.get("/admin/accounts").acting_as(&admin).await;
    page.assert_ok().assert_see("Savings").assert_dont_see(DOTS);
    shows_none(&app, &page).await?;
    // Named, it says only whether there is a value; what the application works out is its own.
    let page = app.get("/admin/named-accounts").acting_as(&admin).await;
    page.assert_ok()
        .assert_see(DOTS)
        .assert_see("DE89…")
        .assert_dont_see(&format!("data-copy=\"{DOTS}\""));
    shows_none(&app, &page).await?;
    let page = app.get("/admin/named-accounts?sort=iban").acting_as(&admin).await;
    page.assert_ok();
    shows_none(&app, &page).await?;
    let file = app.get("/admin/named-accounts/export").acting_as(&admin).await;
    file.assert_ok();
    shows_none(&app, &file).await?;
    let text = file.text();
    assert!(text.contains(&format!("Savings,{DOTS},{DOTS},{DOTS},DE89…")), "{text}");
    assert!(text.contains(&format!("Current,{DOTS},,,DE89…")), "{text}");
    // A record's page, from the form, as named and as the form itself.
    for path in ["/admin/accounts/1", "/admin/named-accounts/1", "/admin/form-accounts/1"] {
        let page = app.get(path).acting_as(&admin).await;
        page.assert_ok().assert_see("Savings").assert_see(DOTS);
        shows_none(&app, &page).await?;
    }
    // Nor does it name a record: in a list, on its page, in a picker, in the search.
    for path in ["/admin/holders", "/admin/holders/1", "/admin/accounts/1/edit"] {
        let page = app.get(path).acting_as(&admin).await;
        page.assert_ok().assert_see("#1");
        let payload = app
            .scope(async || db::table("holders").value::<String>("email").await)
            .await?
            .unwrap();
        assert!(
            !page.text().contains(&payload[..40]),
            "{path} names a record by its ciphertext"
        );
        page.assert_dont_see("casey@example.com");
    }
    // The search finds nothing by the ciphertext.
    for path in ["/admin/accounts?search=eyJ", "/admin/named-accounts?search=eyJ"] {
        app.get(path)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see("Savings");
    }
    Ok(())
}

/// As the changelog says it: what a form encrypted twice is a text that decrypts again.
async fn a_value_encrypted_twice_is_found_and_put_right(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, _) = bank(connection).await?;
    app.scope(async || {
        let mut account = Account::find_or_fail(1_i64).await?;
        for _ in 0..2 {
            let payload = laravel::crypt::encrypt_string(&account.iban)?;
            update!(account { iban: payload }).await?;
        }
        assert_ne!(*account.iban, IBAN);
        while let Ok(inner) = laravel::crypt::decrypt_string(&account.iban) {
            update!(account { iban: inner }).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    assert_eq!(*account(&app, 1).await?.iban, IBAN);
    Ok(())
}

/// A value kept under a key the application no longer has: the framework doesn't read such a
/// record, so there is no form to lose the value with.
async fn a_value_no_key_decrypts_is_neither_shown_nor_lost(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = bank(connection).await?;
    let lost = Encrypter::new(Encrypter::generate_key(Cipher::Aes256Cbc), Cipher::Aes256Cbc)?.encrypt_string(IBAN)?;
    app.scope(async || {
        db::table("accounts")
            .filter(db::col("id").eq(1))
            .update(values! { iban: lost.clone() })
            .await
    })
    .await?;
    let page = app.get("/admin/accounts/1/edit").acting_as(&admin).await;
    page.assert_server_error();
    assert!(!page.text().contains(&lost[..40]));
    app.post("/admin/accounts/1")
        .acting_as(&admin)
        .form([("title", "Savings"), ("iban", &lost), ("by_hand", "")])
        .await
        .assert_server_error();
    assert_eq!(kept(&app, 1, "iban").await?, Some(lost));
    // The other records open as before.
    app.get("/admin/accounts/2/edit").acting_as(&admin).await.assert_ok();
    Ok(())
}

on_each_database! {
    an_unchanged_save_keeps_the_value => "navis_encrypted_1",
    a_changed_value_is_encrypted_once => "navis_encrypted_2",
    a_form_sent_back_keeps_the_value => "navis_encrypted_3",
    a_fields_action_and_the_next_step_keep_the_value => "navis_encrypted_4",
    choosing_a_record_keeps_no_secret_in_the_session => "navis_encrypted_5",
    a_copy_takes_the_value_of_a_record_the_user_may_change => "navis_encrypted_6",
    a_row_actions_form_takes_the_value_as_the_form_does => "navis_encrypted_7",
    other_screens_show_neither_the_value_nor_its_ciphertext => "navis_encrypted_8",
    a_value_no_key_decrypts_is_neither_shown_nor_lost => "navis_encrypted_9",
    a_value_encrypted_twice_is_found_and_put_right => "navis_encrypted_10",
}
