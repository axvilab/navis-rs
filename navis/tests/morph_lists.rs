//! A morph-to in a table, in its filter and in a file, and a morph-many's list that creates,
//! attaches and detaches. Records of two kinds share their keys here, so whatever looks one up by
//! its key alone finds the wrong one. A record of a kind without a resource, of one the user
//! doesn't see, or out of their sight is "Hidden".
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::foundation::Application;
use laravel::model::{MorphMany, MorphTo, MorphType, create, model, morph};
use laravel::testing::prelude::*;
use navis::{Form, MorphKind, Place, RecordView, Relations, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[default]
    pub hidden: bool,
    #[morph_many(Note::about)]
    pub notes: MorphMany<Note>,
}

#[model]
pub struct Clip {
    pub id: i64,
    pub title: String,
    #[morph_many(Note::about)]
    pub notes: MorphMany<Note>,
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
    pub stars: i64,
    pub about_type: Option<MorphType<About>>,
    pub about_id: Option<i64>,
    #[morph_to]
    pub about: MorphTo<Option<About>>,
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

#[navis::resource(input = StorePost, relations(notes))]
impl Resource for Posts {
    type Model = Post;

    fn table(table: Table<Post>) -> Table<Post> {
        table
            .column(Post::title)
            .column(Post::notes)
            .sum(Note::stars)
            .sortable()
    }

    fn relations(relations: Relations<Post>) -> Relations<Post> {
        relations.list(Post::notes).attachable().detachable()
    }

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

#[navis::resource(input = StoreClip, policy = ClipPolicy, relations(notes))]
impl Resource for Clips {
    type Model = Clip;
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    #[validate(required)]
    pub body: String,
    pub stars: i64,
    pub about_type: MorphKind<Option<MorphType<About>>>,
    pub about_id: Option<i64>,
}

pub struct Notes;

#[navis::resource(input = StoreNote, relations(about))]
impl Resource for Notes {
    type Model = Note;

    fn table(table: Table<Note>) -> Table<Note> {
        table
            .column(Note::body)
            .searchable()
            .column(Note::about)
            .label("On")
            .filter(Note::about)
            .export_csv()
    }

    fn form(form: Form<Note>) -> Form<Note> {
        form.create_in(Place::Modal).field(Note::body).field(Note::stars)
    }

