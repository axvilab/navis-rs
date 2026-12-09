//! A belongs-to's key field in a form is a picker of the related records: all of them when they
//! are few, the one picked and a search when they are many, a page of its own without the
//! script, and a value the picker doesn't offer is refused at the field.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::hash::Password;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use navis::{Form, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    pub user_id: i64,
}

pub struct Posts;

#[navis::resource(input = StorePost, relations(author))]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.field(Post::title)
            .field(Post::author)
            .options(|users: Builder<User>| users.filter(User::name.ne("Retired")))
    }
}

/// A note names its writer by email, the column the belongs-to holds.
#[model]
pub struct Note {
    pub id: i64,
    pub writer_email: String,
    pub body: String,
    #[belongs_to(foreign_key = "writer_email", owner_key = "email")]
    pub writer: BelongsTo<User>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub body: String,
    pub writer_email: String,
}

pub struct Notes;

#[navis::resource(input = StoreNote, relations(writer(owner = User::email)))]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::body)
            .field(Note::writer)
            .record_title(|user: &User| format!("{} ({})", user.name, user.email))
    }
}

/// A task names who it is for by a number, the column the belongs-to holds, named as its owner.
#[model]
pub struct Task {
    pub id: i64,
    pub assignee_id: i64,
    pub body: String,
    #[belongs_to(foreign_key = "assignee_id")]
    pub assignee: BelongsTo<User>,
}

#[laravel::input(fills = Task)]
#[validate(anyone)]
pub struct StoreTask {
    pub body: String,
    pub assignee_id: i64,
}

pub struct Tasks;

#[navis::resource(input = StoreTask, relations(assignee(owner = User::id)))]
impl Resource for Tasks {
    type Model = Task;

    fn table(table: Table<Task>) -> Table<Task> {
        table.column(Task::body).filter(Task::assignee)
    }

    fn form(form: Form<Task>) -> Form<Task> {
        form.field(Task::body).field(Task::assignee)
    }
}

/// An invite names who sent it; its password and token are the form's secrets.
#[model]
pub struct Invite {
    pub id: i64,
    pub user_id: i64,
    pub email: String,
    #[belongs_to(foreign_key = "user_id")]
    pub sender: BelongsTo<User>,
}

#[laravel::input(fills = Invite)]
#[validate(anyone)]
pub struct StoreInvite {
    pub email: String,
    pub user_id: i64,
    #[fill(skip)]
    pub password: Password,
    #[fill(skip)]
    pub api_token: String,
}

pub struct Invites;

#[navis::resource(input = StoreInvite, relations(sender))]
impl Resource for Invites {
    type Model = Invite;
}

/// Admins see the users; clerks don't, and nobody sees the clerks there.
pub struct UserPolicy;

#[laravel::auth::policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(_user: &User) -> bool {
        false
    }
    pub fn view(_user: &User, _record: &User) -> bool {
        false
    }
    pub fn update(_user: &User, _record: &User) -> bool {
        false
    }
    pub fn delete(_user: &User, _record: &User) -> bool {
        false
    }
}

pub struct Users;

#[navis::resource(policy = UserPolicy)]
impl Resource for Users {
    type Model = User;

    fn query(query: Builder<User>, _user: &User) -> Builder<User> {
        query.filter(User::is_clerk.eq(false))
    }

    fn table(table: Table<User>) -> Table<User> {
        table.column(User::name).searchable().sortable()
    }
}

/// The tables, a post and a note by the admin, a clerk, someone retired and `count` writers.
async fn blog(connection: ConnectionConfig, count: i64) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("posts", |table| {
                        table.id();
                        table.big_integer("user_id");
                        table.string("title");
                    })
                    .await?;
                tx.schema()
                    .create("notes", |table| {
                        table.id();
                        table.string("writer_email");
                        table.string("body");
                    })
                    .await?;
                tx.schema()
                    .create("tasks", |table| {
                        table.id();
                        table.big_integer("assignee_id");
                        table.string("body");
                    })
                    .await
            })
            .await?;
            create!(Post {
                user_id: admin.id,
                title: "Hello"
            })
            .await?;
            create!(Note {
                writer_email: "demo@example.com",
                body: "Hi"
            })
            .await?;
            create!(Task {
                assignee_id: admin.id,
                body: "Write"
            })
            .await?;
            let clerk = create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            create!(User {
                name: "Retired",
                email: "retired@example.com",
                password: "demo-password"
            })
            .await?;
            writers(1, count).await?;
            Ok::<_, laravel::Error>(clerk)
        })
        .await?;
    Ok((app, admin, clerk))
}

