//! A field's choices laid out on the form, `.radio()`, `.buttons()` and `.checkboxes()`, a text
//! field's `.suggestions(..)` and the field the cursor starts in, `.autofocus()`.

mod support;

use laravel::db::Json;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::kind::{Control, FieldContext, FieldKind};
use navis::{
    Action, Actions, Columns, Done, Filled, Form, InputForm, Language, Page, PageContext, RecordContext, Resource,
    Values,
};
use support::{User, app_with, sqlite};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rig {
    Sloop,
    Ketch,
    Yawl,
}

/// More values than a list ticks in boxes on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Sail {
    Main,
    Genoa,
    Jib,
    Spinnaker,
    Gennaker,
    Staysail,
    Trysail,
    StormJib,
}

#[model]
pub struct Boat {
    pub id: i64,
    pub name: String,
    pub harbour: String,
    pub rig: Rig,
    pub spare_rig: Option<Rig>,
    pub berths: i64,
    pub sails: Json<Vec<Sail>>,
    pub notes: Option<String>,
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
pub struct BoatInput {
    #[validate(required, min_length(3))]
    pub name: String,
    pub harbour: String,
    pub rig: Rig,
    pub spare_rig: Option<Rig>,
    pub berths: i64,
    #[fill(skip)]
    pub sails: Vec<Sail>,
    pub notes: Sometimes<Option<String>>,
}

/// How many sleep aboard: one of three numbers.
pub struct Berths;

impl<T: navis::WholeNumber> FieldKind<T> for Berths {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        Control::select([("2", "Two"), ("4", "Four"), ("6", "Six")])
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Refit {
    pub rig: Rig,
    pub sails: Vec<Sail>,
    pub yard: String,
}

/// Boats, every choice in sight.
pub struct Boats;

#[navis::resource(input = BoatInput, json(sails))]
impl Resource for Boats {
    type Model = Boat;

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.columns(Columns::Two)
            .field(Boat::name)
            .autofocus()
            .suffix_action(
                Action::new("Suggest")
                    .run_form(async |_: Option<Boat>, _: Values<Boat>| Ok(Filled::set(Boat::name, "Swift"))),
            )
            .field(Boat::harbour)
            .suggestions(["Odesa", "Gda\"nsk"])
            .field(Boat::rig)
            .radio()
            .field(Boat::spare_rig)
            .buttons()
            .visible_when(Boat::rig, Rig::Ketch)
            .field(Boat::berths)
            .kind(Berths)
            .buttons()
            .field(Boat::sails)
            .checkboxes()
            .field(Boat::notes)
            .visible_when(Boat::spare_rig, Some(Rig::Yawl))
    }

    fn actions(actions: Actions<Boat>) -> Actions<Boat> {
        actions.row(
            Action::new("Refit")
                .run(async |cx: RecordContext<User, Boat>, refit: Refit| {
                    cx.into_record().update().rig(refit.rig).harbour(refit.yard).await?;
                    Ok(Done::notice("Refitted"))
                })
                .form(|form| {
                    form.field(Refit::rig)
                        .buttons()
                        .autofocus()
                        .field(Refit::sails)
                        .checkboxes()
                        .field(Refit::yard)
                        .suggestions(["North yard"])
                }),
        )
    }
}

/// The same boats, shown with their choices and not changed there.
pub struct MooredBoats;

#[navis::resource(input = MooredInput)]
impl Resource for MooredBoats {
    type Model = Boat;
    const SLUG: Option<&'static str> = Some("moored");

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.field(Boat::rig).radio().autofocus().disabled_on_edit()
    }
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
pub struct MooredInput {
    pub name: Sometimes<String>,
    pub rig: Sometimes<Rig>,
}

/// A page with two forms, the cursor starting in the second.
#[navis::page(label = "Survey")]
async fn survey(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Survey")
        .add(InputForm::new().run(send).field(Remark::text))
        .add(
            InputForm::new()
                .run(order)
                .field(Refit::rig)
                .radio()
                .field(Refit::sails)
                .checkboxes()
                .field(Refit::yard)
                .suggestions(["North yard"])
                .autofocus(),
        ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Remark {
    #[validate(required)]
    pub text: String,
}

async fn send(_cx: PageContext<User>, _remark: Remark) -> navis::Result<Done> {
    Ok(Done::notice("Sent"))
}

async fn order(_cx: PageContext<User>, _refit: Refit) -> navis::Result<Done> {
    Ok(Done::notice("Ordered"))
}

/// One ketch (1), "Tern", with a main sail.
async fn fleet() -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.languages([Language::En, Language::Uk])).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("boats", |table| {
                    table.id();
                    table.string("name");
                    table.string("harbour");
                    table.string("rig");
                    table.string("spare_rig").nullable();
                    table.big_integer("berths");
                    table.json("sails");
                    table.string("notes").nullable();
                })
                .await
        })
        .await?;
        create!(Boat {
            name: "Tern",
            harbour: "Odesa",
            rig: Rig::Ketch,
            spare_rig: None,
            berths: 4,
            sails: Json(vec![Sail::Main]),
            notes: None,
        })
        .await
    })
    .await?;
    Ok((app, admin))
}