    fn view(view: RecordView<Note>) -> RecordView<Note> {
        view.detail(Note::body).detail(Note::about)
    }
}

/// Post 1 "Knots", the hidden post 2 "Draft", clip 1 "Reef", clip 2 "Surf" and leaflet 1
/// "Tides", each with one note of its name; note 6 is about nothing.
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
                        table.big_integer("stars").default(0);
                        table.string("about_type").nullable();
                        table.big_integer("about_id").nullable();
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
            for (body, stars, kind, id) in [
                ("of knots", 2, Some("post"), Some(1)),
                ("of a draft", 9, Some("post"), Some(2)),
                ("of the reef", 50, Some("clip"), Some(1)),
                ("of the surf", 4, Some("clip"), Some(2)),
                ("of tides", 5, Some("leaflet"), Some(1)),
                ("of nothing", 6, None, None),
            ] {
                note(body, stars, kind, id).await?;
            }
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

async fn note(body: &str, stars: i64, kind: Option<&str>, about_id: Option<i64>) -> laravel::Result<Note> {
    create!(Note {
        body: body.to_owned(),
        stars,
        about_type: kind.and_then(MorphType::<About>::parse),
        about_id,
    })
    .await
}

async fn page(app: &Application, user: &User, url: &str) -> String {
    let page = app.get(url).acting_as(user).await;
    page.assert_ok();
    page.text()
}

/// Which notes the list at `url` shows, by their bodies.
async fn listed(app: &Application, user: &User, url: &str) -> Vec<&'static str> {
    let page = page(app, user, url).await;
    let bodies = [
        "of knots",
        "of a draft",
        "of the reef",
        "of the surf",
        "of tides",
        "of nothing",
    ];
    bodies
        .into_iter()
        .filter(|body| page.contains(&format!(">{body}<")) || page.contains(&format!("{body}\n")))
        .collect()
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

async fn a_column_says_what_and_which(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let list = page(&app, &admin, "/admin/notes?sort=").await;
    for (title, link) in [
        ("Post · Knots", "/admin/posts/1"),
        ("Clip · Reef", "/admin/clips/1"),
        ("Clip · Surf", "/admin/clips/2"),
    ] {
        assert!(list.contains(title) && list.contains(link), "{title} in {list}");
    }
    // The post out of sight and the leaflet, which no resource shows.
    assert_eq!(list.matches("Hidden").count(), 2, "{list}");
    for told in ["Draft", "Tides", "/admin/posts/2", "leaflet", "Leaflet"] {
        assert!(!list.contains(told), "{told} in {list}");
    }
    // Who doesn't see the clips reads nothing of them.
    let list = page(&app, &clerk, "/admin/notes").await;
    assert_eq!(list.matches("Hidden").count(), 4, "{list}");
    for told in ["Reef", "Surf", "/admin/clips", "Clip"] {
        assert!(!list.contains(told), "{told} in {list}");
    }
    Ok(())
}

async fn a_records_page_shows_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let shown = page(&app, &admin, "/admin/notes/3").await;
    assert!(
        shown.contains("Clip · Reef") && shown.contains("/admin/clips/1"),
        "{shown}"
    );
    let shown = page(&app, &clerk, "/admin/notes/3").await;
    assert!(shown.contains("Hidden") && !shown.contains("Reef"), "{shown}");
    Ok(())
}

/// The count, the page, and one query for each kind of records the page leads to.
async fn one_query_a_kind(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/notes").acting_as(&admin).await.assert_ok();
    let (_, few) = log.count(app.get("/admin/notes").acting_as(&admin)).await;
    app.scope(async || {
        for number in 0..15 {
            let kind = if number % 2 == 0 { "post" } else { "clip" };
            let title = format!("Title {number}");
            let id = match kind {
                "post" => create!(Post { title }).await?.id,
                _ => create!(Clip { title }).await?.id,
            };
            note("more", 0, Some(kind), Some(id)).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let (_, many) = log.count(app.get("/admin/notes").acting_as(&admin)).await;
    assert_queries("the list", &few, &many, 4);
    Ok(())
}

async fn the_filter_picks_kinds(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let list = page(&app, &admin, "/admin/notes").await;
    assert!(
        list.contains("value=\"post\"") && list.contains("value=\"clip\""),
        "{list}"
    );
    assert!(list.contains("Posts") && list.contains("Clips"), "{list}");
    assert!(!list.contains("value=\"leaflet\""), "{list}");
    assert_eq!(
        listed(&app, &admin, "/admin/notes?about=clip").await,
        ["of the reef", "of the surf"]
    );
    // A record out of sight isn't told by its kind.
    assert_eq!(listed(&app, &admin, "/admin/notes?about=post").await, ["of knots"]);
    assert_eq!(
        listed(&app, &admin, "/admin/notes?about=post,clip,nothing").await,
        ["of knots", "of the reef", "of the surf"]
    );
    // A kind no resource shows, one the user doesn't see and a word that is none narrow nothing.
    let all = listed(&app, &admin, "/admin/notes").await;
    assert_eq!(all.len(), 6);
    assert_eq!(listed(&app, &admin, "/admin/notes?about=leaflet").await, all);
    assert_eq!(listed(&app, &admin, "/admin/notes?about=nothing").await, all);
    assert_eq!(listed(&app, &clerk, "/admin/notes?about=clip").await, all);
    assert_eq!(listed(&app, &clerk, "/admin/notes?about=clip,post").await, ["of knots"]);
    let list = page(&app, &clerk, "/admin/notes").await;
    assert!(!list.contains("value=\"clip\""), "{list}");
    Ok(())
}

/// What is done to all that match asks the same filter.
async fn all_of_a_kind_are_deleted(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    app.post("/admin/notes/bulk/delete")
        .acting_as(&admin)
        .form([
            ("_all", "2"),
            ("_list", "/admin/notes?about=clip"),
            ("_confirmed", "1"),
            ("back", "/admin/notes"),
        ])
        .await
        .assert_redirect_to("/admin/notes");
    assert_eq!(abouts(&app).await?, ["post 1", "post 2", "leaflet 1", "-"]);
    Ok(())
}

async fn a_file_writes_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let file = page(&app, &admin, "/admin/notes/export").await;
    for line in [
        "of knots,Post · Knots",
        "of a draft,Hidden",
        "of the reef,Clip · Reef",
        "of the surf,Clip · Surf",
        "of tides,Hidden",
        "of nothing,\r\n",
    ] {
        assert!(file.contains(line), "{line} in {file}");
    }
    let file = page(&app, &clerk, "/admin/notes/export").await;
    assert!(
        file.contains("of knots,Post · Knots") && file.contains("of the reef,Hidden"),
        "{file}"
    );
    assert!(!file.contains("Reef") && !file.contains("Clip"), "{file}");
    let file = page(&app, &admin, "/admin/notes/export?about=clip").await;
    assert!(file.contains("Reef") && !file.contains("Knots"), "{file}");
    Ok(())
}

/// The stars of the clip with the post's key don't count among the post's.
async fn a_sum_sorts_by_its_own_kind(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    app.scope(async || {
        let other = create!(Post { title: "Splices" }).await?;
        note("of splices", 7, Some("post"), Some(other.id)).await
    })
    .await?;
    let list = page(&app, &admin, "/admin/posts?sort=-notes_sum_stars").await;
    let at = |title: &str| list.find(title).unwrap_or_else(|| panic!("{title} in {list}"));
    assert!(at("Splices") < at("Knots"), "{list}");
    Ok(())
}

async fn a_list_creates_of_its_own_kind(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = notes(connection).await?;
    let form = page(&app, &admin, "/admin/clips/1/edit").await;
    assert!(form.contains("of the reef") && !form.contains("of knots"), "{form}");
    // Every row would say the same.
    assert!(
        !form.contains("Clip · Reef") && !form.contains("name=\"about\""),
        "{form}"
    );
    let (_, link) = form
        .split_once("?via=clips%2F1%2Fnotes")
        .expect("a link to the form of a new one");
    let (link, _) = link.split_once('>').expect("the link's attributes");
    // Its dialog is taken whole, not the part of it the list would take of a page.
    assert!(
        link.contains("hx-target=\"#nv-overlay\"") && link.contains("hx-select=\"unset\""),
        "{link}"
    );
    let create = page(&app, &admin, "/admin/notes/create?via=clips/1/notes").await;
    assert!(
        create.contains("name=\"about_type\"") && create.contains("value=\"clip\""),
        "{create}"
    );
    assert!(create.contains("Reef") && !create.contains("Knots"), "{create}");
    // Whatever the form sends, the note is the list's.
    app.post("/admin/notes")
        .acting_as(&admin)
        .form([
            ("_via", "clips/1/notes"),
            ("body", "new"),
            ("stars", "1"),
            ("about_type", "post"),
            ("about_id", "2"),
        ])
        .await
        .assert_redirect();
    assert_eq!(abouts(&app).await?[6], "clip 1");
    Ok(())
}

async fn attaches_and_detaches(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = notes(connection).await?;
    let ask = async |user: &User, what: &str, records: &[&str], yes: Option<&str>| {
        let mut form = vec![("back", "/admin/posts/1/edit")];
        form.extend(records.iter().map(|key| ("records[]", *key)));
        form.extend(yes.map(|yes| ("_confirmed", yes)));
        app.post(format!("/admin/related/posts/1/notes/{what}"))
            .acting_as(user)
            .form(form)
            .await
    };
    let answer = |page: &str| {
        let (_, rest) = page.split_once("name=\"_confirmed\" value=\"").expect("a question");
        rest.split('"').next().unwrap_or_default().to_owned()
    };
    // The clip's note with the post's own key isn't the post's: it is offered, not detached.
    let form = page(&app, &admin, "/admin/posts/1/edit").await;
    assert!(form.contains("<option value=\"3\">"), "{form}");
    assert!(!form.contains("<option value=\"1\">"), "{form}");
    ask(&admin, "detach", &["3"], None).await.assert_redirect();
    assert_eq!(abouts(&app).await?, ABOUTS);
    // It leaves the clip, which is asked by its name; a parent out of sight isn't named.
    let question = ask(&admin, "attach", &["3"], None).await.text();
    assert!(question.contains("It leaves Clip · Reef."), "{question}");
    let question = ask(&clerk, "attach", &["3"], None).await.text();
    assert!(question.contains("It leaves a record you don"), "{question}");
    assert!(!question.contains("Reef"), "{question}");
    for hidden in ["2", "5"] {
        let question = ask(&admin, "attach", &[hidden], None).await.text();
        assert!(question.contains("It leaves a record you don"), "{question}");
    }
    assert_eq!(abouts(&app).await?, ABOUTS);
    let question = ask(&admin, "attach", &["3", "4", "6"], None).await.text();
    let yes = answer(&question);
    ask(&admin, "attach", &["3", "4", "6"], Some(&yes))
        .await
        .assert_redirect();
    assert_eq!(
        abouts(&app).await?,
        ["post 1", "post 2", "post 1", "post 1", "leaflet 1", "post 1"]
    );
    // Both columns empty, or a note would be half about something.
    ask(&admin, "detach", &["1", "3"], None).await.assert_redirect();
    assert_eq!(
        abouts(&app).await?,
        ["-", "post 2", "-", "post 1", "leaflet 1", "post 1"]
    );
    let kept = app.scope(async || Note::query().find_or_fail(3).await).await?;
    assert_eq!((kept.body.as_str(), kept.stars), ("of the reef", 50));
    Ok(())
}

on_each_database! {
    a_column_says_what_and_which => "navis_morph_column",
    a_records_page_shows_it => "navis_morph_record",
    one_query_a_kind => "navis_morph_queries",
    the_filter_picks_kinds => "navis_morph_filter",
    all_of_a_kind_are_deleted => "navis_morph_all",
    a_file_writes_it => "navis_morph_file",
    a_sum_sorts_by_its_own_kind => "navis_morph_sum",
    a_list_creates_of_its_own_kind => "navis_morph_create",
    attaches_and_detaches => "navis_morph_attach",
}
