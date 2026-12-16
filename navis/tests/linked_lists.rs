//! A record's many-to-many relation is a list under its form: the related resource's own table
//! of the records linked to it, which links records the user picks, unlinks its own, creates a
//! record already linked, and switches the join row's columns it names. Every change runs in
//! one transaction, for whoever may change the record and sees the related records.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsToMany, create, join_row, joined, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, Icon, RecordContext, Relations, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub books: BelongsToMany<Book, Placing>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub title: String,
    #[default]
    pub secret: bool,
    #[belongs_to_many]
    pub shelves: BelongsToMany<Shelf, Placing>,
}

#[join_row]
pub struct Placing {
    #[default]
    pub pinned: bool,
}

/// Clerks may see the shelves, but not change them.
pub struct ShelfPolicy;

#[laravel::auth::policy]
impl ShelfPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(user: &User, _shelf: &Shelf) -> bool {
        !user.is_clerk
    }
    pub fn update(user: &User, _shelf: &Shelf) -> bool {
        !user.is_clerk
    }
    pub fn delete(_user: &User, _shelf: &Shelf) -> bool {
        true
    }
}

#[laravel::input(fills = Shelf)]
#[validate(anyone)]
pub struct StoreShelf {
    #[validate(required)]
    pub name: String,
}

/// Shelves, each with its books under the form, whose pins the list switches.
pub struct Shelves;

#[navis::resource(input = StoreShelf, policy = ShelfPolicy, relations(books(join = Placing)))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations
            .list(Shelf::books)
            .join_toggle(Placing::pinned, |pinned| joined!(Placing { pinned }))
    }
}

#[laravel::input(fills = Book)]
#[validate(anyone)]
pub struct StoreBook {
    #[validate(required)]
    pub title: String,
}

pub struct Books;

#[navis::resource(input = StoreBook, relations(shelves(join = Placing)))]
impl Resource for Books {
    type Model = Book;

    fn table(table: Table<Book>) -> Table<Book> {
        table
            .column(Book::title)
            .searchable()
            .column(Book::shelves)
            .filter(Book::shelves)
            .filter(Book::title)
    }

    fn actions(actions: Actions<Book>) -> Actions<Book> {
        actions.row(
            Action::new("Reread")
                .icon(Icon::BookOpen)
                .allowed(|cx: &RecordContext<User, Book>| cx.record().title == "Linked one")
                .run(async |_: RecordContext<User, Book>| Ok(Done::notice("Reread"))),
        )
    }

    /// A secret book is nobody's to see.
    fn query(query: Builder<Book>, _user: &User) -> Builder<Book> {
        query.filter(Book::secret.eq(false))
    }
}

/// Shelf 1 holds "Linked one" (1, pinned), "Linked two" (2) and the secret "Linked secret" (3);
/// "Free one" (4), "Free two" (5) and the secret "Free secret" (6) are on no shelf; shelf 2 is
/// empty.
async fn library(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("shelves", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("books", |table| {
                    table.id();
                    table.string("title");
                    table.boolean("secret").default(false);
                })
                .await?;
            tx.schema()
                .create("placing", |table| {
                    table.big_integer("shelf_id");
                    table.big_integer("book_id");
                    table.boolean("pinned").default(false);
                    // The books have a column of this name too.
                    table.string("title").default("");
                })
                .await
        })
        .await?;
        for name in ["Shelf one", "Shelf two"] {
            create!(Shelf { name }).await?;
        }
        let books = [
            ("Linked one", false),
            ("Linked two", false),
            ("Linked secret", true),
            ("Free one", false),
            ("Free two", false),
            ("Free secret", true),
        ];
        for (title, secret) in books {
            create!(Book { title, secret }).await?;
        }
        let shelf = Shelf::query().find_or_fail(1).await?;
        shelf
            .books()
            .attach([
                (1, joined!(Placing { pinned: true })),
                (2, joined!(Placing { pinned: false })),
            ])
            .await?;
        shelf.books().attach([(3, joined!(Placing { pinned: false }))]).await?;
        create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password"
        })
        .await
    })
    .await
}

