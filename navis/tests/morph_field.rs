//! A morph-to in a form: what the record is and the record, one field on screen. Records of two
//! kinds share their keys, so a key is never taken for another kind's; what the user doesn't see
//! is "Hidden", stays as it is, and can't be picked by whoever writes the request by hand.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::foundation::Application;
use laravel::model::{MorphTo, MorphType, create, model, morph};
use laravel::testing::prelude::*;
use navis::testing::PanelTesting;
use navis::{Action, Actions, Form, MorphKind, PageContext, Resource, Table};
use support::{User, app, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[default]
    pub hidden: bool,
}

#[model]
pub struct Clip {
    pub id: i64,
    pub title: String,
}

/// No resource shows these.
#[model]
pub struct Leaflet {
    pub id: i64,
    pub title: String,
}

#[morph]
pub enum About {
    Post(Post),
    Clip(Clip),
    Leaflet(Leaflet),
}

#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub about_type: Option<MorphType<About>>,
    pub about_id: Option<i64>,
    #[morph_to]
    pub about: MorphTo<Option<About>>,
}

/// About something, always.
#[model]
pub struct Mark {
    pub id: i64,
    pub name: String,
    pub is_placed: bool,
    pub about_type: MorphType<About>,
    pub about_id: i64,
    #[morph_to]
    pub about: MorphTo<About>,
}

/// Clerks don't see the clips.
pub struct ClipPolicy;

#[laravel::auth::policy]
impl ClipPolicy {
    pub fn view_any(user: &User) -> bool {
        !user.is_clerk
    }
    pub fn view(_user: &User, _clip: &Clip) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(_user: &User, _clip: &Clip) -> bool {
        true
    }
    pub fn delete(_user: &User, _clip: &Clip) -> bool {
        true
    }
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub title: String,
}

pub struct Posts;

#[navis::resource(input = StorePost)]
impl Resource for Posts {
    type Model = Post;

    fn query(query: Builder<Post>, _user: &User) -> Builder<Post> {
        query.filter(Post::hidden.eq(false))
    }
}

#[laravel::input(fills = Clip)]
#[validate(anyone)]
pub struct StoreClip {
    pub title: String,
}

pub struct Clips;

#[navis::resource(input = StoreClip, policy = ClipPolicy)]
impl Resource for Clips {
    type Model = Clip;
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreNote {
    #[validate(required)]
    pub body: String,
    pub about_type: MorphKind<Option<MorphType<About>>>,
    pub about_id: Option<i64>,
}

pub struct Notes;

#[navis::resource(input = StoreNote, relations(about))]
impl Resource for Notes {
    type Model = Note;

    fn table(table: Table<Note>) -> Table<Note> {
        table.column(Note::body)
    }

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::body)
            .field(Note::about)
            .helper("What it says is about")
    }

    fn actions(actions: Actions<Note>) -> Actions<Note> {
        actions.row(Action::replicate())
    }
}

#[laravel::input(fills = Mark)]
#[validate(anyone)]
pub struct StoreMark {
    #[validate(required)]
    pub name: String,
    pub is_placed: laravel::validation::Sometimes<bool>,
    pub about_type: MorphKind<MorphType<About>>,
    pub about_id: i64,
}

/// Its field as an administrator's only.
pub struct Marks;

#[navis::resource(input = StoreMark, relations(about))]
impl Resource for Marks {
    type Model = Mark;

    fn table(table: Table<Mark>) -> Table<Mark> {
        table.column(Mark::name)
    }

    fn form(form: Form<Mark>) -> Form<Mark> {
        form.field(Mark::name)
            .field(Mark::about)
            .label("Placed on")
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }

    fn actions(actions: Actions<Mark>) -> Actions<Mark> {
        actions.without_create()
    }
}

