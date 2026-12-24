//! A record attached to another parent keeps its own unique values: the address of the list names the
//! parent, and a rule that leaves the record being changed alone doesn't take the parent for it.
mod support;

use laravel::http::Request;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest};
use navis::{Relations, Resource};
use support::{app, sqlite};

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub books: HasMany<Book>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub code: String,
    pub shelf_id: Option<i64>,
    #[belongs_to]
    pub shelf: BelongsTo<Option<Shelf>>,
}

#[laravel::input(fills = Shelf)]
#[validate(anyone)]
pub struct StoreShelf {
    pub name: String,
}

pub struct Shelves;

#[navis::resource(input = StoreShelf, relations(books))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations.list(Shelf::books).attachable().detachable()
    }
}

/// With the rule `navis:resource` writes.
#[laravel::input(fills = Book)]
pub struct StoreBook {
    #[validate(required)]
    pub code: String,
    pub shelf_id: Option<i64>,
}

impl ValidatesRequest for StoreBook {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("code", [Rule::unique(Book::code).ignore(key)]))
    }
}

pub struct Books;

#[navis::resource(input = StoreBook, relations(shelf))]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
async fn a_record_attached_or_detached_keeps_its_unique_value() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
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
                    table.string("code").unique();
                    table.big_integer("shelf_id").nullable();
                })
                .await
        })
        .await?;
        create!(Shelf { name: "Low" }).await?;
        for code in ["A", "B", "C"] {
            create!(Book { code }).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let shelf_of = async |id: i64| {
        app.scope(async || Ok::<_, laravel::Error>(Book::query().find_or_fail(id).await?.shelf_id))
            .await
    };
    for (what, on) in [("attach", Some(1)), ("detach", None)] {
        app.post(format!("/admin/related/shelves/1/books/{what}"))
            .acting_as(&admin)
            .form([
                ("back", "/admin/shelves/1/edit"),
                ("records[]", "3"),
                ("_confirmed", "1"),
            ])
            .await;
        assert_eq!(shelf_of(3).await?, on, "{what}");
    }
    Ok(())
}