/// Writers numbered `from` to `to`.
async fn writers(from: i64, to: i64) -> laravel::Result<()> {
    for number in from..=to {
        create!(User {
            name: format!("Writer {number:02}"),
            email: format!("writer{number}@example.com"),
            password: "demo-password"
        })
        .await?;
    }
    Ok(())
}

/// Sending `form` to `path` is refused, with the message at the picker's field on the form it
/// goes back to.
async fn refuses(app: &Application, user: &User, path: &str, form: [(&str, &str); 2]) {
    let form_page = format!("{path}/edit");
    let sent = app.post(path).acting_as(user).from(&form_page).form(form).await;
    sent.assert_redirect_to(&form_page);
    app.get(&form_page)
        .acting_as(user)
        .with_cookies_from(&sent)
        .await
        .assert_see("Choose one of the offered records.");
}

async fn few_records_are_all_offered(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 2).await?;
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("name=\"user_id\" id=\"nv-field-user_id\"")
        .assert_see("<option value=\"1\" selected>Demo Admin</option>")
        .assert_see(">Writer 01</option>")
        // Narrowed by the field, and outside the users' scope.
        .assert_dont_see(">Retired</option>")
        .assert_dont_see(">Clerk</option>")
        .assert_dont_see("data-pick-url")
        .assert_dont_see("virtual-scroll")
        .assert_dont_see("Choose…");
    Ok(())
}

async fn many_records_are_asked_for(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 55).await?;
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-pick-url=\"/admin/pick/posts/user_id?key=1\"")
        .assert_see("<option value=\"1\" selected>Demo Admin</option>")
        .assert_dont_see(">Writer 01</option>")
        // Without the script, "Choose…" sits in the field's row, beside the select.
        .assert_see("<button type=\"submit\" class=\"nv-affix-button\" aria-label=\"Choose…\" data-tooltip=\"Choose…\" formaction=\"/admin/posts/1/fields/user_id/pick\" formnovalidate=\"\" data-pick-choose=\"\" title=\"Choose…\">")
        // The list asks for the next page as it scrolls, through Tom Select's plugin for that.
        .assert_see("data-pick-script=\"http://localhost/vendor/navis/vendor/tom-select-virtual-scroll-2.7.0.js?id=")
        .assert_see("data-loading-more=\"Loading more…\"");
    // A new post's form asks for them too, without a record's key.
    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-url=\"/admin/pick/posts/user_id\"")
        .assert_see("formaction=\"/admin/posts/fields/user_id/pick\"");
    Ok(())
}

async fn a_value_the_picker_doesnt_offer_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection, 2).await?;
    let retired = app
        .scope(async || User::query().filter(User::name.eq("Retired")).first().await)
        .await?
        .expect("the retired user");
    for refused in [clerk.id, retired.id, 9_999] {
        refuses(
            &app,
            &admin,
            "/admin/posts/1",
            [("title", "Renamed"), ("user_id", &refused.to_string())],
        )
        .await;
    }
    // A list where one record is picked isn't a pick.
    refuses(
        &app,
        &admin,
        "/admin/posts/1",
        [("title", "Renamed"), ("user_id[]", "9999")],
    )
    .await;
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "title": "Hello" }))
        .await;
    let writer = app
        .scope(async || User::query().filter(User::name.eq("Writer 02")).first().await)
        .await?
        .expect("a writer");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Renamed"), ("user_id", &writer.id.to_string())])
        .await
        .assert_redirect();
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "user_id": writer.id }))
        .await;
    Ok(())
}

async fn without_the_related_records_the_pick_is_kept(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection, 2).await?;
    // The clerk doesn't see the users: the author's name, kept as it is.
    app.get("/admin/posts/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("<input type=\"hidden\" name=\"user_id\" value=\"1\">")
        .assert_see("<p class=\"nv-picker-text\" id=\"nv-field-user_id\">Demo Admin</p>");
    app.post("/admin/posts/1")
        .acting_as(&clerk)
        .form([("title", "Renamed"), ("user_id", "1")])
        .await
        .assert_redirect();
    refuses(
        &app,
        &clerk,
        "/admin/posts/1",
        [("title", "Again"), ("user_id", &clerk.id.to_string())],
    )
    .await;
    app.assert_database_has(
        "posts",
        serde_json::json!({ "id": 1, "title": "Renamed", "user_id": admin.id }),
    )
    .await;
    Ok(())
}

