//! A kind from outside the panel's crate, as a plugin writes one, shows a table's column and a
//! record page's detail as the built-in kinds do; a record page's details take the value-typed
//! options a table's columns take. A plugin's filter kind narrows the list in its one query.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::{Condition, Expr};
use laravel::model::Model;
use laravel::testing::prelude::*;
use navis::block::Badge;
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind, FilterContext, FilterControl, FilterKind};
use navis::record_view::SingleValueCursor;
use navis::table::{ColumnCursor, FilterCursor};
use navis::{Align, Color, Currency, Icon, RecordView, Resource, Table, WholeNumber};
use support::{Product, QueryLog, app, on_each_database, products};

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

/// A plugin's filter kind: prices up to `cents`, or above them.
pub struct Cheap {
    cents: i64,
}

impl<T: WholeNumber> FilterKind<T> for Cheap {
    type Chosen = bool;

    fn read(&self, text: &str) -> Option<bool> {
        match text {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }

    fn write(&self, chosen: &bool) -> String {
        if *chosen { "yes" } else { "no" }.to_owned()
    }

    fn condition(&self, column: Expr, chosen: &bool, _: &FilterContext<'_>) -> Option<Condition> {
        Some(if *chosen {
            column.le(self.cents)
        } else {
            column.gt(self.cents)
        })
    }

    fn control(&self, chosen: Option<&bool>, _: &FilterContext<'_>) -> FilterControl {
        FilterControl::yes_no(chosen.copied())
    }

    fn chip(&self, chosen: &bool, cx: &FilterContext<'_>) -> String {
        format!(
            "{} {}",
            if *chosen { "Up to" } else { "Over" },
            cx.money(self.cents as f64 / 100.0, Currency::USD)
        )
    }
}

/// The plugin's filter option: `.cheap(cents)`.
pub trait CheapFilters<T> {
    #[must_use]
    fn cheap(self, cents: i64) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: FilterCursor<Value = T>, T> CheapFilters<T> for Table<M, C> {
    fn cheap(self, cents: i64) -> Self
    where
        T: WholeNumber,
    {
        self.kind(Cheap { cents })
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
            .filter(Product::price_cents)
            .cheap(2000)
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

async fn a_plugins_filter_kind_narrows_the_list(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/products").acting_as(&admin).await.assert_ok();
    let (all, plain) = log.count(app.get("/admin/products").acting_as(&admin)).await;
    all.assert_ok().assert_see("Product 03");
    let (page, filtered) = log
        .count(app.get("/admin/products?price_cents=yes").acting_as(&admin))
        .await;
    page.assert_ok()
        .assert_see("Product 01")
        .assert_dont_see("Product 02")
        .assert_dont_see("Product 03")
        // Its chip, in its words, and its form as the panel draws yes or no.
        .assert_see("<span class=\"nv-filter-value\">Up to $20.00</span>");
    let html = page.text();
    let radio = html
        .split("id=\"nv-filter-price_cents-yes\"")
        .nth(1)
        .and_then(|rest| rest.split('>').next());
    assert!(radio.is_some_and(|radio| radio.contains("checked")), "{radio:?}");
    // The condition is in the list's own queries: none more.
    assert_eq!(plain.len(), filtered.len(), "{filtered:#?}");
    assert!(
        filtered
            .iter()
            .all(|sql| sql.contains("price_cents") && sql.contains("<=")),
        "{filtered:#?}"
    );
    let over = app.get("/admin/products?price_cents=no").acting_as(&admin).await;
    over.assert_ok()
        .assert_dont_see("Product 01")
        .assert_see("Product 03")
        .assert_see("<span class=\"nv-filter-value\">Over $20.00</span>");
    // What the kind doesn't read sets nothing.
    app.get("/admin/products?price_cents=maybe")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Product 03")
        .assert_dont_see("class=\"nv-filter is-active\"");
    Ok(())
}

on_each_database! {
    a_plugins_filter_kind_narrows_the_list => "navis_kinds_3",
    a_plugins_kind_shows_a_column => "navis_kinds_1",
    a_record_pages_details_take_the_columns_kinds => "navis_kinds_2",
}
