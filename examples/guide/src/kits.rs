//! The code of `docs/fields/{files,lists,records}.md`.

use std::collections::BTreeMap;

use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use navis::{FileKind, Form, Icon, Resource, SplitKey, Table};
use serde::Serialize;

use crate::start::Supplier;

#[model]
pub struct Kit {
    pub id: i64,
    pub name: String,
    pub supplier_id: i64,
    pub photo: Option<String>,
    pub gallery: Option<Json<Vec<String>>>,
    pub tags: Json<Vec<String>>,
    pub contents: Json<Vec<KitItem>>,
    pub specs: Json<BTreeMap<String, String>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    #[belongs_to]
    pub supplier: BelongsTo<Supplier>,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct KitItem {
    #[validate(required, max_length(60))]
    pub item: String,
    #[validate(min_value(1))]
    pub quantity: i64,
    pub spare: bool,
}

#[laravel::input(fills = Kit)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreKit {
    #[validate(required)]
    pub name: String,
    pub supplier_id: i64,
    #[fill(skip)]
    #[validate(image, max_kilobytes(4096))]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    #[validate(max_items(8), each(image, max_kilobytes(4096)))]
    pub gallery: Vec<UploadedFile>,
    #[validate(max_items(8), distinct, each(max_length(24)))]
    pub tags: Vec<String>,
    #[validate(max_items(20))]
    pub contents: Vec<KitItem>,
    #[validate(each(max_length(60)))]
    pub specs: BTreeMap<String, String>,
}

pub struct Kits;

#[navis::resource(input = StoreKit, files(photo, gallery), relations(supplier))]
impl Resource for Kits {
    type Model = Kit;
    const ICON: Icon = Icon::Boxes;

    fn table(table: Table<Kit>) -> Table<Kit> {
        table.column(Kit::photo).image().column(Kit::name).column(Kit::supplier)
    }

    fn form(form: Form<Kit>) -> Form<Kit> {
        form.field(Kit::name)
            .field(Kit::supplier)
            .options(|suppliers| suppliers.filter(Supplier::is_active.eq(true)))
            .creatable(true)
            .editable(true)
            .field(StoreKit::photo)
            .accept(FileKind::Image)
            .directory("kits")
            .field(StoreKit::gallery)
            .accept(FileKind::Image)
            .field(Kit::tags)
            .field(Kit::contents)
            .field(Kit::specs)
    }
}

/// The tags as phrases, which may hold commas.
pub fn phrases(form: Form<Kit>) -> impl Sized {
    form.field(Kit::tags).split_keys([SplitKey::Text(";;")])
}
