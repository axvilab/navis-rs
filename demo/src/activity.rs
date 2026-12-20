//! What happened in the shop lately: orders placed and notes written, one table over rows the
//! page puts together itself, not a resource's records.

use laravel::Enum;
use laravel::time::Timestamp;
use navis::block::DataTable;
use navis::{
    CanFilter, CanSearch, CanSort, Currency, Direction, FilterValue, Icon, Page, PageContext, PageSize, Rows, Table,
    TableAsk, TableData,
};
use serde::{Deserialize, Serialize};

use crate::admin;
use crate::models::{Note, Order, User};

/// What a line of the activity is about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Happened {
    Order,
    Note,
}

/// One thing that happened.
#[derive(Clone, Debug, navis::TableRow)]
pub struct Event {
    #[table_row(key)]
    pub id: String,
    pub happened: Happened,
    pub what: String,
    pub total_cents: Option<i64>,
    pub at: Timestamp,
}

/// The orders and the notes, newest first, read whole: a shop of this size has few of them.
#[derive(Default)]
pub struct Activity;

#[navis::table_data]
impl TableData for Activity {
    type Row = Event;
    type Narrow = ();

    fn table(table: Table<Activity>) -> Table<Activity> {
        table
            .column(Event::happened)
            .label("What")
            .badge()
            .column(Event::what)
            .label("About")
            .searchable()
            .column(Event::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .sortable()
            .toggleable()
            .column(Event::at)
            .label("When")
            .since()
            .sortable()
            .filter(Event::happened)
            .default_sort(Event::at, Direction::Descending)
            .page_sizes([PageSize::Rows(10), PageSize::Rows(25)])
            .per_page(PageSize::Rows(10))
            .export_csv()
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Event>> {
        let mut events = events().await?;
        if let Some(search) = ask.search().map(str::to_lowercase) {
            events.retain(|event| event.what.to_lowercase().contains(&search));
        }
        if let Some(FilterValue::OneOf(kept)) = ask.filter(Event::happened) {
            events.retain(|event| kept.contains(&event.happened));
        }
        if let Some((column, direction)) = ask.sort() {
            events.sort_by(|a, b| {
                let order = match column {
                    "total_cents" => a.total_cents.cmp(&b.total_cents),
                    _ => a.at.cmp(&b.at),
                };
                if direction == Direction::Descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        let total = events.len() as u64;
        let skip = usize::try_from(ask.offset()).unwrap_or(usize::MAX);
        let take = usize::try_from(ask.limit()).unwrap_or(usize::MAX);
        Ok(Rows::counted(events.into_iter().skip(skip).take(take).collect(), total))
    }
}

impl CanSearch for Activity {}
impl CanSort for Activity {}
impl CanFilter for Activity {}

/// Every order placed and every note written.
async fn events() -> navis::Result<Vec<Event>> {
    let orders = Order::query().get().await?.into_iter().map(|order| Event {
        id: format!("order-{}", order.id),
        happened: Happened::Order,
        what: format!("Order {}", order.number),
        total_cents: Some(order.total_cents),
        at: order.placed_at,
    });
    let notes = Note::query().get().await?.into_iter().map(|note| Event {
        id: format!("note-{}", note.id),
        happened: Happened::Note,
        what: note.body,
        total_cents: None,
        at: note.created_at.unwrap_or(Timestamp::UNIX_EPOCH),
    });
    Ok(orders.chain(notes).collect())
}

/// The shop's latest orders and notes, for the admins, searched, filtered and sorted as any list.
#[navis::page(icon = Icon::Activity, group = admin::SALES, label = "Recent activity", allowed = admins)]
pub async fn activity(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Recent activity")
        .description("Orders placed and notes written, newest first")
        .add(DataTable::<Activity>::new()))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}
