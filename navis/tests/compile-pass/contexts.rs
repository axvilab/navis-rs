// Each handler takes the context that fits where it runs, beside the framework's extractors and a
// plugin's extractor written for some places only.
use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::model::model;
use laravel::prelude::Inject;
use navis::state::InRowAction;
use navis::{
    Action, Actions, Done, Filled, InputForm, Operation, Page, PageContext, RecordContext, Resource, Values,
};
use serde::Serialize;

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

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    pub text: String,
}

pub struct Mailer;

/// A plugin's extractor that makes sense only in a row action.
pub struct Stamp;

impl<M> FromRequestParts<InRowAction<M>> for Stamp {
    type Rejection = laravel::Error;

    async fn from_request_parts(_parts: &mut Parts, _state: &InRowAction<M>) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::new("restock")
                    .allowed(|cx: &PageContext<User>, _product: &Product| cx.lang() == "en")
                    .run(async |cx: RecordContext<User, Product>, _stamp: Stamp, _mailer: Inject<Mailer>| {
                        Ok(Done::notice(cx.record().name.clone()))
                    }),
            )
            .bulk(
                Action::new("archive")
                    .run_many(async |cx: PageContext<User>, _products: Vec<Product>| Ok(Done::notice(cx.text("Archived")))),
            )
    }

    async fn allowed(_cx: &PageContext<User>, _operation: Operation<'_, Product>) -> bool {
        true
    }

    async fn create(_cx: PageContext<User>, _mailer: Inject<Mailer>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "name": "Lamp" }))
    }

    async fn edit(cx: RecordContext<User, Product>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "name": cx.record().name }))
    }

    async fn destroy(_cx: RecordContext<User, Product>, product: Product) -> navis::Result<()> {
        product.delete().await
    }
}

/// A field's action takes the page's context; the record comes by position.
fn suggest() -> impl navis::FieldAction<Product> {
    Action::new("suggest").run_form(
        async |cx: PageContext<User>, _product: Option<Product>, _form: Values<Product>| {
            Ok(Filled::set(Product::name, cx.text("Lamp")))
        },
    )
}

#[navis::page(slug = "report")]
async fn report(cx: PageContext<User>, _mailer: Inject<Mailer>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Report")).add(InputForm::new().run(save_note)))
}

#[navis::page(resource = Products, slug = "label")]
async fn label(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().name.clone()).add(InputForm::new().run(print_label)))
}

async fn save_note(_cx: PageContext<User>, _note: Note) -> navis::Result<Done> {
    Ok(Done::notice("Saved"))
}

/// A page form's handler on a record's page takes the page's record.
async fn print_label(cx: RecordContext<User, Product>, _note: Note) -> navis::Result<Done> {
    Ok(Done::notice(cx.record().name.clone()))
}

fn main() {
    let _ = suggest;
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
