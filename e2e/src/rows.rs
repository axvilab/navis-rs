//! One list with everything a table does.

use laravel::model::model;
use laravel::time::civil::Date;
use navis::{Currency, Direction, Icon, Import, PageSize, Resource, Table};

use crate::fields::Kind;

#[model]
pub struct Entry {
    pub id: i64,
    pub number: String,
    pub kind: Kind,
    pub quantity: i32,
    pub amount_cents: i64,
    pub sent_on: Option<Date>,
    pub is_paid: bool,
}

#[laravel::input(fills = Entry)]
#[validate(anyone)]
pub struct StoreEntry {
    #[validate(required)]
    pub number: String,
    pub kind: Kind,
    #[validate(between(0, 99))]
    pub quantity: i32,
    pub amount_cents: i64,
    pub sent_on: Option<Date>,
    pub is_paid: bool,
}

pub struct Entries;

#[navis::resource(input = StoreEntry)]
impl Resource for Entries {
    type Model = Entry;
    const ICON: Icon = Icon::ListChecks;

    fn table(table: Table<Entry>) -> Table<Entry> {
        table
            .column(Entry::number)
            .searchable()
            .sortable()
            .copyable()
            .column(Entry::kind)
            .badge()
            .column(Entry::quantity)
            .editable()
            .column(Entry::amount_cents)
            .label("Amount")
            .money_minor(Currency::USD)
            .sortable()
            .footer_sum()
            .column(Entry::sent_on)
            .column(Entry::is_paid)
            .label("Paid")
            .hidden_by_default()
            .tab("Not sent", Entry::sent_on.is_null())
            .filter(Entry::kind)
            .filter(Entry::sent_on)
            .group_rows_by(Entry::kind)
            .default_sort(Entry::number, Direction::Ascending)
            .page_sizes([PageSize::Rows(20), PageSize::Rows(50)])
            .per_page(PageSize::Rows(20))
            .export_csv()
            .import_csv(Import::new())
    }
}