async fn boat(app: &Application, id: i64) -> Boat {
    app.scope(async || Boat::find(id).await)
        .await
        .expect("the query")
        .expect("the boat")
}

/// The tag of the input with this id.
fn input<'a>(html: &'a str, id: &str) -> &'a str {
    let at = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no #{id} in {html}"));
    let start = html[..at].rfind('<').expect("the tag");
    &html[start..start + html[start..].find('>').expect("the tag's end")]
}

#[tokio::test]
async fn choices_are_laid_out_on_the_form() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let new = app
        .get("/admin/boats/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    // A choice that must be made has none made for the user, and no way to leave it.
    assert!(new.contains("role=\"radiogroup\" aria-labelledby=\"nv-field-rig-label\" aria-required=\"true\""));
    for (at, value) in ["sloop", "ketch", "yawl"].iter().enumerate() {
        let radio = input(&new, &format!("nv-field-rig-{at}"));
        assert!(
            radio.contains("type=\"radio\" name=\"rig\"") && radio.contains(&format!("value=\"{value}\"")),
            "{radio}"
        );
        assert!(!radio.contains(" checked"), "{radio}");
    }
    assert!(!new.contains("id=\"nv-field-rig-3\""));

    let html = app
        .get("/admin/boats/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    assert!(input(&html, "nv-field-rig-1").contains(" checked"));
    // An `Option` may be left empty, as it is here.
    let none = input(&html, "nv-field-spare_rig-0");
    assert!(none.contains("value=\"\" checked"), "{none}");
    assert!(html.contains("<span>None</span>"));
    assert!(html.contains("aria-labelledby=\"nv-field-spare_rig-label\">"));
    // A kind's fixed choices.
    assert!(input(&html, "nv-field-berths-1").contains("value=\"4\" checked"));
    assert!(html.contains("<span>Four</span>"));
    // Eight values in boxes, not a select.
    assert!(input(&html, "nv-field-sails-main").contains(" checked"));
    assert!(input(&html, "nv-field-sails-storm_jib").contains("type=\"checkbox\" name=\"sails[]\""));
    assert!(!html.contains("<select"));

    // In the reader's language.
    app.get("/admin/boats/1/edit")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("<span>Немає</span>");
    Ok(())
}

#[tokio::test]
async fn what_is_chosen_is_saved() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let save = |fields: Vec<(&'static str, &'static str)>| {
        app.post("/admin/boats/1")
            .acting_as(&admin)
            .from("/admin/boats/1/edit")
            .form(fields)
    };
    let mut sent = vec![
        ("name", "Tern"),
        ("harbour", "Nowhere we know"),
        ("rig", "ketch"),
        ("spare_rig", "yawl"),
        ("berths", "6"),
        ("sails[]", "genoa"),
        ("sails[]", "storm_jib"),
        ("notes", "Tall"),
    ];
    save(sent.clone()).await.assert_redirect();
    let saved = boat(&app, 1).await;
    assert_eq!(
        (saved.rig, saved.spare_rig, saved.berths),
        (Rig::Ketch, Some(Rig::Yawl), 6)
    );
    assert_eq!(saved.sails.0, [Sail::Genoa, Sail::StormJib]);
    assert_eq!(saved.harbour, "Nowhere we know");
    assert_eq!(saved.notes.as_deref(), Some("Tall"));

    // "None" empties it, and hides what waited for it; nothing ticked is an empty list.
    sent[3] = ("spare_rig", "");
    sent[7] = ("notes", "Forged");
    sent.drain(5..7);
    save(sent.clone()).await.assert_redirect();
    let saved = boat(&app, 1).await;
    assert_eq!((saved.spare_rig, saved.notes.as_deref()), (None, Some("Tall")));
    assert!(saved.sails.0.is_empty());

    // A required choice not made, as the browser sends it: nothing.
    sent.remove(2);
    app.post("/admin/boats")
        .acting_as(&admin)
        .from("/admin/boats/create")
        .form(sent)
        .await
        .assert_redirect_back_with_errors(&["rig"]);
    Ok(())
}