/// Books after "Free secret", numbered from `from` to `to`, linked to shelf 1 when `linked`.
async fn more_books(app: &Application, from: i64, to: i64, linked: bool) -> laravel::Result<()> {
    app.scope(async || {
        let shelf = Shelf::query().find_or_fail(1).await?;
        for number in from..=to {
            let book = create!(Book {
                title: format!("Book {number:02}"),
                secret: false
            })
            .await?;
            if linked {
                shelf.books().attach([book.id]).await?;
            }
        }
        Ok(())
    })
    .await
}

/// The titles of the books on shelf 1, in order of title.
async fn shelved(app: &Application) -> laravel::Result<Vec<String>> {
    app.scope(async || {
        let shelf = Shelf::query().find_or_fail(1).await?;
        let books = shelf.books().query().order_by(Book::title).get().await?;
        Ok(books.into_iter().map(|book| book.title).collect())
    })
    .await
}

/// Whether book `book` is pinned on shelf 1.
async fn pinned(app: &Application, book: i64) -> laravel::Result<bool> {
    app.scope(async || {
        let shelf = Shelf::query().find_or_fail(1).await?;
        let books = shelf.books().joined().get().await?;
        Ok(books.iter().any(|item| item.id == book && item.join.pinned))
    })
    .await
}

/// The part of a page that is the list of books.
fn list(page: &TestResponse) -> String {
    let text = page.text();
    let start = text
        .find("aria-labelledby=\"nv-related-books-heading\"")
        .unwrap_or_else(|| panic!("no list of books in {text}"));
    let rest = &text[start..];
    let end = rest.find("</section>").unwrap_or(rest.len());
    rest[..end].to_owned()
}

async fn the_edit_page_lists_the_linked_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    library(&app).await?;
    let page = app.get("/admin/shelves/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let books = list(&page);
    // The linked books the books' resource shows, not the secret one, nor the free ones.
    assert!(
        books.contains(">Linked one<") && books.contains(">Linked two<"),
        "{books}"
    );
    let rows = books.find("<tbody").map_or("", |at| &books[at..]);
    assert!(!rows.contains("Linked secret") && !rows.contains("Free one"), "{rows}");
    // Linking offers the free books the user sees.
    assert!(
        books.contains("action=\"/admin/related/shelves/1/books/attach\""),
        "{books}"
    );
    assert!(books.contains("<option value=\"4\">Free one</option>"), "{books}");
    assert!(books.contains("<option value=\"5\">Free two</option>"), "{books}");
    assert!(
        !books.contains("Free secret") && !books.contains("<option value=\"1\">"),
        "{books}"
    );
    // The books' column and filter of their shelves would say this shelf on every row.
    assert!(!books.contains(">Shelves<"), "{books}");
    assert!(!books.contains("data-filter-entry=\"shelves\""), "{books}");
    // "Linked one" may be reread and unlinked, so every row has its actions in a menu.
    assert!(
        books.contains(
            "formaction=\"/admin/related/shelves/1/books/detach\" name=\"records[]\" value=\"2\" class=\"nv-dd-item\""
        ),
        "{books}"
    );
    assert!(!books.contains("value=\"2\" class=\"nv-row-action\""), "{books}");
    // The books' own table shows their shelves.
    app.get("/admin/books")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(">Shelves<");
    // Linking is a button that opens a panel; the list's search is the only box shown.
    assert!(
        books.contains("<details class=\"nv-dd nv-related-attach-menu\" data-dropdown data-placement=\"bottom-end\">"),
        "{books}"
    );
    // Its select keeps to the panel's two chips, the others counted, and ticks those picked.
    assert!(books.contains("data-chip-values=\"2\""), "{books}");
    assert!(books.contains("data-more-label=\"Show {count} more\""), "{books}");
    assert!(books.contains("tom-select-checkbox-options-2.7.0.js"), "{books}");
    // Each row unlinks, and so do the selected ones; none is deleted from here.
    assert!(
        books.contains("formaction=\"/admin/related/shelves/1/books/detach\""),
        "{books}"
    );
    assert!(!books.contains("/admin/books/actions/delete"), "{books}");
    assert!(books.contains("name=\"records[]\" value=\"1\""), "{books}");
    // The pin of each, as a switch.
    assert!(
        books.contains("action=\"/admin/related/shelves/1/books/link/1\""),
        "{books}"
    );
    assert!(
        books.contains("role=\"switch\" aria-checked=\"true\" aria-label=\"Pinned here\" name=\"pinned\" value=\"0\""),
        "{books}"
    );
    assert!(
        books.contains("role=\"switch\" aria-checked=\"false\" aria-label=\"Pinned here\" name=\"pinned\" value=\"1\""),
        "{books}"
    );
    // A new book is created on the shelf.
    assert!(
        books.contains("href=\"/admin/books/create?via=shelves%2F1%2Fbooks&amp;back=%2Fadmin%2Fshelves%2F1%2Fedit\""),
        "{books}"
    );
    Ok(())
}