/// Post 1 "Knots", the hidden post 2 "Draft", clip 1 "Reef", clip 2 "Surf" and leaflet 1
/// "Tides", each with one note; note 6 is about nothing. Mark 1 is on clip 1.
async fn notes(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                for name in ["posts", "clips", "leaflets"] {
                    tx.schema()
                        .create(name, |table| {
                            table.id();
                            table.string("title");
                            table.boolean("hidden").default(false);
                        })
                        .await?;
                }
                tx.schema()
                    .create("notes", |table| {
                        table.id();
                        table.string("body");
                        table.string("about_type").nullable();
                        table.big_integer("about_id").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("marks", |table| {
                        table.id();
                        table.string("name");
                        table.boolean("is_placed").default(true);
                        table.string("about_type");
                        table.big_integer("about_id");
                    })
                    .await
            })
            .await?;
            for (title, hidden) in [("Knots", false), ("Draft", true)] {
                create!(Post { title, hidden }).await?;
            }
            for title in ["Reef", "Surf"] {
                create!(Clip { title }).await?;
            }
            create!(Leaflet { title: "Tides" }).await?;
            for (body, kind, about_id) in [
                ("of knots", Some("post"), Some(1)),
                ("of a draft", Some("post"), Some(2)),
                ("of the reef", Some("clip"), Some(1)),
                ("of the surf", Some("clip"), Some(2)),
                ("of tides", Some("leaflet"), Some(1)),
                ("of nothing", None, None),
            ] {
                let about_type = kind.and_then(MorphType::<About>::parse);
                create!(Note {
                    body,
                    about_type,
                    about_id
                })
                .await?;
            }
            let about_type = MorphType::<About>::parse("clip").expect("a kind");
            create!(Mark {
                name: "buoy",
                is_placed: true,
                about_type,
                about_id: 1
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

async fn page(app: &Application, user: &User, url: &str) -> String {
    let page = app.get(url).acting_as(user).await;
    page.assert_ok();
    page.text()
}

/// What each note is about, in their order.
async fn abouts(app: &Application) -> laravel::Result<Vec<String>> {
    app.scope(async || {
        let notes = Note::query().order_by(Note::id).get().await?;
        let told = |note: Note| match (note.about_type, note.about_id) {
            (Some(kind), Some(id)) => format!("{} {id}", kind.name()),
            (None, None) => "-".to_owned(),
            (kind, id) => format!("half: {kind:?} {id:?}"),
        };
        Ok(notes.into_iter().map(told).collect())
    })
    .await
}

const ABOUTS: [&str; 6] = ["post 1", "post 2", "clip 1", "clip 2", "leaflet 1", "-"];

/// The morph-to's field in a page or in what the script gets.
fn field(page: &str) -> &str {
    let (_, field) = page
        .split_once("data-options-of=\"about_id\"")
        .unwrap_or_else(|| panic!("no field in {page}"));
    let end = field.find("nv-show-options").unwrap_or(field.len());
    &field[..end]
}

fn chosen(value: &str, title: &str) -> String {
    format!("<option value=\"{value}\" selected>{title}</option>")
}

/// Saves note `key`, or a new one, as `user`.
async fn save(app: &Application, user: &User, key: Option<&str>, sent: &[(&str, &str)]) {
    let mut form = vec![("body", "said")];
    form.extend(sent);
    let path = key.map_or("/admin/notes".to_owned(), |key| format!("/admin/notes/{key}"));
    let answer = app.post(path).acting_as(user).form(form).await;
    answer.assert_redirect_to("/admin/notes");
}

/// The form that comes back, without the script, from a save that goes wrong.
async fn refused(app: &Application, user: &User, path: &str, sent: &[(&str, &str)]) -> String {
    let form = match path {
        "/admin/notes" => "/admin/notes/create".to_owned(),
        record => format!("{record}/edit"),
    };
    let answer = app.post(path).acting_as(user).from(&form).form(sent.to_vec()).await;
    answer.assert_redirect_to(&form);
    let back = app.get(&form).acting_as(user).with_cookies_from(&answer).await.text();
    assert!(back.contains("nv-field-error"), "{sent:?}: {back}");
    back
}

async fn one_field_shows_both(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let create = page(&app, &admin, "/admin/notes/create").await;
    let drawn = field(&create);
    for kind in [
        "<option value=\"post\">Post</option>",
        "<option value=\"clip\">Clip</option>",
    ] {
        assert!(drawn.contains(kind), "{drawn}");
    }
    assert!(
        drawn.contains(">About<") && drawn.contains("What it says is about"),
        "{drawn}"
    );
    // No kind chosen, no record to choose.
    assert!(
        !drawn.contains("name=\"about_id\"") && !drawn.contains("leaflet"),
        "{drawn}"
    );
    assert_eq!(create.matches("name=\"about_type\"").count(), 1, "{create}");

    let edit = page(&app, &admin, "/admin/notes/3/edit").await;
    let drawn = field(&edit);
    assert!(drawn.contains(&chosen("clip", "Clip")), "{drawn}");
    assert!(drawn.contains(&chosen("1", "Reef")), "{drawn}");
    assert!(drawn.contains("Surf") && !drawn.contains("Knots"), "{drawn}");

    let create = page(&app, &clerk, "/admin/notes/create").await;
    let drawn = field(&create);
    assert!(drawn.contains(">Post<") && !drawn.contains("clip"), "{drawn}");
    Ok(())
}

/// A record's page made from the form says it once.
async fn its_page_says_it_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let shown = page(&app, &admin, "/admin/notes/3").await;
    assert_eq!(shown.matches("Clip · Reef").count(), 1, "{shown}");
    assert!(!shown.contains("About type"), "{shown}");
    let shown = page(&app, &admin, "/admin/notes/5").await;
    assert!(shown.contains("Hidden") && !shown.contains("leaflet"), "{shown}");
    Ok(())
}

async fn the_script_gets_the_kinds_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let ask = async |user: &User, path: &str, sent: &[(&str, &str)]| {
        let mut form = vec![("body", "")];
        form.extend(sent);
        let answer = app
            .post(format!("/admin/notes{path}/fields/about_id/_options"))
            .acting_as(user)
            .header("HX-Request", "true")
            .form(form)
            .await;
        answer.assert_ok();
        answer.text()
    };
    // Post 1 was picked; clip 1 is another record.
    let html = ask(
        &admin,
        "/1",
        &[("about_type", "clip"), ("_kind[about_id]", "post"), ("about_id", "1")],
    )
    .await;
    let drawn = field(&html);
    assert!(drawn.contains("data-options-given=\"clip\""), "{drawn}");
    assert!(
        drawn.contains(">Reef<") && drawn.contains(">Surf<") && !drawn.contains("Knots"),
        "{drawn}"
    );
    assert!(!drawn.contains("value=\"1\" selected"), "{drawn}");
    let html = ask(&admin, "", &[("about_type", "")]).await;
    assert!(!field(&html).contains("name=\"about_id\""), "{html}");
    // A kind the user doesn't see, one without a resource, and none at all.
    for (user, kind) in [(&clerk, "clip"), (&admin, "leaflet"), (&admin, "users")] {
        let html = ask(user, "", &[("about_type", kind), ("about_id", "1")]).await;
        let drawn = field(&html);
        assert!(
            !drawn.contains("name=\"about_id\"") && !drawn.contains("Reef"),
            "{drawn}"
        );
        assert!(drawn.contains("data-options-given=\"\""), "{drawn}");
    }
    Ok(())
}

async fn both_are_saved(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let clip = [("about_type", "clip"), ("_kind[about_id]", "clip"), ("about_id", "1")];
    save(&app, &admin, None, &clip).await;
    assert_eq!(abouts(&app).await?[6], "clip 1");
    save(&app, &admin, Some("1"), &clip).await;
    assert_eq!(abouts(&app).await?[0], "clip 1");
    // Emptied by its kind, whatever the record's box held.
    save(
        &app,
        &admin,
        Some("1"),
        &[("about_type", ""), ("_kind[about_id]", "clip"), ("about_id", "1")],
    )
    .await;
    assert_eq!(abouts(&app).await?[0], "-");
    // The key alone is one of the record's own kind.
    save(&app, &admin, Some("3"), &[("about_id", "2")]).await;
    assert_eq!(abouts(&app).await?[2], "clip 2");
    Ok(())
}

async fn what_isnt_offered_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    for (user, sent) in [
        // A kind out of sight, one no resource shows, and a word that is none.
        (&clerk, &[("about_type", "clip"), ("about_id", "1")][..]),
        (&admin, &[("about_type", "leaflet"), ("about_id", "1")]),
        (&admin, &[("about_type", "users"), ("about_id", "1")]),
        // A post out of sight, and one that isn't there.
        (&admin, &[("about_type", "post"), ("about_id", "2")]),
        (&admin, &[("about_type", "post"), ("about_id", "99")]),
        // Half of it.
        (&admin, &[("about_type", "post"), ("about_id", "")]),
        (&admin, &[("about_type", "post")]),
        // Picked as a post, sent as a clip without the script.
        (
            &admin,
            &[("about_type", "clip"), ("_kind[about_id]", "post"), ("about_id", "1")],
        ),
    ] {
        for key in [None, Some("6")] {
            let path = key.map_or("/admin/notes".to_owned(), |key| format!("/admin/notes/{key}"));
            let mut form = vec![("body", "said")];
            form.extend(sent);
            let back = refused(&app, user, &path, &form).await;
            assert!(field(&back).contains("nv-field-error"), "{sent:?}: {}", field(&back));
            assert!(!back.contains("Draft") && !back.contains("Tides"), "{back}");
        }
        assert_eq!(abouts(&app).await?, ABOUTS, "{sent:?}");
    }
    // The key the record holds, of another kind, isn't shown as chosen.
    let sent = [("body", "said"), ("about_type", "clip")];
    let back = refused(&app, &admin, "/admin/notes/1", &sent).await;
    let drawn = field(&back);
    assert!(drawn.contains(&chosen("clip", "Clip")), "{drawn}");
    assert!(!drawn.contains("value=\"1\" selected"), "{drawn}");
    // A new one with a key and no kind.
    let back = refused(&app, &admin, "/admin/notes", &[("body", "said"), ("about_id", "1")]).await;
    assert!(field(&back).contains("nv-field-error"), "{back}");
    assert_eq!(abouts(&app).await?, ABOUTS);
    Ok(())
}

