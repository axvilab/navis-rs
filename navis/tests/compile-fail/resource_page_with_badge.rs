// A resource's page isn't in the menu, so it takes no badge.
use laravel::model::model;
use navis::block::Badge;
use navis::{Page, PageContext, Resource};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

#[navis::page(resource = Products, slug = "import", badge = waiting)]
async fn import(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Import"))
}

async fn waiting(_cx: PageContext<User>) -> navis::Result<Option<Badge>> {
    Ok(None)
}

fn main() {}
