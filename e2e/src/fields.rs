//! One form with a field of each kind.

use std::collections::BTreeMap;

use laravel::Enum;
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use navis::{Currency, FileKind, Form, Icon, Import, Relations, Resource, Table};
use serde::{Deserialize, Serialize};

use crate::work::Task;

#[model]
pub struct Harbor {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tasks: HasMany<Task>,
}

#[laravel::input(fills = Harbor)]
#[validate(anyone)]
pub struct StoreHarbor {
    #[validate(required)]
    pub name: String,
}

pub struct Harbors;

#[navis::resource(input = StoreHarbor, relations(tasks))]
impl Resource for Harbors {
    type Model = Harbor;
    const ICON: Icon = Icon::Ship;

    fn table(table: Table<Harbor>) -> Table<Harbor> {
        table.column(Harbor::name).searchable()
    }

    fn relations(relations: Relations<Harbor>) -> Relations<Harbor> {
        relations.list(Harbor::tasks).attachable()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Rope,
    Anchor,
    Compass,
}

#[model]
pub struct Sample {
    pub id: i64,
    pub name: String,
    pub notes: Option<String>,
    pub report: Option<String>,
    pub quantity: i32,
    pub price_cents: i64,
    pub made_on: Option<Date>,
    pub opens_at: Option<Time>,
    pub checked_at: Option<Timestamp>,
    pub is_ready: bool,
    pub kind: Kind,
    pub shade: Kind,
    pub way: Kind,
    pub marks: Json<Vec<Kind>>,
    pub harbor_id: Option<i64>,
    pub photo: Option<String>,
    pub tags: Json<Vec<String>>,
    pub items: Json<Vec<Item>>,
    pub specs: Json<BTreeMap<String, String>>,
    #[belongs_to]
    pub harbor: BelongsTo<Option<Harbor>>,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct Item {
    #[validate(required)]
    pub item: String,
    #[validate(min_value(1))]
    pub quantity: i64,
}

#[laravel::input(fills = Sample)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreSample {
    #[validate(required, max_length(40))]
    pub name: String,
    pub notes: Option<String>,
    pub report: Option<String>,
    #[validate(between(1, 40))]
    pub quantity: i32,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub made_on: Option<Date>,
    pub opens_at: Option<Time>,
    pub checked_at: Option<Timestamp>,
    pub is_ready: bool,
    pub kind: Kind,
    pub shade: Kind,
    pub way: Kind,
    pub marks: Vec<Kind>,
    pub harbor_id: Option<i64>,
    #[fill(skip)]
    #[validate(image)]
    pub photo: Option<UploadedFile>,
    pub tags: Vec<String>,
    pub items: Vec<Item>,
    pub specs: BTreeMap<String, String>,
}

pub struct Samples;

#[navis::resource(input = StoreSample, files(photo), relations(harbor))]
impl Resource for Samples {
    type Model = Sample;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Sample>) -> Table<Sample> {
        table.import_csv(Import::new()).column(Sample::name).searchable()
    }

    fn form(form: Form<Sample>) -> Form<Sample> {
        form.field(Sample::notes)
            .textarea()
            .field(Sample::report)
            .markdown()
            .field(Sample::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .field(Sample::kind)
            .searchable()
            .field(Sample::shade)
            .buttons()
            .field(Sample::way)
            .radio()
            .field(Sample::harbor)
            .creatable(true)
            .field(StoreSample::photo)
            .accept(FileKind::Image)
    }
}