#[tokio::test]
async fn a_form_sent_back_shows_the_mistake_not_the_first_field() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let new = app.get("/admin/boats/create").acting_as(&admin).await.text();
    assert!(input(&new, "nv-field-name").ends_with(" autofocus"), "{new}");
    assert_eq!(new.matches(" autofocus").count(), 1);

    let html = app
        .post("/admin/boats")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-dialog-form")
        .form([
            ("name", "Gull"),
            ("harbour", "Kyiv"),
            ("spare_rig", ""),
            ("berths", "2"),
        ])
        .await
        .assert_unprocessable()
        .text();
    assert!(!html.contains(" autofocus"), "{html}");
    assert!(html.contains("aria-describedby=\"nv-field-rig-error\""), "{html}");
    assert!(input(&html, "nv-field-rig-0").contains("aria-invalid=\"true\""));
    assert!(input(&html, "nv-field-berths-0").contains(" checked"));
    assert!(input(&html, "nv-field-spare_rig-0").contains(" checked"), "{html}");

    // A field's action leaves the cursor where the user has it.
    app.post("/admin/boats/fields/name/suggest")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", ""), ("rig", "yawl")])
        .await
        .assert_ok()
        .assert_see("value=\"Swift\"")
        .assert_see("value=\"yawl\" checked")
        .assert_dont_see(" autofocus");
    Ok(())
}

#[tokio::test]
async fn a_box_of_text_offers_suggestions() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let html = app.get("/admin/boats/create").acting_as(&admin).await.text();
    assert!(input(&html, "nv-field-harbour").contains("list=\"nv-field-harbour-suggestions\""));
    assert!(
        html.contains("<datalist id=\"nv-field-harbour-suggestions\"><option value=\"Odesa\"></option><option value=\"Gda&quot;nsk\">"),
        "{html}"
    );
    Ok(())
}

#[tokio::test]
async fn a_field_shown_and_not_sent_is_off() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let html = app
        .get("/admin/moored/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    assert!(html.contains("<fieldset class=\"nv-form-disabled\" disabled>"));
    assert!(input(&html, "nv-field-rig-1").contains(" checked"));
    assert!(!html.contains(" autofocus"));
    let new = app.get("/admin/moored/create").acting_as(&admin).await.text();
    assert!(input(&new, "nv-field-rig-0").contains(" autofocus"), "{new}");
    Ok(())
}

#[tokio::test]
async fn an_actions_form_and_a_pages_take_them_too() -> laravel::Result<()> {
    let (app, admin) = fleet().await?;
    let html = app
        .post("/admin/boats/actions/refit")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .text();
    assert!(input(&html, "nv-field-rig-0").contains("nv-choice-button-input"));
    assert!(input(&html, "nv-field-rig-1").contains(" checked autofocus"), "{html}");
    assert!(
        html.contains("id=\"nv-field-sails-trysail\"") && html.contains("<datalist id=\"nv-field-yard-suggestions\">")
    );
    app.post("/admin/boats/actions/refit")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("_run", "1"),
            ("rig", "yawl"),
            ("yard", "South yard"),
        ])
        .await
        .assert_redirect();
    let saved = boat(&app, 1).await;
    assert_eq!((saved.rig, saved.harbour.as_str()), (Rig::Yawl, "South yard"));

    let html = app.get("/admin/survey").acting_as(&admin).await.assert_ok().text();
    assert!(input(&html, "nv-field-yard-order").contains(" autofocus"), "{html}");
    assert!(html.contains("role=\"radiogroup\" aria-labelledby=\"nv-field-rig-order-label\""));
    // What is wrong in one form keeps the cursor out of the other.
    let sent = app
        .post("/admin/survey")
        .acting_as(&admin)
        .from("/admin/survey")
        .form([("_form", "send"), ("text", "")])
        .await;
    app.get("/admin/survey")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_see("id=\"nv-field-text-send-error\"")
        .assert_dont_see(" autofocus");
    Ok(())
}
