//! A `TableData` named as a resource stops the start: its column manager's address and its
//! cookie would be the resource's. In a binary of its own: the clash stops every app built here.

mod support;

use navis::{Resource, Rows, Table, TableAsk, TableData};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name)
    }
}

#[derive(Clone, Debug, navis::TableRow)]
pub struct Line {
    #[table_row(key)]
    pub id: String,
}

/// Products from another shop, under the same name.
pub mod shop {
    use super::*;

    pub struct Products;

    #[navis::table_data]
    impl TableData for Products {
        type Row = Line;
        type Narrow = ();

        fn table(table: Table<Products>) -> Table<Products> {
            table.column(Line::id)
        }

        async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Line>> {
            Ok(Rows::more(Vec::new(), false))
        }
    }
}

#[tokio::test]
#[should_panic(expected = "Navis: a `TableData` and a resource are both named `products`")]
async fn a_data_named_as_a_resource_stops_the_application() {
    let _ = support::app(sqlite()).await;
}
