// A field's action gets the record being edited by position, `Option<Product>`, none in the
// form for a new record: a record's context doesn't fit.
use laravel::model::model;
use navis::{Action, Filled, RecordContext, Values};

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

fn main() {
    let _ = Action::<Product>::new("suggest").run_form(
        async |_cx: RecordContext<User, Product>, _product: Option<Product>, _form: Values<Product>| {
            Ok(Filled::set(Product::name, "Lamp".to_owned()))
        },
    );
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