async fn without_the_script_the_form_waits_while_the_user_chooses(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 55).await?;
    let chose = app
        .post("/admin/posts/1/fields/user_id/pick")
        .acting_as(&admin)
        .form([("title", "Still typing"), ("user_id", "1")])
        .await;
    chose.assert_redirect_to("/admin/pick/posts/user_id?key=1&back=%2Fadmin%2Fposts%2F1%2Fedit");
    let writer = app
        .scope(async || User::query().filter(User::name.eq("Writer 40")).first().await)
        .await?
        .expect("a writer");
    let back = app
        .get(format!("/admin/posts/1/edit?_picked%5Buser_id%5D={}", writer.id))
        .acting_as(&admin)
        .with_cookies_from(&chose)
        .await;
    back.assert_ok()
        .assert_see("value=\"Still typing\"")
        .assert_see(&format!("<option value=\"{}\" selected>Writer 40</option>", writer.id));
    // Once: the next time the form is the record's.
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&chose)
        .await
        .assert_see("value=\"Hello\"");
    Ok(())
}

async fn a_belongs_to_on_another_column_offers_its_values(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 1).await?;
    app.get("/admin/notes/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<option value=\"demo@example.com\" selected>Demo Admin (demo@example.com)</option>")
        .assert_see("<option value=\"writer1@example.com\">Writer 01 (writer1@example.com)</option>");
    app.get("/admin/pick/notes/writer_email?search=writer")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_see("<option value=\"writer1@example.com\">Writer 01 (writer1@example.com)</option>");
    app.post("/admin/notes/1")
        .acting_as(&admin)
        .form([("body", "Hi"), ("writer_email", "writer1@example.com")])
        .await
        .assert_redirect();
    refuses(
        &app,
        &admin,
        "/admin/notes/1",
        [("body", "Hi"), ("writer_email", "clerk@example.com")],
    )
    .await;
    Ok(())
}

/// A belongs-to whose owner column holds numbers compares them as numbers, which a database
/// with strict types needs: in the picker, the check of a save and the filter by records.
async fn an_owner_column_of_numbers_compares_as_numbers(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection, 2).await?;
    let writer = app
        .scope(async || User::query().filter(User::name.eq("Writer 02")).first().await)
        .await?
        .expect("a writer");
    app.get("/admin/tasks/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(&format!("<option value=\"{}\" selected>Demo Admin</option>", admin.id));
    app.post("/admin/tasks/1")
        .acting_as(&admin)
        .form([("body", "Write"), ("assignee_id", &writer.id.to_string())])
        .await
        .assert_redirect();
    app.assert_database_has("tasks", serde_json::json!({ "id": 1, "assignee_id": writer.id }))
        .await;
    refuses(
        &app,
        &admin,
        "/admin/tasks/1",
        [("body", "Write"), ("assignee_id", &clerk.id.to_string())],
    )
    .await;
    app.get(format!("/admin/tasks?assignee={}", writer.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(">Write<");
    app.get(format!("/admin/tasks?assignee={},words", admin.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see(">Write<");
    Ok(())
}

/// A field that names its records its own way does so wherever it shows them: its list, the
/// one picked, its search results, its page without the script, and where it is only shown.
async fn a_field_titles_its_records_its_own_way(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection, 55).await?;
    app.get("/admin/notes/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-url")
        .assert_see("<option value=\"demo@example.com\" selected>Demo Admin (demo@example.com)</option>");
    app.get("/admin/pick/notes/writer_email?key=1&search=writer%2040")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_see(">Writer 40 (writer40@example.com)</option>");
    app.get("/admin/pick/notes/writer_email?key=1&search=writer%2040&back=%2Fadmin%2Fnotes%2F1%2Fedit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Writer 40 (writer40@example.com)");
    app.get("/admin/notes/1/edit")
        .acting_as(&clerk)
        .await
        .assert_see(">Demo Admin (demo@example.com)</p>");
    // The posts' field keeps the users' own titles.
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("<option value=\"1\" selected>Demo Admin</option>");
    Ok(())
}

/// A form the script sends with what is wrong in it comes back with the record picked in it,
/// though the record doesn't hold it and the session doesn't keep it.
async fn a_form_sent_back_shows_the_record_picked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 55).await?;
    let writer = app
        .scope(async || User::query().filter(User::name.eq("Writer 40")).first().await)
        .await?
        .expect("a writer");
    let picked = format!("<option value=\"{}\" selected>Writer 40</option>", writer.id);
    for (path, target) in [("/admin/posts/1", "nv-dialog-form"), ("/admin/posts", "nv-overlay")] {
        app.post(path)
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", target)
            .form([("title", ""), ("user_id", &writer.id.to_string())])
            .await
            .assert_status(422)
            .assert_see("data-pick-url")
            .assert_see(&picked)
            .assert_dont_see(">Demo Admin</option>");
    }
    // One the picker doesn't offer is refused, and isn't shown as picked.
    let clerk = app
        .scope(async || User::query().filter(User::name.eq("Clerk")).first().await)
        .await?
        .expect("the clerk");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-dialog-form")
        .form([("title", "Hello"), ("user_id", &clerk.id.to_string())])
        .await
        .assert_status(422)
        .assert_see("Choose one of the offered records.")
        .assert_dont_see(">Clerk</option>");
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "user_id": admin.id }))
        .await;
    Ok(())
}

