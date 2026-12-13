//! A kind from outside the panel's crate, as a plugin writes one, shows a table's column and a
//! record page's detail as the built-in kinds do; a record page's details take the value-typed
//! options a table's columns take.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::Model;
use laravel::testing::prelude::*;
use navis::block::Badge;
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
use navis::record_view::SingleValueCursor;
use navis::table::ColumnCursor;
use navis::{Align, Color, Currency, Icon, RecordView, Resource, Table, WholeNumber};
use support::{Product, app, on_each_database, products};

/// A plugin's kind: a whole number in thousands, as a badge.
pub struct Thousands;

impl<T: WholeNumber> ColumnKind<T> for Thousands {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        let Some(number) = value.as_number() else {
            return CellContent::text(value.plain());
        };
        CellContent::badge(format!("{}k", cx.number(number / 1000.0, 1))).color(Color::Info)
    }

    fn align(&self) -> Align {
        Align::End
    }
}

/// A plugin's kind that shows a block: the value in a badge with an icon.
pub struct Tagged;

impl ColumnKind<String> for Tagged {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        CellContent::block(Badge::new(value.plain()).icon(Icon::Tag).color(Color::Success))
    }
}

/// The plugin's options, as a table's and a record page's own: `.thousands()`.
pub trait ThousandsColumns<T> {
    #[must_use]
    fn thousands(self) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: ColumnCursor<Value = T>, T> ThousandsColumns<T> for Table<M, C> {
    fn thousands(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(Thousands)
    }
}

impl<M: Model, C: SingleValueCursor<Value = T>, T> ThousandsColumns<T> for RecordView<M, C> {
    fn thousands(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(Thousands)
    }
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .column(Product::price_cents)
            .thousands()
            .column(Product::sku)
            .kind(Tagged)
            .column(Product::status)
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.detail(Product::name)
            .detail(Product::price_cents)
            .money_minor(Currency::USD)
            .detail(Product::sku)
            .kind(Tagged)
            .detail(Product::status)
            .badge()
            .detail(Product::released_on)
            .date()
    }
}

async fn a_plugins_kind_shows_a_column(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok()
        // 1099 cents in thousands, at the end of the cell, as the kind asks.
        .assert_see_in_order(&[
            "data-col=\"price_cents\" data-align=\"end\"",
            "<span class=\"nv-badge\" data-color=\"info\">1.1k</span>",
        ])
        // A block in the cell, drawn as the panel draws blocks.
        .assert_see_in_order(&["data-col=\"sku\"", "nv-badge", "SKU-001"])
        // A column without a kind shows its value as it is.
        .assert_see_in_order(&["data-col=\"status\"", "<span class=\"nv-cell-text\">active</span>"]);
    Ok(())
}

async fn a_record_pages_details_take_the_columns_kinds(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products/1").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("$10.99")
        .assert_dont_see("1.1k")
        .assert_see_in_order(&["SKU-001", "Active"])
        .assert_see("<span class=\"nv-badge\" data-color=\"gray\">Active</span>")
        .assert_see("Jan 5, 2026");
    Ok(())
}

on_each_database! {
    a_plugins_kind_shows_a_column => "navis_kinds_1",
    a_record_pages_details_take_the_columns_kinds => "navis_kinds_2",
}
