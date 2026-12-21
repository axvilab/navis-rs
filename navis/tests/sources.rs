//! Every reader of a table's rows answers the same address with the same table: the same rows in
//! the same order, the same pages, totals, footers, tabs and groups. The same parcels are read
//! from a model's records on SQLite and from memory through `AllRows`; another reader joins by
//! a line in `READERS`. `navis-duckdb` runs this file too, with its reader of DuckDB on.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, date};
use navis::block::DataTable;
use navis::{
    AllRows, CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Currency, Page, PageContext, PageSize,
    Resource, Rows, Table, TableAsk, TableData,
};
use serde::{Deserialize, Serialize};
use support::{User, sqlite};

/// Every reader of the parcels, by the address that shows their table.
const READERS: &[(&str, &str)] = &[
    ("the model's records on SQLite", "/admin/parcels"),
    ("AllRows", "/admin/parcels-in-memory"),
    #[cfg(navis_duckdb)]
    ("DuckDB", "/admin/parcels-in-duckdb"),
];

/// The addresses every reader answers alike: each part of a table alone, then together.
const CASES: &[&str] = &[
    "",
    "page=2",
    "page=3",
    "page=9",
    "per_page=50",
    // Sorted: empty values last whichever way, equal values by their keys.
    "sort=label",
    "sort=-label",
    "sort=carrier",
    "sort=-carrier",
    "sort=city",
    "sort=-city",
    "sort=weight",
    "sort=-weight",
    "sort=price_cents",
    "sort=-price_cents",
    "sort=cost",
    "sort=-cost&page=2",
    "sort=due_on",
    "sort=-due_on",
    "sort=sent_at",
    "sort=-sent_at",
    // Searched: text whatever its case, whole numbers equal, an enum's values by their words.
    "search=box",
    "search=BOX&sort=weight",
    "search=12",
    "search=expr",
    "search=of%20b",
    "search=50%25",
    "search=zzz",
    // Filtered by every built-in kind, with open ends.
    "label=crate",
    "label=BOX",
    "carrier=post,freight",
    "carrier=express",
    "weight=3..12",
    "weight=2.5..",
    "weight=..3.5",
    "weight=7",
    "price_cents=1.5..3.01",
    "price_cents=..2",
    "price_cents=1.995..",
    "cost=0.75..1.5",
    "cost=2.5..",
    "fragile=yes",
    "fragile=no",
    "due_on=2026-01-05..2026-01-06",
    "due_on=2026-01-10..",
    "due_on=..2026-01-05",
    // Moments by the days of the panel's clock, Kyiv's: a day starts at 22:00 UTC in winter.
    "sent_at=2026-01-05..2026-01-05",
    "sent_at=..2026-01-05",
    "sent_at=2026-01-06..",
    "packed_at=2026-01-05..2026-01-05",
    "packed_at=..2026-01-05",
    "sort=packed_at",
    // Tabs, and their numbers.
    "tab=heavy",
    "tab=heavy&sort=-weight",
    "tab=heavy&search=crate",
    "tab=heavy&fragile=yes",
    // Groups: by value, empty last; dates and days newest first; the group's own sort turns them.
    "group=carrier",
    "group=carrier&sort=-carrier",
    "group=carrier&sort=weight",
    "group=carrier&page=2",
    "group=city",
    "group=city&sort=-city",
    "group=fragile",
    "group=due_on",
    "group=sent_at",
    "group=sent_at&sort=sent_at",
    // All at once.
    "search=crate&carrier=freight&sort=-weight&per_page=50",
    "tab=heavy&group=carrier&sort=cost&weight=7..",
    "search=o&cost=..2.5&group=city&sort=-label&page=2",
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Carrier {
    Post,
    Express,
    Freight,
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub label: String,
    pub carrier: Carrier,
    pub city: Option<String>,
    pub weight: i64,
    pub price_cents: i64,
    pub cost: f64,
    pub fragile: bool,
    pub due_on: Option<Date>,
    pub sent_at: Timestamp,
    pub packed_at: DateTime,
}

/// The same parcel as the application holds it in memory, or reads it from DuckDB.
#[derive(Clone, Debug, navis::TableRow)]
#[cfg_attr(navis_duckdb, derive(laravel_duckdb::FromRow))]
pub struct Item {
    #[table_row(key)]
    pub id: i64,
    pub label: String,
    pub carrier: Carrier,
    pub city: Option<String>,
    pub weight: i64,
    pub price_cents: i64,
    pub cost: f64,
    pub fragile: bool,
    pub due_on: Option<Date>,
    pub sent_at: Timestamp,
    pub packed_at: DateTime,
}

/// The parcels every reader reads, the keys from 1 on.
fn parcels() -> Vec<Item> {
    let rows = [
        (
            "Box of bolts",
            Carrier::Post,
            Some("Kyiv"),
            3,
            1250,
            1.25,
            false,
            Some((1, 5)),
            "2026-01-04T21:30:00Z",
        ),
        (
            "box of nails",
            Carrier::Express,
            None,
            12,
            300,
            2.5,
            true,
            None,
            "2026-01-04T22:30:00Z",
        ),
        (
            "Crate 12",
            Carrier::Freight,
            Some("Lviv"),
            12,
            15000,
            0.75,
            false,
            Some((1, 10)),
            "2026-01-05T10:00:00Z",
        ),
        (
            "Envelope",
            Carrier::Post,
            Some("kyiv"),
            1,
            150,
            0.5,
            false,
            Some((1, 5)),
            "2026-01-05T21:59:59Z",
        ),
        (
            "Pallet",
            Carrier::Freight,
            None,
            120,
            99999,
            10.0,
            true,
            Some((1, 12)),
            "2026-01-05T22:00:00Z",
        ),
        (
            "BOX 7",
            Carrier::Express,
            Some("Odesa"),
            7,
            199,
            1.25,
            false,
            None,
            "2026-01-06T12:00:00Z",
        ),
        (
            "Tube",
            Carrier::Post,
            Some("Lviv"),
            2,
            301,
            2.5,
            true,
            Some((1, 10)),
            "2026-01-07T08:00:00Z",
        ),
        (
            "Crate 3",
            Carrier::Freight,
            Some("Kyiv"),
            3,
            2000,
            0.75,
            false,
            Some((1, 6)),
            "2026-01-07T09:00:00Z",
        ),
        (
            "Letter 120",
            Carrier::Post,
            None,
            0,
            100,
            0.25,
            false,
            None,
            "2026-01-08T09:00:00Z",
        ),
        (
            "Bag 50%",
            Carrier::Express,
            Some("Odesa"),
            7,
            450,
            1.5,
            true,
            Some((1, 5)),
            "2026-01-08T10:00:00Z",
        ),
        (
            "Drum",
            Carrier::Freight,
            Some("Lviv"),
            40,
            7000,
            4.0,
            false,
            Some((1, 6)),
            "2026-01-09T10:00:00Z",
        ),
    ];
    rows.into_iter()
        .zip(1..)
        .map(
            |((label, carrier, city, weight, price_cents, cost, fragile, due_on, sent_at), id)| Item {
                id,
                label: label.to_owned(),
                carrier,
                city: city.map(str::to_owned),
                weight,
                price_cents,
                cost,
                fragile,
                due_on: due_on.map(|(month, day)| date(2026, month, day)),
                sent_at: sent_at.parse().unwrap(),
                packed_at: sent_at.trim_end_matches('Z').parse().unwrap(),
            },
        )
        .collect()
}

/// The one table every reader shows, `$heavy` keeping the heavy parcels as the reader's tabs
/// keep rows.
macro_rules! parcel_table {
    ($table:expr, $row:ident, $heavy:expr) => {
        $table
            .column($row::label)
            .searchable()
            .sortable()
            .column($row::carrier)
            .badge()
            .searchable()
            .sortable()
            .column($row::city)
            .searchable()
            .sortable()
            .footer_count()
            .column($row::weight)
            .searchable()
            .sortable()
            .footer_sum()
            .footer_avg()
            .column($row::price_cents)
            .money_minor(Currency::USD)
            .sortable()
            .footer_sum()
            .column($row::cost)
            .sortable()
            .footer_avg()
            .footer_range()
            .column($row::fragile)
            .footer_count()
            .column($row::due_on)
            .sortable()
            .footer_range()
            .column($row::sent_at)
            .sortable()
            .column($row::packed_at)
            .sortable()
            .filter($row::label)
            .filter($row::carrier)
            .filter($row::weight)
            .filter($row::price_cents)
            .filter($row::cost)
            .filter($row::fragile)
            .filter($row::due_on)
            .filter($row::sent_at)
            .filter($row::packed_at)
            .group_rows_by($row::carrier)
            .group_rows_by($row::city)
            .group_rows_by($row::fragile)
            .group_rows_by($row::due_on)
            .group_rows_by($row::sent_at)
            .tab("Heavy", $heavy)
            .page_sizes([PageSize::Rows(4), PageSize::Rows(50)])
            .per_page(PageSize::Rows(4))
    };
}

/// The parcels as a model's records.
pub struct Parcels;

#[navis::resource]
impl Resource for Parcels {
    type Model = Parcel;

    fn table(table: Table<Parcel>) -> Table<Parcel> {
        parcel_table!(table, Parcel, Parcel::weight.ge(10))
    }
}

/// What the tab of the parcels in memory keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept {
    Heavy,
}

