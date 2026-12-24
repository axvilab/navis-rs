//! Records picked among many: a select that asks the server as one types, for one and for several.

use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::{Icon, Resource, Table};

#[model]
pub struct Town {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Town)]
#[validate(anyone)]
pub struct StoreTown {
    #[validate(required)]
    pub name: String,
}

pub struct Towns;

#[navis::resource(input = StoreTown)]
impl Resource for Towns {
    type Model = Town;
    const ICON: Icon = Icon::MapPin;

    fn table(table: Table<Town>) -> Table<Town> {
        table.column(Town::name).searchable().sortable()
    }
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub code: String,
    pub town_id: i64,
    #[belongs_to]
    pub town: BelongsTo<Town>,
    #[belongs_to_many]
    pub towns: BelongsToMany<Town>,
}

#[laravel::input(fills = Parcel)]
#[validate(anyone)]
pub struct StoreParcel {
    #[validate(required)]
    pub code: String,
    pub town_id: i64,
    #[fill(skip)]
    pub towns: Vec<i64>,
}

pub struct Parcels;

#[navis::resource(input = StoreParcel, relations(town), sync(towns))]
impl Resource for Parcels {
    type Model = Parcel;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table
            .empty_state("No parcel has come yet", "Add the first one, or import a list of them.")
            .column(Parcel::code)
            .searchable()
            .column(Parcel::town)
            .import_csv(navis::Import::new())
    }
}

/// The same parcels, imported by their codes: a row of one there is changes it.
pub struct KnownParcels;

#[navis::resource(input = StoreParcel, relations(town), sync(towns))]
impl Resource for KnownParcels {
    type Model = Parcel;
    const SLUG: Option<&'static str> = Some("known-parcels");
    const IN_MENU: bool = false;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        table
            .column(Parcel::code)
            .searchable()
            .column(Parcel::town)
            .import_csv(navis::Import::new().match_by(Parcel::code))
    }
}
