// A page form's handler takes the form's input struct last: the form's fields are its fields.
use laravel::model::model;
use navis::{Done, InputForm, Page, PageContext};

#[model]
pub struct User {
    pub id: i64,
}

#[navis::page(slug = "settings")]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Settings")).add(InputForm::new().run(save)))
}

async fn save(_cx: PageContext<User>) -> navis::Result<Done> {
    Ok(Done::notice("Saved"))
}

fn main() {}