async fn a_join_column_named_as_the_records_own_is_not_searched(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    library(&app).await?;
    for query in ["search=two", "title=two", "search=two&title=linked"] {
        let page = app
            .get(format!("/admin/related/shelves/1/books?{query}"))
            .acting_as(&admin)
            .await;
        page.assert_ok();
        let text = page.text();
        let rows = text
            .split("<tbody")
            .nth(1)
            .and_then(|rest| rest.split("</tbody>").next());
        let rows = rows.unwrap_or_default();
        assert!(
            rows.contains(">Linked two<") && !rows.contains(">Linked one<"),
            "{query}: {rows}"
        );
    }
    Ok(())
}

async fn picked_records_are_linked_all_or_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = library(&app).await?;
    let attach = |records: &[&'static str]| {
        let mut form = vec![("back", "/admin/shelves/1/edit")];
        form.extend(records.iter().map(|key| ("records[]", *key)));
        app.post("/admin/related/shelves/1/books/attach").form(form)
    };
    // A secret book, or one linked already, links nothing, the others neither.
    attach(&["4", "6"])
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    attach(&["5", "1"])
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    assert_eq!(shelved(&app).await?, ["Linked one", "Linked secret", "Linked two"]);
    // Those offered are.
    attach(&["4", "5"])
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    assert_eq!(
        shelved(&app).await?,
        ["Free one", "Free two", "Linked one", "Linked secret", "Linked two"]
    );
    // Not by whoever may not change the shelf, nor on a list there isn't.
    attach(&["4"]).acting_as(&clerk).await.assert_status(403);
    app.post("/admin/related/shelves/9/books/attach")
        .form([("records[]", "4")])
        .acting_as(&admin)
        .await
        .assert_status(404);
    app.post("/admin/related/shelves/1/nothing/attach")
        .form([("records[]", "4")])
        .acting_as(&admin)
        .await
        .assert_status(404);
    Ok(())
}

async fn the_lists_records_are_unlinked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = library(&app).await?;
    let detach = |records: &[&'static str]| {
        let mut form = vec![("back", "/admin/related/shelves/1/books?sort=title")];
        form.extend(records.iter().map(|key| ("records[]", *key)));
        app.post("/admin/related/shelves/1/books/detach").form(form)
    };
    detach(&["1"]).acting_as(&clerk).await.assert_status(403);
    // The secret one isn't the user's to unlink: nothing is.
    detach(&["2", "3"])
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/related/shelves/1/books?sort=title");
    assert_eq!(shelved(&app).await?, ["Linked one", "Linked secret", "Linked two"]);
    // The selected ones, on the list's own page it goes back to.
    detach(&["1", "2"])
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/related/shelves/1/books?sort=title");
    assert_eq!(shelved(&app).await?, ["Linked secret"]);
    // The books themselves stay.
    let books = app.scope(async || Book::query().count().await).await?;
    assert_eq!(books, 6);
    Ok(())
}

