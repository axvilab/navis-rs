//! What each carrier charges to send a parcel: a rate card that comes as a list, not as records,
//! shown whole by the panel.

use laravel::Enum;
use laravel::routing::Params;
use navis::block::{DataTable, Grid, Stat};
use navis::{
    AllRows, CanFilter, CanGroup, CanSearch, CanSort, CanTotal, Columns, Currency, Icon, Page, PageContext, PageSize,
    Rows, Table, TableAsk, TableData,
};
use serde::{Deserialize, Serialize};

use crate::admin;
use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Carrier {
    Post,
    Courier,
    Freight,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Domestic,
    Europe,
    World,
}

/// What a carrier charges for a parcel up to a weight, sent to a zone.
#[derive(Clone, Debug, navis::TableRow)]
pub struct Rate {
    #[table_row(key)]
    pub code: String,
    pub carrier: Carrier,
    pub zone: Zone,
    pub up_to_kg: f64,
    pub price_cents: i64,
    pub days: i64,
    pub tracked: bool,
}

/// The carriers' rate card.
#[derive(Default)]
pub struct ShippingRates;

#[navis::table_data]
impl TableData for ShippingRates {
    type Row = Rate;
    type Narrow = ();

    fn table(table: Table<ShippingRates>) -> Table<ShippingRates> {
        table
            .column(Rate::carrier)
            .badge()
            .searchable()
            .sortable()
            .column(Rate::zone)
            .searchable()
            .sortable()
            .column(Rate::up_to_kg)
            .label("Up to (kg)")
            .numeric(1)
            .sortable()
            .column(Rate::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .sortable()
            .footer_range()
            .column(Rate::days)
            .sortable()
            .footer_avg()
            .column(Rate::tracked)
            .footer_count()
            .filter(Rate::carrier)
            .filter(Rate::zone)
            .filter(Rate::price_cents)
            .filter(Rate::tracked)
            .group_rows_by(Rate::carrier)
            .group_rows_by(Rate::zone)
            .page_sizes([PageSize::Rows(10), PageSize::Rows(25)])
            .per_page(PageSize::Rows(10))
            .row_link(|rate: &Rate| String::from(navis::url::page_for::<shipping_rate>(rate.code.clone())))
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Rate>> {
        Ok(AllRows::new(rates()).rows(&ask))
    }
}

impl CanSearch for ShippingRates {}
impl CanSort for ShippingRates {}
impl CanFilter for ShippingRates {}
impl CanTotal for ShippingRates {}
impl CanGroup for ShippingRates {}

/// The rate card, as a carrier's price list would give it.
fn rates() -> Vec<Rate> {
    use Carrier::{Courier, Freight, Post};
    use Zone::{Domestic, Europe, World};
    let card = [
        (Post, Domestic, 2.0, 450, 3, false),
        (Post, Domestic, 10.0, 890, 3, true),
        (Post, Europe, 2.0, 1290, 7, true),
        (Post, Europe, 10.0, 2950, 7, true),
        (Post, World, 2.0, 2190, 14, true),
        (Courier, Domestic, 5.0, 1190, 1, true),
        (Courier, Domestic, 30.0, 2490, 1, true),
        (Courier, Europe, 5.0, 3990, 2, true),
        (Courier, Europe, 30.0, 7490, 3, true),
        (Courier, World, 5.0, 6990, 4, true),
        (Freight, Domestic, 500.0, 12900, 5, false),
        (Freight, Europe, 500.0, 39900, 9, true),
    ];
    card.into_iter()
        .zip(1..)
        .map(|((carrier, zone, up_to_kg, price_cents, days, tracked), number)| Rate {
            code: format!("R-{number:02}"),
            carrier,
            zone,
            up_to_kg,
            price_cents,
            days,
            tracked,
        })
        .collect()
}

/// The carriers' rates side by side, for anyone who packs an order.
#[navis::page(icon = Icon::Truck, group = admin::SALES, label = "Shipping rates")]
pub async fn shipping_rates(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Shipping rates")
        .description("What each carrier charges, by zone and weight")
        .add(DataTable::<ShippingRates>::new()))
}

/// One rate of the card, at `/admin/shipping-rate/{code}`: a page with a key, reached from the
/// table's rows, not from the menu.
#[navis::page(label = "Shipping rate")]
pub async fn shipping_rate(_cx: PageContext<User>, Params(code): Params<String>) -> navis::Result<Page> {
    let rate = rates()
        .into_iter()
        .find(|rate| rate.code == code)
        .ok_or_else(|| laravel::abort(404))?;
    let price = format!("${}.{:02}", rate.price_cents / 100, rate.price_cents % 100);
    Ok(Page::new(format!(
        "{:?} to {:?}, up to {} kg",
        rate.carrier, rate.zone, rate.up_to_kg
    ))
    .description(format!("Rate {}", rate.code))
    .add(
        Grid::new(Columns::Three)
            .add(Stat::new("Price", price).icon(Icon::Wallet))
            .add(Stat::new("Days", rate.days).icon(Icon::Clock))
            .add(Stat::new("Tracked", if rate.tracked { "Yes" } else { "No" }).icon(Icon::Truck)),
    ))
}
