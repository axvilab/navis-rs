//! Rows in a parent's form know the relations of their own resource when a plugin brings it: a row
//! picks its record by name, as in an application's own resource.
mod support;

use laravel::foundation::ServiceProvider;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use navis::{Extension, Plugin, Resource};
use support::{User, app_with, sqlite};

#[model]
pub struct Basket {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub picks: HasMany<Pick>,
}

#[model]
pub struct Pick {
    pub id: i64,
    pub basket_id: i64,
    pub fruit_id: i64,
    #[belongs_to]
    pub fruit: BelongsTo<Fruit>,
}

#[model]
pub struct Fruit {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Pick)]
#[derive(navis::Fields)]
pub struct StorePick {
    #[fill(skip)]
    pub id: Option<i64>,
    pub fruit_id: i64,
}

#[laravel::input(fills = Basket)]
#[validate(anyone)]
pub struct StoreBasket {
    #[validate(required)]
    pub name: String,
    #[fill(skip)]
    pub picks: Vec<StorePick>,
}

pub struct Baskets;

#[navis::resource(plugin, input = StoreBasket, rows(picks))]
impl Resource for Baskets {
    type Model = Basket;
}

pub struct Picks;

#[navis::resource(plugin, relations(fruit))]
impl Resource for Picks {
    type Model = Pick;
}

pub struct Fruits;

#[navis::resource(plugin)]
impl Resource for Fruits {
    type Model = Fruit;
}

pub struct Market;

impl ServiceProvider for Market {}

impl Plugin<User> for Market {
    const NAME: &'static str = "navis-market";

    fn extend(&self, panel: Extension<User>) -> Extension<User> {
        panel.resource::<Baskets>().resource::<Picks>().resource::<Fruits>()
    }
}

#[tokio::test]
async fn a_row_picks_a_record_by_its_name() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.plugin(Market)).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("baskets", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("picks", |table| {
                    table.id();
                    table.big_integer("basket_id");
                    table.big_integer("fruit_id");
                })
                .await?;
            tx.schema()
                .create("fruits", |table| {
                    table.id();
                    table.string("name");
                })
                .await
        })
        .await?;
        let quince = create!(Fruit { name: "Quince" }).await?;
        let basket = create!(Basket { name: "Autumn" }).await?;
        create!(Pick {
            basket_id: basket.id,
            fruit_id: quince.id
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    let page = app.get("/admin/baskets/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("Quince");
    Ok(())
}