/// Unlinked for all the list matches, they are the list's own, and no others.
async fn all_a_list_matches_is_unlinked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    library(&app).await?;
    more_books(&app, 1, 2, true).await?;
    let list = "/admin/related/shelves/1/books";
    let detach = async |shown: &'static str, of: &'static str| {
        app.post("/admin/related/shelves/1/books/detach")
            .acting_as(&admin)
            .form([("_all", shown), ("_list", of), ("back", list)])
            .await
    };
    // Another shelf's list, the books themselves, an address the list doesn't write.
    for of in [
        "/admin/related/shelves/2/books",
        "/admin/books",
        "/admin/related/shelves/1/books?colour=red",
    ] {
        detach("9", of).await.assert_status(422);
    }
    // One more than was shown.
    let answer = detach("1", "/admin/related/shelves/1/books?search=Book").await;
    app.get(list)
        .acting_as(&admin)
        .with_cookies_from(&answer)
        .await
        .assert_see("Nothing was done")
        .assert_see("The list has grown: 2 records match now.");
    assert_eq!(shelved(&app).await?.len(), 5);
    detach("2", "/admin/related/shelves/1/books?search=Book")
        .await
        .assert_redirect_to(list);
    assert_eq!(shelved(&app).await?, ["Linked one", "Linked secret", "Linked two"]);
    // The secret one is nobody's to see, and stays.
    detach("2", "/admin/related/shelves/1/books").await;
    assert_eq!(shelved(&app).await?, ["Linked secret"]);
    Ok(())
}

async fn a_join_rows_column_is_switched(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = library(&app).await?;
    let switch = |book: &str, value: &'static str| {
        app.post(format!("/admin/related/shelves/1/books/link/{book}"))
            .form([("pinned", value), ("back", "/admin/shelves/1/edit")])
    };
    switch("2", "1")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    switch("1", "0")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    assert!(pinned(&app, 2).await? && !pinned(&app, 1).await?);
    // Only a book linked to the shelf that the user sees, by whoever may change the shelf, and a
    // column the list switches.
    switch("4", "1").acting_as(&admin).await.assert_status(404);
    switch("3", "1").acting_as(&admin).await.assert_status(404);
    switch("2", "0").acting_as(&clerk).await.assert_status(403);
    app.post("/admin/related/shelves/1/books/link/2")
        .form([("secret", "1")])
        .acting_as(&admin)
        .await
        .assert_status(422);
    assert!(pinned(&app, 2).await? && !pinned(&app, 3).await?);
    Ok(())
}

async fn a_record_created_from_the_list_is_linked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = library(&app).await?;
    app.get("/admin/books/create?via=shelves/1/books")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"_via\" value=\"shelves/1/books\"");
    app.post("/admin/books")
        .acting_as(&admin)
        .form([
            ("_via", "shelves/1/books"),
            ("back", "/admin/shelves/1/edit"),
            ("title", "New one"),
        ])
        .await
        .assert_redirect_to("/admin/shelves/1/edit");
    assert_eq!(
        shelved(&app).await?,
        ["Linked one", "Linked secret", "Linked two", "New one"]
    );
    // Nor by whoever may not change the shelf.
    app.post("/admin/books")
        .acting_as(&clerk)
        .form([("_via", "shelves/1/books"), ("title", "Nope")])
        .await
        .assert_status(403);
    let count = app
        .scope(async || Book::query().filter(Book::title.eq("Nope")).count().await)
        .await?;
    assert_eq!(count, 0);
    Ok(())
}

async fn many_records_to_link_are_asked_for(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    library(&app).await?;
    more_books(&app, 10, 60, false).await?;
    let page = app.get("/admin/shelves/1/edit").acting_as(&admin).await;
    let books = list(&page);
    // Too many to list: asked for as the user types, or picked on a page of their own.
    assert!(
        books.contains("data-pick-url=\"/admin/related/shelves/1/books/attach\""),
        "{books}"
    );
    assert!(!books.contains("<option value=\"4\">"), "{books}");
    assert!(
        books.contains("href=\"/admin/related/shelves/1/books/attach?back=%2Fadmin%2Frelated%2Fshelves%2F1%2Fbooks\""),
        "{books}"
    );
    // The script gets the free books found, none linked already.
    let options = app
        .get("/admin/related/shelves/1/books/attach?search=one")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    options
        .assert_ok()
        .assert_see(">Free one<")
        .assert_dont_see(">Linked one<");
    // Without it, each leads back to the list's own page, which has it ready to link.
    app.get("/admin/related/shelves/1/books/attach?search=free")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/related/shelves/1/books?_attach=4\"")
        .assert_dont_see("_attach=6");
    let page = app
        .get("/admin/related/shelves/1/books?_attach=4")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("<details class=\"nv-dd nv-related-attach-menu\" data-dropdown data-placement=\"bottom-end\" open>")
        // Its panel's width comes from the stylesheet, not a style attribute.
        .assert_see(
            "<div class=\"nv-dd-panel\" data-dropdown-panel role=\"dialog\" aria-label=\"Attach\" tabindex=\"-1\">",
        )
        .assert_see("<option value=\"4\" selected>Free one</option>")
        .assert_see("name=\"back\" value=\"/admin/related/shelves/1/books?_attach=4\"");
    Ok(())
}

