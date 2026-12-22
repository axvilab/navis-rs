//! The framework's translations and the panel's: what is wrong with a form is said in the panel's
//! language, and the application's own templates and `lang` directory work as without a panel.

mod support;

use std::path::PathBuf;

use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::validation::{Field, RuleError, ValidationRule};
use laravel::view::{View, view};
use navis::{Form, Language, Resource};
use serde_json::Value;
use support::{Order, app_configured, app_extended, sqlite};

/// The root of an application with a template and Ukrainian texts of its own.
fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("navis-{name}-{}", std::process::id()));
    for (path, contents) in [
        (
            "resources/views/shop.html",
            r#"<p>{{ __("Save") }}</p><p>{{ __("Hello, :name!", name="Olha") }}</p><p>{{ trans_choice(3, ":count comment", ":count comments") }}</p>"#,
        ),
        (
            "lang/uk.json",
            r#"{
                "Save": "Записати",
                "Hello, :name!": "Вітаємо, :name!",
                ":count comments": { "one": ":count коментар", "few": ":count коментарі", "other": ":count коментарів" }
            }"#,
        ),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    root
}

async fn shop() -> View {
    view("shop", ())
}

#[tokio::test]
async fn the_application_s_templates_translate_as_the_framework_does() -> laravel::Result<()> {
    let root = root("app-templates");
    for (locale, expected) in [
        ("en", "<p>Save</p><p>Hello, Olha!</p><p>3 comments</p>"),
        ("uk", "<p>Записати</p><p>Вітаємо, Olha!</p><p>3 коментарі</p>"),
    ] {
        let views = root.clone();
        let (app, ..) = app_extended(
            sqlite(),
            |panel| panel,
            |route| {
                route.get("/shop", shop);
            },
            move |config| {
                config.app.base_path = views;
                config.app.locale = locale.into();
            },
            |_| {},
            |builder| builder,
        )
        .await?;
        app.get("/shop").await.assert_ok().assert_see(expected);
        // The panel's own templates still count its way.
        app.get("/admin/login").await.assert_ok();
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// An order's reference is asked for once it is paid.
#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[serde(default)]
    #[validate(required_if_accepted(is_paid), max_length(5), Reserved)]
    pub reference: String,
    pub is_paid: bool,
}

/// A rule of the application's own, with its message in English.
struct Reserved;

impl ValidationRule for Reserved {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field.value.and_then(|value| value.as_str()) == Some("TAKEN") {
            return Err(field.reject("This reference is reserved."));
        }
        Ok(())
    }
}

pub struct Orders;

#[navis::resource(input = StoreOrder)]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::reference)
            .label("Number")
            .field(Order::is_paid)
            .label("Paid")
    }
}

/// An application at `root` whose own language is English.
async fn app_at(root: PathBuf) -> laravel::Result<(laravel::Application, support::User)> {
    let (app, admin, _) = app_configured(
        sqlite(),
        |panel| panel,
        |_| {},
        move |config| {
            config.app.base_path = root;
        },
    )
    .await?;
    Ok((app, admin))
}

fn sent(app: &laravel::Application, admin: &support::User, reference: &str) -> TestRequest {
    app.post("/admin/orders")
        .acting_as(admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form([("reference", reference), ("is_paid", "1")])
}

/// Rules about two fields name both by their labels, in every built-in language.
#[tokio::test]
async fn what_is_wrong_is_said_in_the_panel_s_language() -> laravel::Result<()> {
    let (app, admin) = app_at("/nowhere".into()).await?;
    for (language, expected) in [
        ("en", "The Number field is required when Paid is accepted."),
        ("uk", "Поле «Number» обов’язкове, коли прийнято «Paid»."),
        ("de", "Das Feld „Number“ ist erforderlich, wenn „Paid“ akzeptiert ist."),
        ("es", "El campo “Number” es obligatorio cuando “Paid” está aceptado."),
        (
            "fr",
            "Le champ « Number » est obligatoire lorsque « Paid » est accepté.",
        ),
        ("it", "Il campo “Number” è obbligatorio quando “Paid” è accettato."),
        ("ja", "「Paid」が承認されている場合、「Number」は必須です。"),
        ("nl", "Het veld ‘Number’ is verplicht wanneer ‘Paid’ geaccepteerd is."),
        ("pl", "Pole „Number” jest wymagane, gdy „Paid” jest zaakceptowane."),
        ("pt-BR", "O campo “Number” é obrigatório quando “Paid” for aceito."),
        ("tr", "“Paid” kabul edildiğinde “Number” alanı zorunludur."),
        ("zh-CN", "当“Paid”被接受时，“Number”为必填项。"),
    ] {
        sent(&app, &admin, "")
            .header("accept-language", language)
            .await
            .assert_unprocessable()
            .assert_see(expected);
    }

    // The language picked in the menu, not the browser's.
    let picked = app
        .post("/admin/language")
        .acting_as(&admin)
        .form([("lang", "uk")])
        .await;
    sent(&app, &admin, "far too long")
        .with_cookies_from(&picked)
        .header("accept-language", "de")
        .await
        .assert_unprocessable()
        .assert_see("Поле «Number» має містити не більше 5 символів.");
    Ok(())
}

/// The application's `lang` directory words the framework's messages and its own rules' its way.
#[tokio::test]
async fn the_application_s_words_win() -> laravel::Result<()> {
    let root = std::env::temp_dir().join(format!("navis-own-words-{}", std::process::id()));
    std::fs::create_dir_all(root.join("lang"))?;
    std::fs::write(
        root.join("lang/uk.json"),
        r#"{
            "The :attribute field must not be greater than :max characters.": "Задовго (:attribute): до :max знаків.",
            "This reference is reserved.": "Цей номер зайнято."
        }"#,
    )?;
    let (app, admin) = app_at(root.clone()).await?;
    let answer = |reference| sent(&app, &admin, reference).header("accept-language", "uk");
    answer("far too long")
        .await
        .assert_see("Задовго (Number): до 5 знаків.");
    answer("TAKEN").await.assert_see("Цей номер зайнято.");
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Each built-in language has every message the framework translates, with the forms it counts by.
#[tokio::test]
async fn every_message_of_the_framework_is_translated() -> laravel::Result<()> {
    let root = std::env::temp_dir().join(format!("navis-published-{}", std::process::id()));
    let (app, _) = app_at(root.clone()).await?;
    let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lang/framework");
    let read = |path: PathBuf| -> laravel::Result<serde_json::Map<String, Value>> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    };
    for language in Language::built_in().filter(|language| *language != Language::En) {
        let file = format!("{}.json", language.code());
        app.command(&format!("lang:publish {}", language.code()))
            .await
            .assert_successful();
        let (published, translated) = (read(root.join("lang").join(&file))?, read(own.join(&file))?);
        assert_eq!(
            published.keys().collect::<Vec<_>>(),
            translated.keys().collect::<Vec<_>>(),
            "{file}"
        );
        for (english, value) in &translated {
            let empty = |text: &Value| text.as_str().is_none_or(|text| text.trim().is_empty());
            match value {
                Value::Object(forms) => assert!(!forms.values().any(empty), "{file}: {english}"),
                text => assert!(!empty(text), "{file}: {english}"),
            }
        }
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}
