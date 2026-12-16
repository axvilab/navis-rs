//! Rows gathered under headings: their order, what each heading counts and adds up, across pages and
//! databases, and that nobody groups by what they don't get.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use laravel::time::tz::TimeZone;
use navis::block::RecordList;
use navis::{Direction, Form, Page, PageContext, PageSize, Panel, Relations, Resource, Table};
use serde::{Deserialize, Serialize};
use support::{QueryLog, User, app_with, on_each_database};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Done,
    InWork,
    Planned,
}

#[model]
pub struct Crew {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub jobs: HasMany<Job>,
}

#[model]
pub struct Job {
    pub id: i64,
    pub name: String,
    pub stage: Stage,
    pub city: Option<String>,
    pub crew_id: i64,
    pub is_urgent: bool,
    pub hours: i64,
    pub rate: i64,
    pub budget: Option<i64>,
    pub bonus: i64,
    pub due_on: Option<Date>,
    pub begun_at: Timestamp,
    #[belongs_to]
    pub crew: BelongsTo<Crew>,
}

#[laravel::input(fills = Job)]
#[validate(anyone)]
pub struct JobInput {
    pub name: String,
    pub budget: Option<i64>,
}

pub struct Jobs;

#[navis::resource(input = JobInput, relations(crew))]
impl Resource for Jobs {
    type Model = Job;

    fn table(table: Table<Job>) -> Table<Job> {
        table
            .column(Job::name)
            .searchable()
            .sortable()
            .column(Job::stage)
            .label("Step")
            .badge()
            .column(Job::crew)
            .column(Job::hours)
            .sortable()
            .footer_sum()
            .column(Job::rate)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .footer_sum()
            .filter(Job::is_urgent)
            .filter(Job::bonus)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .group_rows_by(Job::stage)
            .group_rows_by(Job::crew)
            .group_rows_by(Job::city)
            .group_rows_by(Job::is_urgent)
            .group_rows_by(Job::hours)
            .group_rows_by(Job::due_on)
            .group_rows_by(Job::begun_at)
            .group_rows_by(Job::rate)
            .group_rows_by(Job::budget)
            .group_rows_by(Job::bonus)
            .default_sort(Job::id, Direction::Ascending)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(50)])
            .per_page(PageSize::Rows(50))
            .export_csv()
    }

    fn form(form: Form<Job>) -> Form<Job> {
        form.field(Job::budget)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }
}

pub struct Crews;

#[navis::resource(relations(jobs))]
impl Resource for Crews {
    type Model = Crew;

    async fn allowed(cx: &PageContext<User>, _operation: navis::Operation<'_, Crew>) -> bool {
        cx.user().is_admin
    }

    fn relations(relations: Relations<Crew>) -> Relations<Crew> {
        relations.list(Crew::jobs).without_create()
    }
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Home").add(RecordList::<Jobs>::new()))
}