/// The parcels in memory.
#[derive(Default)]
pub struct ParcelsInMemory;

#[navis::table_data]
impl TableData for ParcelsInMemory {
    type Row = Item;
    type Narrow = Kept;

    fn table(table: Table<ParcelsInMemory>) -> Table<ParcelsInMemory> {
        parcel_table!(table, Item, Kept::Heavy)
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Item>> {
        Ok(AllRows::new(of_tab(&ask)).rows(&ask))
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        Ok(Some(AllRows::new(of_tab(&ask)).count(&ask)))
    }
}

impl CanSearch for ParcelsInMemory {}
impl CanSort for ParcelsInMemory {}
impl CanFilter for ParcelsInMemory {}
impl CanTab for ParcelsInMemory {}
impl CanTotal for ParcelsInMemory {}
impl CanGroup for ParcelsInMemory {}

/// The parcels of the tab `ask` keeps to.
fn of_tab(ask: &TableAsk<'_, ParcelsInMemory>) -> Vec<Item> {
    let mut parcels = parcels();
    if ask.tab() == Some(&Kept::Heavy) {
        parcels.retain(|parcel| parcel.weight >= 10);
    }
    parcels
}

#[navis::page(label = "Parcels in memory")]
async fn parcels_in_memory(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Parcels in memory").add(DataTable::<ParcelsInMemory>::new()))
}

/// The application with the parcels stored as records.
async fn depot(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    #[cfg(not(navis_duckdb))]
    let (app, admin, _) = support::app_with(connection, |panel| panel).await?;
    #[cfg(navis_duckdb)]
    let (app, admin, _) = in_duckdb::app(connection).await?;
    app.scope(async || {
        db::transaction(async |tx| {
            tx.schema()
                .create("parcels", |table| {
                    table.id();
                    table.string("label");
                    table.string("carrier");
                    table.string("city").nullable();
                    table.big_integer("weight");
                    table.big_integer("price_cents");
                    table.double("cost");
                    table.boolean("fragile");
                    table.date("due_on").nullable();
                    table.timestamp("sent_at");
                    table.date_time("packed_at");
                })
                .await
        })
        .await?;
        for parcel in parcels() {
            create!(Parcel {
                label: parcel.label,
                carrier: parcel.carrier,
                city: parcel.city,
                weight: parcel.weight,
                price_cents: parcel.price_cents,
                cost: parcel.cost,
                fragile: parcel.fragile,
                due_on: parcel.due_on,
                sent_at: parcel.sent_at,
                packed_at: parcel.packed_at,
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

/// The parcels in DuckDB, read through `navis-duckdb`.
#[cfg(navis_duckdb)]
mod in_duckdb {
    use laravel_duckdb::{self as duck, Decode, Encode, Param, RegistersDuckDb};
    use navis_duckdb::Sql;

    use super::*;

    impl Encode for Carrier {
        fn encode(&self) -> Param {
            serde_json::to_value(self)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .encode()
        }
    }

    impl Decode for Carrier {
        fn decode(row: &duck::Row, index: usize) -> duck::Result<Self> {
            let text = String::decode(row, index)?;
            serde_json::from_value(serde_json::Value::String(text.clone())).map_err(|_| duck::Error::Decode {
                column: index.to_string(),
                message: format!("`{text}` isn't a carrier"),
            })
        }
    }

    /// The parcels in DuckDB.
    #[derive(Default)]
    pub struct ParcelsInDuckdb;

    #[navis::table_data]
    impl TableData for ParcelsInDuckdb {
        type Row = Item;
        type Narrow = Sql;

        fn table(table: Table<ParcelsInDuckdb>) -> Table<ParcelsInDuckdb> {
            parcel_table!(table, Item, "weight >= 10")
        }

        async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Item>> {
            navis_duckdb::rows(&ask, "SELECT * FROM parcels").await
        }

        async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
            navis_duckdb::count(&ask, "SELECT * FROM parcels").await.map(Some)
        }
    }

    impl CanSearch for ParcelsInDuckdb {}
    impl CanSort for ParcelsInDuckdb {}
    impl CanFilter for ParcelsInDuckdb {}
    impl CanTab for ParcelsInDuckdb {}
    impl CanTotal for ParcelsInDuckdb {}
    impl CanGroup for ParcelsInDuckdb {}

    #[navis::page(label = "Parcels in DuckDB")]
    async fn parcels_in_duckdb(_cx: PageContext<User>) -> navis::Result<Page> {
        Ok(Page::new("Parcels in DuckDB").add(DataTable::<ParcelsInDuckdb>::new()))
    }

    /// The application with DuckDB in memory, holding the parcels as well.
    pub async fn app(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
        let (app, admin, customer) = support::app_extended(
            connection,
            |panel| panel,
            |_| {},
            |_| {},
            |_| {},
            RegistersDuckDb::refresh_duckdb,
        )
        .await?;
        app.scope(async || {
            duck::query!(
                "CREATE TABLE parcels (id BIGINT PRIMARY KEY, label VARCHAR NOT NULL, carrier VARCHAR NOT NULL,
                 city VARCHAR, weight BIGINT NOT NULL, price_cents BIGINT NOT NULL, cost DOUBLE NOT NULL,
                 fragile BOOLEAN NOT NULL, due_on DATE, sent_at TIMESTAMP NOT NULL, packed_at TIMESTAMP NOT NULL)"
            )
            .statement()
            .await?;
            for parcel in parcels() {
                let Item {
                    id,
                    label,
                    carrier,
                    city,
                    weight,
                    price_cents,
                    cost,
                    fragile,
                    due_on,
                    sent_at,
                    packed_at,
                } = parcel;
                duck::query!(
                    "INSERT INTO parcels VALUES ({id}, {label}, {carrier}, {city}, {weight}, {price_cents}, {cost},
                     {fragile}, {due_on}, {sent_at}, {packed_at})"
                )
                .execute()
                .await?;
            }
            Ok::<_, laravel::Error>(())
        })
        .await?;
        Ok((app, admin, customer))
    }
}

/// What a reader's table shows, as far as every reader shows it.
#[derive(Debug, PartialEq)]
struct Shown {
    /// The rows' keys in order, each group's heading before its first row as `# heading`.
    rows: Vec<String>,
    /// "Showing 1 to 4 of 11 results".
    overview: String,
    /// The page shown, when there is more than one.
    page: Option<String>,
    /// The footers' words.
    footers: String,
    /// The tabs' words, with their numbers.
    tabs: String,
}

/// The text of `html` without its tags, each run of spaces as one.
fn words(html: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for ch in html.chars() {
        match ch {
            '<' => inside = true,
            '>' => {
                inside = false;
                text.push(' ');
            }
            _ if !inside => text.push(ch),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The part of `html` from the first `start` on, up to the `end` after it.
fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let Some((_, rest)) = html.split_once(start) else {
        return "";
    };
    rest.split_once(end).map_or(rest, |(part, _)| part)
}

/// A group's heading without what only some readers add to it: the rows it counts and its
/// footers, which a model's records work out of the whole group.
fn heading(row: &str) -> String {
    let name = between(row, "class=\"nv-rows-heading-name\">", "</div>");
    let name = name
        .split("<span class=\"nv-rows-heading-column\"")
        .next()
        .unwrap_or_default();
    // The number of rows comes last, in a badge of its own.
    let counted = name
        .rfind("<span class=\"nv-badge\"")
        .filter(|at| words(&name[*at..]).chars().all(|ch| ch.is_ascii_digit() || ch == ','));
    format!("# {}", words(&name[..counted.unwrap_or(name.len())]))
}

fn shown(html: &str) -> Shown {
    let body = between(html, "<tbody", "</tbody>");
    let rows = body
        .split("<tr")
        .skip(1)
        .map(|row| match row.split_once('>') {
            Some((head, _)) if head.contains("nv-rows-heading") => heading(row),
            _ => between(row, "data-key=\"", "\"").to_owned(),
        })
        .collect();
    Shown {
        rows,
        overview: words(between(html, "class=\"nv-pagination-overview\">", "</p>")),
        page: html.contains("nv-page is-current").then(|| {
            words(between(
                html,
                "class=\"nv-page is-current\" aria-current=\"page\">",
                "<",
            ))
        }),
        footers: words(between(html, "<tfoot", "</tfoot>")),
        tabs: words(between(
            between(html, "class=\"nv-tabs nv-list-tabs\"", "</nav>"),
            ">",
            "\u{0}",
        )),
    }
}

#[tokio::test]
async fn every_reader_answers_an_address_alike() -> laravel::Result<()> {
    let (app, admin) = depot(sqlite()).await?;
    let (reference, others) = READERS.split_first().unwrap();
    let mut differ = Vec::new();
    for case in CASES {
        let open = async |(_, path): &(&str, &str)| {
            let page = app.get(format!("{path}?{case}")).acting_as(&admin).await;
            page.assert_ok();
            shown(&page.text())
        };
        let expected = open(reference).await;
        assert!(
            !expected.rows.is_empty() || case.contains("zzz"),
            "{case}: {} shows no rows",
            reference.0
        );
        for other in others {
            let got = open(other).await;
            if got != expected {
                differ.push(format!(
                    "`?{case}`:\n  {}: {expected:?}\n  {}: {got:?}",
                    reference.0, other.0
                ));
            }
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {} addresses differ:\n{}",
        differ.len(),
        CASES.len(),
        differ.join("\n")
    );
    Ok(())
}

fn shown_page(page: &laravel::testing::TestResponse) -> Option<String> {
    shown(&page.text()).page
}

#[tokio::test]
async fn the_readers_show_the_whole_table() -> laravel::Result<()> {
    let (app, admin) = depot(sqlite()).await?;
    for (reader, path) in READERS {
        let page = app
            .get(format!("{path}?group=carrier&per_page=50"))
            .acting_as(&admin)
            .await;
        let shown = shown(&page.text());
        assert_eq!(
            shown.rows.len(),
            11 + 3,
            "{reader}: every parcel under one of three headings"
        );
        assert_eq!(shown.rows[..4], ["# Carrier Express", "10", "6", "2"], "{reader}");
        assert_eq!(shown.overview, "Showing 1 to 11 of 11 results", "{reader}");
        assert!(shown.footers.contains("Sum 207"), "{reader}: {}", shown.footers);
        assert_eq!(shown.tabs, "All 11 Heavy 4", "{reader}");
        let past = app.get(format!("{path}?page=9")).acting_as(&admin).await;
        assert_eq!(shown_page(&past), Some("3".to_owned()), "{reader}: the last page");
    }
    Ok(())
}
