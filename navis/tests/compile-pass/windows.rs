// A window goes on an action that asks for something, on a form and on a record, and the chain
// goes on after it.
#![allow(dead_code)]
use laravel::model::model;
use navis::{Action, Done, Form, Icon, Length, Place, RecordContext, RecordView, Width, Window};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub quantity: i64,
}

fn main() {
    let _ = Action::<Product>::new("restock")
        .description("Counted on arrival.")
        .run(async |_: RecordContext<User, Product>, _: Restock| Ok(Done::notice("Restocked")))
        .window(Window::new().heading("Restock :title").width(Length::rem(30.0)))
        .open_in(Place::Drawer)
        .on_record();
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

fn form(form: Form<Product>) -> Form<Product, impl navis::form::Complete> {
    form.window(Window::new().width(Width::Wide).icon(Icon::Package).sticky_footer())
        .field(Product::name)
}

fn view(view: RecordView<Product>) -> RecordView<Product, impl navis::record_view::Complete> {
    view.window(Window::new().description("A :label.")).detail(Product::name)
}