async fn yard(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_with(connection, change).await?;
    let clerk = app
        .scope(async || {
            db::transaction(async |tx| {
                tx.schema()
                    .create("crews", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("jobs", |table| {
                        table.id();
                        table.string("name");
                        table.string("stage");
                        table.string("city").nullable();
                        table.big_integer("crew_id");
                        table.boolean("is_urgent");
                        table.big_integer("hours");
                        table.big_integer("rate");
                        table.big_integer("budget").nullable();
                        table.big_integer("bonus");
                        table.date("due_on").nullable();
                        table.timestamp("begun_at");
                    })
                    .await
            })
            .await?;
            create!(Crew { name: "North" }).await?;
            create!(Crew { name: "South" }).await?;
            let jobs = [
                ("J-1", Stage::Planned, Some("Lviv"), 2, false, 5, "2026-03-01T21:30:00Z"),
                ("J-2", Stage::Done, None, 1, true, 8, "2026-03-01T22:30:00Z"),
                ("J-3", Stage::Planned, Some("Kyiv"), 1, false, 3, "2026-03-02T09:00:00Z"),
                ("J-4", Stage::Planned, Some("kyiv"), 2, true, 1, "2026-03-04T09:00:00Z"),
                ("J-5", Stage::InWork, Some("Kyiv"), 1, false, 8, "2026-03-04T23:00:00Z"),
            ];
            for (at, (name, stage, city, crew, urgent, hours, begun)) in jobs.into_iter().enumerate() {
                create!(Job {
                    name: name,
                    stage: stage,
                    city: city.map(str::to_owned),
                    crew_id: crew,
                    is_urgent: urgent,
                    hours: hours,
                    rate: 10_i64,
                    budget: 20_i64,
                    bonus: 30_i64,
                    due_on: (at > 0).then(|| date(2026, 5, if at > 2 { 7 } else { 6 })),
                    begun_at: begun.parse::<Timestamp>()?,
                })
                .await?;
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                password: "secret-password",
                is_admin: false,
                is_clerk: true,
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

fn kyiv() -> TimeZone {
    TimeZone::get("Europe/Kyiv").unwrap()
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

/// The headings and the rows' names of `page`'s table, in order.
fn lines(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let Some((_, body)) = text.split_once("<tbody>") else {
        return Vec::new();
    };
    let body = body.split("</tbody>").next().unwrap();
    body.split("<tr")
        .skip(1)
        .map(|row| match row.split_once('>') {
            Some((head, rest)) if head.contains("nv-rows-heading") => format!("# {}", words(rest)),
            _ => {
                let at = row.find("J-").unwrap();
                row[at..at + 3].to_owned()
            }
        })
        .collect()
}

async fn each_group_has_its_heading(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = yard(connection, |panel| panel.timezone(kyiv())).await?;
    let open = async |address: &str| {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok();
        lines(&page)
    };
    assert_eq!(open("/admin/jobs").await, ["J-1", "J-2", "J-3", "J-4", "J-5"]);
    assert_eq!(
        open("/admin/jobs?group=stage").await,
        [
            "# Step Done 1 Hours Sum 8 Rate Sum 10",
            "J-2",
            "# Step In work 1 Hours Sum 8 Rate Sum 10",
            "J-5",
            "# Step Planned 3 Hours Sum 9 Rate Sum 30",
            "J-1",
            "J-3",
            "J-4",
        ]
    );
    // The sort the user chose holds within a group, and of the group's own column turns the groups.
    assert_eq!(
        open("/admin/jobs?group=stage&sort=hours").await[5..],
        ["J-4", "J-3", "J-1"]
    );
    assert_eq!(
        open("/admin/jobs?group=hours&sort=-hours").await,
        [
            "# Hours 8 2 Hours Sum 16 Rate Sum 20",
            "J-2",
            "J-5",
            "# Hours 5 1 Hours Sum 5 Rate Sum 10",
            "J-1",
            "# Hours 3 1 Hours Sum 3 Rate Sum 10",
            "J-3",
            "# Hours 1 1 Hours Sum 1 Rate Sum 10",
            "J-4",
        ]
    );
    assert_eq!(
        open("/admin/jobs?group=crew").await,
        [
            "# Crew North 3 Hours Sum 19 Rate Sum 30",
            "J-2",
            "J-3",
            "J-5",
            "# Crew South 2 Hours Sum 6 Rate Sum 20",
            "J-1",
            "J-4",
        ]
    );
    let urgent = open("/admin/jobs?group=is_urgent").await;
    assert_eq!(urgent[0], "# Is urgent No 3 Hours Sum 16 Rate Sum 30");
    assert_eq!(urgent[4], "# Is urgent Yes 2 Hours Sum 9 Rate Sum 20");
    // Only what the filters find is counted.
    assert_eq!(
        open("/admin/jobs?group=stage&is_urgent=yes").await,
        [
            "# Step Done 1 Hours Sum 8 Rate Sum 10",
            "J-2",
            "# Step Planned 1 Hours Sum 1 Rate Sum 10",
            "J-4",
        ]
    );
    // MySQL tells no "Kyiv" from "kyiv", the others do; either way each group has one heading.
    let cities = open("/admin/jobs?group=city").await;
    let heads: Vec<&String> = cities.iter().filter(|line| line.starts_with('#')).collect();
    assert_eq!(heads.last().unwrap().as_str(), "# City — 1 Hours Sum 8 Rate Sum 10");
    let counts = heads
        .iter()
        .map(|head| head.split(" Hours").next().unwrap().rsplit(' ').next().unwrap())
        .map(|count| count.parse::<i32>().unwrap());
    assert_eq!(counts.sum::<i32>(), 5, "{cities:#?}");
    assert_eq!(heads.len(), if cities[0].contains(" 3 Hours") { 3 } else { 4 });
    Ok(())
}

async fn days_are_those_of_the_panels_clock(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = yard(connection, |panel| panel.timezone(kyiv())).await?;
    let page = app.get("/admin/jobs?group=begun_at&sort=hours").acting_as(&admin).await;
    assert_eq!(
        lines(&page),
        [
            "# Begun at Mar 5, 2026",
            "J-5",
            "# Begun at Mar 4, 2026",
            "J-4",
            "# Begun at Mar 2, 2026",
            "J-3",
            "J-2",
            "# Begun at Mar 1, 2026",
            "J-1",
        ],
        "22:30 in UTC is the next day in Kyiv"
    );
    page.assert_dont_see("aria-sort").assert_dont_see("sort=-hours");
    let page = app.get("/admin/jobs?group=due_on&sort=hours").acting_as(&admin).await;
    assert_eq!(
        lines(&page),
        [
            "# Due on May 7, 2026",
            "J-4",
            "J-5",
            "# Due on May 6, 2026",
            "J-3",
            "J-2",
            "# Due on —",
            "J-1",
        ]
    );
    Ok(())
}

async fn a_group_goes_on_over_the_page(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = yard(connection, |panel| panel).await?;
    let log = QueryLog::listen(&app).await;
    let mut pages = Vec::new();
    for number in 1..=3 {
        let address = format!("/admin/jobs?group=stage&per_page=2&page={number}");
        let (page, queries) = log.count(app.get(&address).acting_as(&admin)).await;
        page.assert_ok();
        let grouped = queries.iter().filter(|sql| sql.contains("navis_group")).count();
        assert_eq!(grouped, 1, "one query for the groups of the page: {queries:#?}");
        pages.push(lines(&page));
    }
    let planned = "# Step Planned 3 Hours Sum 9 Rate Sum 30";
    assert_eq!(pages[1], [planned, "J-1", "J-3"]);
    assert_eq!(pages[2], [planned, "J-4"]);

    // The record's page steps through the list as it is grouped, and the CSV has its order.
    let record = app
        .get("/admin/jobs/5?back=%2Fadmin%2Fjobs%3Fgroup%3Dstage")
        .acting_as(&admin)
        .await;
    record
        .assert_ok()
        .assert_see("/admin/jobs/2?")
        .assert_see("/admin/jobs/1?");
    let csv = app.get("/admin/jobs/export?group=stage").acting_as(&admin).await.text();
    let order: Vec<&str> = csv.lines().skip(1).map(|line| &line[..3]).collect();
    assert_eq!(order, ["J-2", "J-5", "J-1", "J-3", "J-4"]);
    Ok(())
}

async fn the_toolbar_offers_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = yard(connection, |panel| panel).await?;
    let page = app
        .get("/admin/jobs?search=J&group=crew&sort=hours&page=1")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("Not grouped")
        .assert_see("href=\"/admin/jobs?search=J&amp;sort=hours\"")
        .assert_see("href=\"/admin/jobs?search=J&amp;group=stage&amp;sort=hours\"")
        .assert_see("<input type=\"hidden\" name=\"group\" value=\"crew\">");
    // A name that is no group of the table is as if it weren't there.
    let page = app.get("/admin/jobs?group=name").acting_as(&admin).await;
    page.assert_ok()
        .assert_dont_see("nv-rows-heading")
        .assert_dont_see("group=name");

    // Under a crew there is no grouping by the crew, whatever the address says.
    let page = app
        .get("/admin/related/crews/1/jobs?group=crew")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_dont_see("nv-rows-heading")
        .assert_dont_see("href=\"/admin/related/crews/1/jobs?group=crew")
        .assert_see("href=\"/admin/related/crews/1/jobs?group=stage");
    let page = app
        .get("/admin/related/crews/1/jobs?group=stage")
        .acting_as(&admin)
        .await;
    assert_eq!(lines(&page)[0], "# Step Done 1 Hours Sum 8 Rate Sum 10");
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok().assert_see("J-1").assert_dont_see("Not grouped");
    Ok(())
}

async fn nobody_groups_by_what_they_do_not_get(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = yard(connection, |panel| panel).await?;
    let log = QueryLog::listen(&app).await;
    // A column of the table, a field of the form, a filter, and records of a resource they don't see.
    for group in ["rate", "budget", "bonus", "crew"] {
        let address = format!("/admin/jobs?group={group}");
        let page = app.get(&address).acting_as(&admin).await;
        page.assert_ok().assert_see("nv-rows-heading");
        let (page, queries) = log.count(app.get(&address).acting_as(&clerk)).await;
        page.assert_ok()
            .assert_see("J-5")
            .assert_dont_see("nv-rows-heading")
            .assert_dont_see(&format!("group={group}"));
        assert_eq!(lines(&page), ["J-1", "J-2", "J-3", "J-4", "J-5"], "{group}");
        assert!(
            !queries.iter().any(|sql| sql.contains("navis_group")),
            "{group}: {queries:#?}"
        );
        let csv = app
            .get(format!("/admin/jobs/export?group={group}"))
            .acting_as(&clerk)
            .await;
        csv.assert_ok().assert_dont_see("Rate");
    }
    let page = app.get("/admin/jobs?group=stage").acting_as(&clerk).await;
    assert_eq!(lines(&page)[0], "# Step Done 1 Hours Sum 8", "nor what it adds up to");
    Ok(())
}

async fn a_remembered_list_keeps_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = yard(connection, |panel| panel.remember_lists(true)).await?;
    let left = app.get("/admin/jobs?group=rate").acting_as(&admin).await;
    let again = app.get("/admin/jobs").acting_as(&admin).with_cookies_from(&left).await;
    again.assert_redirect_to("/admin/jobs?group=rate");
    let left = app.get("/admin/jobs?group=rate").acting_as(&clerk).await;
    let again = app.get("/admin/jobs").acting_as(&clerk).with_cookies_from(&left).await;
    let url = again.header("Location").unwrap_or_default().to_owned();
    assert!(!url.contains("group"), "{url}");
    Ok(())
}

on_each_database! {
    each_group_has_its_heading => "navis_groups_heading",
    days_are_those_of_the_panels_clock => "navis_groups_days",
    a_group_goes_on_over_the_page => "navis_groups_pages",
    the_toolbar_offers_them => "navis_groups_toolbar",
    nobody_groups_by_what_they_do_not_get => "navis_groups_allowed",
    a_remembered_list_keeps_it => "navis_groups_remember",
}
