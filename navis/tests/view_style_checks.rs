//! A record's page asked for as a disabled form needs a form: without one the application stops at
//! start. In a binary of its own: the resource below breaks every app built here.
mod support;

use navis::{RecordView, Resource, ViewStyle};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.style(ViewStyle::DisabledForm)
    }
}

#[tokio::test]
#[should_panic(expected = "Navis: `Products` shows its record's page as a disabled form")]
async fn a_disabled_form_without_a_form_stops_the_application() {
    let _ = support::app(sqlite()).await;
}