/// The shelf's form reads the list with a count, a page and its pins, and offers the books to
/// link with a count and the books: as many queries with fifty linked books as with two.
async fn a_linked_list_reads_its_records_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    library(&app).await?;
    // What the first rows say about the columns, once per application.
    app.get("/admin/books").acting_as(&admin).await.assert_ok();
    let pages = async || {
        let (page, edit) = log.count(app.get("/admin/shelves/1/edit").acting_as(&admin)).await;
        page.assert_ok();
        let rows = list(&page).matches("<tr data-key=").count();
        let (page, own) = log
            .count(app.get("/admin/related/shelves/1/books").acting_as(&admin))
            .await;
        page.assert_ok();
        (edit, own, rows)
    };
    let (few_edit, few_own, few_rows) = pages().await;
    more_books(&app, 10, 57, true).await?;
    let (many_edit, many_own, many_rows) = pages().await;
    assert_eq!((few_rows, many_rows), (2, 25), "the list shows a page of the rows");
    // The shelf; the list's count, page and pins; the books to link: their count and all.
    assert_queries("the edit page with a linked list", &few_edit, &many_edit, 6);
    assert_queries("a linked list's own page", &few_own, &many_own, 6);
    Ok(())
}

/// With the script, an action of a list under a record's form brings back that list alone, so
/// what is typed in the form above it stays; its notice comes with the answer.
async fn a_list_action_brings_back_the_list_alone(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    library(&app).await?;
    app.get("/admin/shelves/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("hx-headers='{\"Navis-List\": \"nv-related-books\"}'");
    let list = "{\"path\":\"/admin/shelves/1/edit\",\"target\":\"#nv-related-books\",\"select\":\"#nv-related-books\",\"swap\":\"morph:outerHTML\"}";
    app.post("/admin/related/shelves/1/books/link/2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("Navis-List", "nv-related-books")
        .form([("pinned", "1"), ("back", "/admin/shelves/1/edit")])
        .await
        .assert_header("hx-location", list);
    app.post("/admin/related/shelves/1/books/detach")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("Navis-List", "nv-related-books")
        .form([("back", "/admin/shelves/1/edit"), ("records[]", "1")])
        .await
        .assert_header("hx-location", list)
        .assert_header_contains("hx-trigger", "navis:notify");
    // Anything else names no list: the whole page comes back, as from the list's own page.
    app.post("/admin/related/shelves/1/books/link/2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("Navis-List", "body")
        .form([("pinned", "0"), ("back", "/admin/shelves/1/edit")])
        .await
        .assert_header_contains("hx-location", "\"target\":\"body\"");
    Ok(())
}

on_each_database! {
    the_edit_page_lists_the_linked_records => "navis_linked_lists_1",
    picked_records_are_linked_all_or_none => "navis_linked_lists_2",
    a_join_column_named_as_the_records_own_is_not_searched => "navis_linked_join_names",
    all_a_list_matches_is_unlinked => "navis_linked_unlink_all",
    the_lists_records_are_unlinked => "navis_linked_lists_3",
    a_join_rows_column_is_switched => "navis_linked_lists_4",
    a_record_created_from_the_list_is_linked => "navis_linked_lists_5",
    many_records_to_link_are_asked_for => "navis_linked_lists_6",
    a_linked_list_reads_its_records_once => "navis_linked_lists_7",
    a_list_action_brings_back_the_list_alone => "navis_linked_lists_8",
}
