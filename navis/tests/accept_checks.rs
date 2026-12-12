//! A kind of file that is neither a MIME type nor an extension would be written into the page as
//! it is and offer nothing, so the application doesn't start. In a binary of its own: the resource
//! below breaks every app built here.

mod support;

use laravel::http::UploadedFile;
use navis::{FileKind, Form, Resource};
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreProduct {
    pub name: String,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
}

pub struct Products;

#[navis::resource(input = StoreProduct, files(photo))]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(StoreProduct::photo).accept(FileKind::custom("pdf"))
    }
}

#[tokio::test]
#[should_panic(expected = "offers `pdf` on `photo`, which is neither a MIME type")]
async fn a_kind_of_file_that_is_no_type_stops_the_application() {
    let _ = support::app(sqlite()).await;
}