async fn a_hidden_record_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    for (user, key) in [(&admin, "2"), (&admin, "5"), (&clerk, "3")] {
        let edit = page(&app, user, &format!("/admin/notes/{key}/edit")).await;
        let drawn = field(&edit);
        assert!(drawn.contains(&chosen("_kept", "Hidden")), "{drawn}");
        assert!(drawn.contains("data-options-given=\"_kept\""), "{drawn}");
        assert!(!drawn.contains("name=\"about_id\""), "{drawn}");
        for told in ["Draft", "Tides", "Reef", "leaflet", "_for"] {
            assert!(!drawn.contains(told), "{told} in {drawn}");
        }
        save(&app, user, Some(key), &[("about_type", "_kept")]).await;
    }
    assert_eq!(abouts(&app).await?, ABOUTS);
    // Wrong in another field, the form comes back the same.
    let wrong = refused(&app, &admin, "/admin/notes/2", &[("body", ""), ("about_type", "_kept")]).await;
    assert!(field(&wrong).contains(&chosen("_kept", "Hidden")), "{wrong}");
    // Nothing stays in a new one.
    save(&app, &admin, None, &[("about_type", "_kept")]).await;
    assert_eq!(abouts(&app).await?[6], "-");
    // One the user sees may take its place.
    save(&app, &admin, Some("2"), &[("about_type", "clip"), ("about_id", "2")]).await;
    assert_eq!(abouts(&app).await?[1], "clip 2");
    Ok(())
}

