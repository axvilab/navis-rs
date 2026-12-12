// `submit = ..` on a page is deprecated: the form carries its handler, `.run(save)`.
#![deny(deprecated)]
use laravel::model::model;
use navis::{Done, InputForm, Page, PageContext};

#[model]
pub struct User {
    pub id: i64,
}

#[laravel::input]
#[validate(anyone)]
pub struct Settings {
    pub site_name: String,
}

#[navis::page(slug = "settings", submit = save)]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Settings")).add(InputForm::<Settings>::new()))
}

async fn save(_cx: PageContext<User>, _input: Settings) -> navis::Result<Done> {
    Ok(Done::notice("Saved"))
}

fn main() {}