/// The list of a picker that asks pages through what is typed: each page the next twenty, the
/// address of the one after in a header until the last, and no record twice.
async fn the_list_pages_through_a_search(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 55).await?;
    app.get("/vendor/navis/vendor/tom-select-virtual-scroll-2.7.0.js")
        .await
        .assert_ok()
        .assert_see("virtual_scroll");
    let mut seen = Vec::new();
    let mut page = 1;
    loop {
        let found = app
            .get(format!("/admin/pick/posts/user_id?key=1&search=writer&page={page}"))
            .acting_as(&admin)
            .header("HX-Request", "true")
            .await;
        found.assert_ok();
        let text = found.text();
        let options: Vec<String> = text
            .split("<option")
            .skip(1)
            .map(|option| option.split('<').next().unwrap_or_default().to_owned())
            .collect();
        seen.extend(options);
        if page < 3 {
            found.assert_header("Navis-Pick-Next", &(page + 1).to_string());
            page += 1;
        } else {
            found.assert_header_missing("Navis-Pick-Next");
            break;
        }
    }
    let mut unique = seen.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(seen.len(), 55, "every writer once: {seen:?}");
    assert_eq!(unique.len(), 55, "no writer twice: {seen:?}");
    Ok(())
}

/// A picker costs a count and one more query, however many records there are, and saving one
/// a check of the picked value.
async fn a_picker_costs_the_same_however_many_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/users").acting_as(&admin).await.assert_ok();
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let count = async || {
        let (edit, edit_queries) = log.count(app.get("/admin/posts/1/edit").acting_as(&admin)).await;
        edit.assert_ok();
        let (saved, save_queries) = log
            .count(
                app.post("/admin/posts/1")
                    .acting_as(&admin)
                    .form([("title", "Hello"), ("user_id", &admin.id.to_string())]),
            )
            .await;
        saved.assert_redirect();
        (edit_queries, save_queries)
    };
    let (few_edit, few_save) = count().await;
    // Still few enough to list: every record, in one query.
    app.scope(async || writers(4, 40).await).await?;
    let (many_edit, many_save) = count().await;
    assert_queries("the edit page with a picker", &few_edit, &many_edit, 3);
    assert_queries("saving a pick", &few_save, &many_save, 4);
    // Too many to list: the picked one alone.
    app.scope(async || writers(41, 80).await).await?;
    let (remote_edit, remote_save) = count().await;
    assert_queries("the edit page with a picker that asks", &few_edit, &remote_edit, 3);
    assert_queries("saving a pick that was asked for", &few_save, &remote_save, 4);
    Ok(())
}

