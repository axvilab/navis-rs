//! A relation's column that shows a column of the related record shows it as any column shows
//! its value: money, moments on the panel's clock, an enum's words with the icons and colours the
//! related resource gives them, booleans. Its search finds an enum by its words. A cell leads to
//! the related record's form only when the user may change that record, and the columns of
//! relations to one resource read their records with one query.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use navis::{Color, Currency, Icon, Language, Resource, Table};
use support::{QueryLog, User, app_with, assert_queries, on_each_database};

/// A sailor's rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    Captain,
    Boatswain,
    Deckhand,
}

#[model]
pub struct Sailor {
    pub id: i64,
    pub name: String,
    pub rank: Rank,
    pub wage_cents: i64,
    pub on_duty: bool,
    pub joined_at: Timestamp,
}

#[laravel::input(fills = Sailor)]
#[validate(anyone)]
pub struct StoreSailor {
    #[validate(required)]
    pub name: String,
    pub rank: Rank,
}

/// A sailor off duty is nobody's to change.
pub struct SailorPolicy;

#[laravel::auth::policy]
impl SailorPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, sailor: &Sailor) -> bool {
        sailor.on_duty
    }
    pub fn update(_user: &User, sailor: &Sailor) -> bool {
        sailor.on_duty
    }
    pub fn delete(_user: &User, _sailor: &Sailor) -> bool {
        true
    }
}

pub struct Sailors;

#[navis::resource(input = StoreSailor, policy = SailorPolicy)]
impl Resource for Sailors {
    type Model = Sailor;

    fn table(table: Table<Sailor>) -> Table<Sailor> {
        table
            .column(Sailor::name)
            .column(Sailor::rank)
            .badge()
            .color(Rank::Captain, Color::Success)
            .icon_for(Rank::Captain, Icon::Anchor)
    }
}

/// A watch on deck: four sailors, each a column showing another of their columns.
#[model]
pub struct Watch {
    pub id: i64,
    pub lead_id: i64,
    pub mate_id: i64,
    pub cook_id: i64,
    pub relief_id: i64,
    #[belongs_to(foreign_key = "lead_id")]
    pub lead: BelongsTo<Sailor>,
    #[belongs_to(foreign_key = "mate_id")]
    pub mate: BelongsTo<Sailor>,
    #[belongs_to(foreign_key = "cook_id")]
    pub cook: BelongsTo<Sailor>,
    #[belongs_to(foreign_key = "relief_id")]
    pub relief: BelongsTo<Sailor>,
}

pub struct Watches;

#[navis::resource(relations(lead, mate, cook, relief))]
impl Resource for Watches {
    type Model = Watch;

    fn table(table: Table<Watch>) -> Table<Watch> {
        table
            .column(Watch::id)
            .column(Watch::lead)
            .show(Sailor::rank)
            .searchable()
            .column(Watch::mate)
            .show(Sailor::wage_cents)
            .money_minor(Currency::USD)
            .column(Watch::cook)
            .show(Sailor::joined_at)
            .date_time()
            .column(Watch::relief)
            .show(Sailor::on_duty)
            .export_csv()
    }
}