async fn a_copy_starts_without_what_is_hidden(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let copy = page(&app, &admin, "/admin/notes/create?replicate=3").await;
    assert!(field(&copy).contains(&chosen("1", "Reef")), "{copy}");
    for hidden in ["2", "5"] {
        let copy = page(&app, &admin, &format!("/admin/notes/create?replicate={hidden}")).await;
        let drawn = field(&copy);
        assert!(
            !drawn.contains("Hidden") && !drawn.contains("name=\"about_id\""),
            "{drawn}"
        );
        assert!(drawn.contains("data-options-given=\"\""), "{drawn}");
    }
    Ok(())
}

/// Without the script: the form as it stands, then a page of the kind's records, then the form
/// again with the one chosen.
async fn many_are_chosen_on_a_page(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    app.scope(async || {
        for number in 0..60 {
            create!(Clip {
                title: format!("Clip {number:02}")
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let edit = page(&app, &admin, "/admin/notes/1/edit").await;
    assert!(!field(&edit).contains("data-pick-url"), "{edit}");
    let edit = page(&app, &admin, "/admin/notes/3/edit").await;
    let drawn = field(&edit);
    assert!(
        drawn.contains("data-pick-url=\"/admin/pick/notes/about_id?key=3&amp;_for%5Babout_type%5D=clip\""),
        "{drawn}"
    );
    assert!(
        drawn.contains("formaction=\"/admin/notes/3/fields/about_id/pick\""),
        "{drawn}"
    );
    let asked = app
        .post("/admin/notes/1/fields/about_id/pick")
        .acting_as(&admin)
        .form([
            ("body", "typed"),
            ("about_type", "clip"),
            ("_kind[about_id]", "post"),
            ("about_id", "1"),
        ])
        .await;
    let to = "/admin/pick/notes/about_id?key=1&back=%2Fadmin%2Fnotes%2F1%2Fedit&_for%5Babout_type%5D=clip";
    asked.assert_redirect_to(to);
    let records = page(&app, &admin, &format!("{to}&search=f")).await;
    assert!(records.contains("Reef") && !records.contains("Knots"), "{records}");
    let back = "/admin/notes/1/edit?_picked%5Babout_type%5D=clip&amp;_picked%5Babout_id%5D=2";
    assert!(records.contains(back), "{records}");
    // Also when the draft is gone: the key is one of that kind.
    let form = page(&app, &admin, &back.replace("&amp;", "&")).await;
    let drawn = field(&form);
    assert!(
        drawn.contains(&chosen("clip", "Clip")) && drawn.contains(&chosen("2", "Surf")),
        "{drawn}"
    );

    // Nobody searches among what they don't see.
    let search = async |user: &User, kind: &str| {
        app.get(format!("/admin/pick/notes/about_id?search=e&_for[about_type]={kind}"))
            .acting_as(user)
            .header("Accept", "application/json")
            .await
    };
    let found = search(&admin, "clip").await;
    found.assert_ok();
    assert!(found.text().contains("Reef"), "{}", found.text());
    for (user, kind) in [(&clerk, "clip"), (&admin, "leaflet"), (&admin, "users"), (&admin, "")] {
        let found = search(user, kind).await;
        assert!(
            !found.text().contains("Reef") && !found.text().contains("Tides"),
            "{}",
            found.text()
        );
    }
    Ok(())
}

/// A test of an application fills both columns, as a user picks the kind and the record.
async fn a_test_fills_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let note = app.scope(async || Note::query().find_or_fail(1).await).await?;
    let clip = MorphType::<About>::parse("clip");
    app.panel_as(&admin)
        .edit::<Notes>(&note)
        .fill(StoreNote::about_type, MorphKind(clip))
        .fill(StoreNote::about_id, 1)
        .await
        .assert_saved();
    assert_eq!(abouts(&app).await?[0], "clip 1");
    Ok(())
}

/// Both fields go with the one the form names.
async fn who_isnt_allowed_gets_neither(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let edit = page(&app, &admin, "/admin/marks/1/edit").await;
    assert!(
        field(&edit).contains("Placed on") && field(&edit).contains(&chosen("1", "Reef")),
        "{edit}"
    );
    let edit = page(&app, &clerk, "/admin/marks/1/edit").await;
    assert!(!edit.contains("about_") && !edit.contains("Placed on"), "{edit}");
    app.post("/admin/marks/1")
        .acting_as(&clerk)
        .form([("name", "float"), ("about_type", "post"), ("about_id", "1")])
        .await
        .assert_redirect();
    let mark = app.scope(async || Mark::query().find_or_fail(1).await).await?;
    assert_eq!(
        (mark.name.as_str(), mark.about_type.name(), mark.about_id),
        ("float", "clip", 1)
    );
    // A kind is needed here, which the field says once, under its one label.
    let sent = [("name", "new"), ("about_type", "")];
    let wrong = refused(&app, &admin, "/admin/marks/1", &sent).await;
    assert!(field(&wrong).contains("The Placed on field is required."), "{wrong}");
    assert!(wrong.contains("One field needs your attention."), "{wrong}");
    assert!(
        wrong.contains("<a href=\"#nv-field-about_type\">Placed on</a>"),
        "{wrong}"
    );
    // A step that shows it asks about both its fields.
    let step = app
        .post("/admin/notes")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .header("Precognition", "true")
        .header("Precognition-Validate-Only", "about_id")
        .form([("body", ""), ("about_type", "users"), ("about_id", "1")])
        .await;
    step.assert_unprocessable();
    let said: serde_json::Value = serde_json::from_str(&step.text()).unwrap();
    assert!(said["errors"]["about_id"][0].is_string(), "{said}");
    Ok(())
}

on_each_database! {
    one_field_shows_both => "navis_morph_field_1",
    the_script_gets_the_kinds_records => "navis_morph_field_2",
    both_are_saved => "navis_morph_field_3",
    what_isnt_offered_is_refused => "navis_morph_field_4",
    a_hidden_record_stays => "navis_morph_field_5",
    a_copy_starts_without_what_is_hidden => "navis_morph_field_6",
    many_are_chosen_on_a_page => "navis_morph_field_7",
    who_isnt_allowed_gets_neither => "navis_morph_field_8",
    a_test_fills_it => "navis_morph_field_10",
    its_page_says_it_once => "navis_morph_field_9",
}