/// A user who doesn't see the related records reads only the title of the record's own pick:
/// a key named in the address or sent with a form that comes back doesn't show its record.
async fn without_the_related_records_no_other_title_shows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = blog(connection, 2).await?;
    let writer = app
        .scope(async || User::query().filter(User::name.eq("Writer 02")).first().await)
        .await?
        .expect("a writer");
    let picked = format!("_picked%5Buser_id%5D={}", writer.id);
    for path in [
        format!("/admin/posts/create?{picked}"),
        format!("/admin/posts/1/edit?{picked}"),
    ] {
        app.get(&path)
            .acting_as(&clerk)
            .await
            .assert_ok()
            .assert_dont_see("Writer 02");
    }
    for (path, target) in [("/admin/posts/1", "nv-dialog-form"), ("/admin/posts", "nv-overlay")] {
        app.post(path)
            .acting_as(&clerk)
            .header("HX-Request", "true")
            .header("HX-Target", target)
            .form([("title", ""), ("user_id", &writer.id.to_string())])
            .await
            .assert_status(422)
            .assert_dont_see("Writer 02");
    }
    // The record's own pick still shows.
    app.get(format!("/admin/posts/1/edit?{picked}"))
        .acting_as(&clerk)
        .await
        .assert_see("<p class=\"nv-picker-text\" id=\"nv-field-user_id\">Demo Admin</p>");
    Ok(())
}

/// The draft a form keeps while its user chooses without the script holds no password or
/// other secret, and one left too long isn't brought back.
async fn the_draft_keeps_no_secrets_and_not_for_long(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 1).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("invites", |table| {
                    table.id();
                    table.big_integer("user_id");
                    table.string("email");
                })
                .await
        })
        .await
    })
    .await?;
    let choose = async || {
        app.post("/admin/invites/fields/user_id/pick")
            .acting_as(&admin)
            .form([
                ("email", "guest@example.com"),
                ("user_id", ""),
                ("password", "hunter2-plain"),
                ("api_token", "token-plain"),
            ])
            .await
    };
    let chose = choose().await;
    chose.assert_redirect();
    let draft = chose.session("navis.draft").expect("a draft").to_string();
    assert!(draft.contains("guest@example.com"), "{draft}");
    assert!(
        !draft.contains("hunter2-plain") && !draft.contains("token-plain"),
        "{draft}"
    );
    let back = format!("/admin/invites/create?_picked%5Buser_id%5D={}", admin.id);
    app.get(&back)
        .acting_as(&admin)
        .with_cookies_from(&chose)
        .await
        .assert_see("value=\"guest@example.com\"");
    // A value too long for the session is left out of the draft; the rest is kept.
    let essay = "word ".repeat(10_000);
    let long = app
        .post("/admin/invites/fields/user_id/pick")
        .acting_as(&admin)
        .form([
            ("email", "guest@example.com"),
            ("user_id", ""),
            ("note", essay.as_str()),
        ])
        .await;
    long.assert_redirect();
    let draft = long.session("navis.draft").expect("a draft").to_string();
    assert!(
        draft.contains("guest@example.com") && !draft.contains("word word"),
        "{}",
        draft.len()
    );
    // A draft left for hours is gone.
    let chose = choose().await;
    app.travel(std::time::Duration::from_secs(2 * 60 * 60));
    app.get(&back)
        .acting_as(&admin)
        .with_cookies_from(&chose)
        .await
        .assert_ok()
        .assert_dont_see("guest@example.com");
    Ok(())
}

on_each_database! {
    few_records_are_all_offered => "navis_pickers_1",
    many_records_are_asked_for => "navis_pickers_2",
    a_value_the_picker_doesnt_offer_is_refused => "navis_pickers_3",
    without_the_related_records_the_pick_is_kept => "navis_pickers_4",
    without_the_script_the_form_waits_while_the_user_chooses => "navis_pickers_5",
    a_belongs_to_on_another_column_offers_its_values => "navis_pickers_6",
    a_picker_costs_the_same_however_many_records => "navis_pickers_7",
    the_list_pages_through_a_search => "navis_pickers_8",
    a_form_sent_back_shows_the_record_picked => "navis_pickers_9",
    a_field_titles_its_records_its_own_way => "navis_pickers_10",
    an_owner_column_of_numbers_compares_as_numbers => "navis_pickers_11",
    without_the_related_records_no_other_title_shows => "navis_pickers_12",
    the_draft_keeps_no_secrets_and_not_for_long => "navis_pickers_13",
}