/// The tables; Ahab, a captain on duty, and Bob, a deckhand off duty; a watch led by each.
async fn deck(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app_with(connection, |panel| {
        panel
            .timezone(TimeZone::get("Europe/Kyiv").expect("a known zone"))
            .translations(Language::Uk, r#"{ "Captain": "Капітан" }"#)
    })
    .await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("sailors", |table| {
                    table.id();
                    table.string("name");
                    table.string("rank");
                    table.big_integer("wage_cents");
                    table.boolean("on_duty");
                    table.timestamp("joined_at");
                })
                .await?;
            tx.schema()
                .create("watches", |table| {
                    table.id();
                    for name in ["lead_id", "mate_id", "cook_id", "relief_id"] {
                        table.big_integer(name);
                    }
                })
                .await
        })
        .await?;
        // 22:30 UTC on the 15th is 00:30 on the 16th in Kyiv.
        let joined: Timestamp = "2026-01-15T22:30:00Z".parse()?;
        let ahab = create!(Sailor {
            name: "Ahab",
            rank: Rank::Captain,
            wage_cents: 123_456,
            on_duty: true,
            joined_at: joined
        })
        .await?;
        let bob = create!(Sailor {
            name: "Bob",
            rank: Rank::Deckhand,
            wage_cents: 50_000,
            on_duty: false,
            joined_at: joined
        })
        .await?;
        for sailor in [&ahab, &bob] {
            create!(Watch {
                lead_id: sailor.id,
                mate_id: sailor.id,
                cook_id: sailor.id,
                relief_id: sailor.id
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

/// The row of the watch `id` in a page.
fn row(page: &str, id: i64) -> String {
    let start = page
        .find(&format!("data-key=\"{id}\""))
        .unwrap_or_else(|| panic!("no row {id} in {page}"));
    let end = page[start..].find("</tr>").map_or(page.len(), |end| start + end);
    page[start..end].to_owned()
}

async fn shown_values_look_as_their_columns_do(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = deck(connection).await?;
    let page = app.get("/admin/watches").acting_as(&admin).await;
    page.assert_ok();
    let text = page.text();
    let ahab = row(&text, 1);
    // The rank as the sailors' table shows it: a badge in words, with its colour and icon.
    assert!(
        ahab.contains("<span class=\"nv-badge\" data-color=\"success\"><svg"),
        "{ahab}"
    );
    assert!(
        ahab.contains("<circle cx=\"12\" cy=\"4\" r=\"2\"/></svg>Captain</span>"),
        "{ahab}"
    );
    // Money, the moment on the panel's clock, a boolean as an icon.
    assert!(ahab.contains("$1,234.56"), "{ahab}");
    assert!(ahab.contains("data-col=\"mate\" data-align=\"end\""), "{ahab}");
    assert!(
        ahab.contains("Jan 16, 2026, 12:30") && !ahab.contains("12:30:00"),
        "{ahab}"
    );
    assert!(ahab.contains("aria-label=\"Yes\""), "{ahab}");
    // Ahab is on duty, so the admin may change him: his cells lead to his form.
    assert!(ahab.contains("href=\"/admin/sailors/1/edit\""), "{ahab}");
    // Bob isn't: his cells lead nowhere, not to a page that refuses.
    let bob = row(&text, 2);
    assert!(bob.contains("data-color=\"gray\">Deckhand</span>"), "{bob}");
    assert!(bob.contains("aria-label=\"No\""), "{bob}");
    assert!(!bob.contains("/admin/sailors/2/edit"), "{bob}");
    // In the reader's language.
    app.get("/admin/watches")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("</svg>Капітан</span>");
    Ok(())
}

async fn an_enum_is_found_by_its_words(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = deck(connection).await?;
    let found = app.get("/admin/watches?search=capt").acting_as(&admin).await;
    let text = found.text();
    assert!(text.contains("data-key=\"1\""), "{text}");
    assert!(!text.contains("data-key=\"2\""), "{text}");
    let found = app
        .get("/admin/watches?search=%D0%BA%D0%B0%D0%BF%D1%96%D1%82")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    let text = found.text();
    assert!(text.contains("data-key=\"1\""), "{text}");
    assert!(!text.contains("data-key=\"2\""), "{text}");
    Ok(())
}

async fn the_download_holds_the_shown_values(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = deck(connection).await?;
    let file = app.get("/admin/watches/export").acting_as(&admin).await;
    let text = file.text();
    assert_eq!(
        text.trim_start_matches('\u{feff}'),
        "Id,Lead,Mate (USD),Cook,Relief\r\n\
         2,deckhand,500.00,2026-01-15T22:30:00Z,false\r\n\
         1,captain,1234.56,2026-01-15T22:30:00Z,true\r\n"
    );
    Ok(())
}

async fn columns_of_one_resource_share_a_query(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = deck(connection).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/watches").acting_as(&admin).await.assert_ok();
    let few = log.count(app.get("/admin/watches").acting_as(&admin)).await.1;
    app.scope(async || {
        for number in 1..=48 {
            let sailor = create!(Sailor {
                name: format!("Sailor {number:02}"),
                rank: Rank::Boatswain,
                wage_cents: number,
                on_duty: number % 2 == 0,
                joined_at: Timestamp::UNIX_EPOCH
            })
            .await?;
            create!(Watch {
                lead_id: sailor.id,
                mate_id: sailor.id,
                cook_id: 1,
                relief_id: 2
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let many = log
        .count(app.get("/admin/watches?per_page=50").acting_as(&admin))
        .await
        .1;
    // The user, the count, the page, and the sailors of all four columns.
    assert_queries("a table with four columns of relations to one resource", &few, &many, 4);
    Ok(())
}

on_each_database! {
    shown_values_look_as_their_columns_do => "navis_relation_column_values_1",
    an_enum_is_found_by_its_words => "navis_relation_column_values_2",
    the_download_holds_the_shown_values => "navis_relation_column_values_3",
    columns_of_one_resource_share_a_query => "navis_relation_column_values_4",
}
