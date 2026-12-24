//! The code of `docs/table/` and `docs/form/`.

use laravel::Enum;
use laravel::model::{BelongsTo, CreateBuilder, model};
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use navis::block::CodeLanguage;
use navis::{
    AfterSave, Color, Columns, Complete, Currency, Direction, Form, Icon, Import, PageContext, PageSize, Place,
    Resource, Table, Width, Window,
};
use serde::{Deserialize, Serialize};

use crate::start::Supplier;
use crate::user::User;

#[model]
pub struct Shipment {
    pub id: i64,
    pub number: String,
    pub supplier_id: i64,
    pub status: ShipmentStatus,
    pub port: String,
    pub crates: i32,
    pub total_cents: i64,
    pub sent_on: Option<Date>,
    pub is_insured: bool,
    pub notes: Option<String>,
    pub user_id: Option<i64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    #[belongs_to]
    pub supplier: BelongsTo<Supplier>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ShipmentStatus {
    Packing,
    AtSea,
    Delivered,
    Lost,
}

#[laravel::input(fills = Shipment)]
#[validate(anyone)]
pub struct StoreShipment {
    #[validate(required, max_length(20))]
    pub number: String,
    pub supplier_id: i64,
    pub status: ShipmentStatus,
    #[validate(required)]
    pub port: String,
    #[validate(min_value(1))]
    pub crates: i32,
    #[validate(min_value(0))]
    pub total_cents: i64,
    pub sent_on: Option<Date>,
    pub is_insured: bool,
    pub notes: Option<String>,
}

pub struct Shipments;

#[navis::resource(input = StoreShipment, relations(supplier))]
impl Resource for Shipments {
    type Model = Shipment;
    const ICON: Icon = Icon::Container;

    fn table(table: Table<Shipment>) -> Table<Shipment> {
        table
            .column(Shipment::number)
            .searchable()
            .sortable()
            .copyable()
            .helper(|shipment: &Shipment| format!("To {}", shipment.port))
            .column(Shipment::supplier)
            .column(Shipment::status)
            .badge()
            .color_for(ShipmentStatus::AtSea, Color::Info)
            .color_for(ShipmentStatus::Delivered, Color::Success)
            .color_for(ShipmentStatus::Lost, Color::Danger)
            .icon_for(ShipmentStatus::AtSea, Icon::Ship)
            .column(Shipment::crates)
            .editable()
            .column(Shipment::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .sortable()
            .footer_sum()
            .column(Shipment::sent_on)
            .sortable()
            .placeholder("Not yet")
            .column(Shipment::is_insured)
            .label("Insured")
            .hidden_by_default()
            .tab("On the way", Shipment::status.eq(ShipmentStatus::AtSea))
            .tab("Not sent", Shipment::sent_on.is_null())
            .filter(Shipment::status)
            .filter(Shipment::sent_on)
            .filter(Shipment::supplier)
            .group_rows_by(Shipment::status)
            .group_rows_by(Shipment::supplier)
            .default_sort(Shipment::number, Direction::Descending)
            .page_sizes([PageSize::Rows(20), PageSize::Rows(50), PageSize::All])
            .per_page(PageSize::Rows(20))
            .export_csv()
            .import_csv(Import::new().match_by(Shipment::number))
    }

    fn form(form: Form<Shipment>) -> Form<Shipment> {
        form.after_create(AfterSave::View)
            .section("Shipment")
            .description("What is sent, and who sends it.")
            .field(Shipment::number)
            .field(Shipment::supplier)
            .field(Shipment::status)
            .field(Shipment::port)
            .section("Cargo")
            .columns(Columns::Three)
            .field(Shipment::crates)
            .field(Shipment::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .field(Shipment::sent_on)
            .field(Shipment::is_insured)
            .label("Insured")
            .section("More")
            .collapsed()
            .field(Shipment::notes)
            .textarea()
            .wide()
    }

    async fn create(_cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "status": "packing", "crates": 1 }))
    }

    async fn store(
        cx: PageContext<User>,
        _input: &StoreShipment,
        create: CreateBuilder<Shipment>,
    ) -> navis::Result<Shipment> {
        create.set(Shipment::user_id, cx.user().id).await
    }
}

/// Colours from the row, and a fixed-width font.
#[allow(dead_code, reason = "the guide's example, checked by the compiler")]
fn marked(table: Table<Shipment>) -> Table<Shipment, impl Complete> {
    table
        .column(Shipment::number)
        .code(CodeLanguage::Text)
        .column(Shipment::crates)
        .badge()
        .color_by(|shipment: &Shipment| match shipment.crates {
            500.. => Color::Danger,
            100..500 => Color::Warning,
            _ => Color::Neutral,
        })
}

/// The same form in tabs, opened in a drawer.
pub struct TabbedShipments;

#[navis::resource(input = StoreShipment, relations(supplier))]
impl Resource for TabbedShipments {
    type Model = Shipment;
    const SLUG: Option<&'static str> = Some("tabbed-shipments");
    const IN_MENU: bool = false;

    fn table(table: Table<Shipment>) -> Table<Shipment> {
        table
            .tab("Not sent", Shipment::sent_on.is_null())
            .tab_using("Sent this week", async || {
                let week_ago = laravel::now().date() - 7.days();
                Ok(Shipment::sent_on.ge(week_ago))
            })
            .tab_using("Mine", async |cx: PageContext<User>| {
                Ok(Shipment::user_id.eq(cx.user().id))
            })
    }

    fn form(form: Form<Shipment>) -> Form<Shipment, impl Complete> {
        form.create_in(Place::Modal)
            .edit_in(Place::Drawer)
            .window(Window::new().icon(Icon::Container).width(Width::Wide))
            .tab("General")
            .icon(Icon::FileText)
            .field(Shipment::number)
            .field(Shipment::supplier)
            .field(Shipment::status)
            .field(Shipment::port)
            .tab("Cargo")
            .icon(Icon::Boxes)
            .field(Shipment::crates)
            .field(Shipment::total_cents)
            .field(Shipment::sent_on)
            .field(Shipment::is_insured)
            .field(Shipment::notes)
    }
}

/// The same form in steps.
pub struct SteppedShipments;

#[navis::resource(input = StoreShipment, relations(supplier))]
impl Resource for SteppedShipments {
    type Model = Shipment;
    const SLUG: Option<&'static str> = Some("stepped-shipments");
    const IN_MENU: bool = false;

    fn table(table: Table<Shipment>) -> Table<Shipment> {
        table.import_csv(Import::new()).without_saved_views()
    }

    fn form(form: Form<Shipment>) -> Form<Shipment, impl Complete> {
        form.step("Shipment")
            .description("What is sent, and who sends it.")
            .field(Shipment::number)
            .field(Shipment::supplier)
            .field(Shipment::status)
            .field(Shipment::port)
            .step("Cargo")
            .field(Shipment::crates)
            .field(Shipment::total_cents)
            .field(Shipment::sent_on)
            .field(Shipment::is_insured)
            .field(Shipment::notes)
    }
}

/// The carrier's list of what each shipment costs: it adds none.
pub struct ShipmentCosts;

#[navis::resource(input = StoreShipment, relations(supplier))]
impl Resource for ShipmentCosts {
    type Model = Shipment;
    const SLUG: Option<&'static str> = Some("shipment-costs");
    const IN_MENU: bool = false;

    fn table(table: Table<Shipment>) -> Table<Shipment> {
        table.import_csv(Import::new().match_by(Shipment::number).update_only())
    }
}
