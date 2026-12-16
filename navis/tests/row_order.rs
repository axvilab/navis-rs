//! The order users give a table's rows: who is offered to move them and where, what a move writes,
//! and what a forged one gets.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::block::RecordList;
use navis::{Page, PageContext, PageSize, Relations, Resource, Table};
use support::{QueryLog, User, app, on_each_database};

#[model]
pub struct Plan {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub steps: HasMany<Step>,
    /// The same steps, shown only.
    #[has_many(foreign_key = "plan_id")]
    pub shown: HasMany<Step>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub steps: BelongsToMany<Step>,
}

#[model(hooks)]
pub struct Step {
    pub id: i64,
    pub plan_id: i64,
    pub name: String,
    pub position: Option<i32>,
    /// Clerks don't see it.
    #[default]
    pub is_hidden: bool,
    /// Clerks don't change it.
    #[default]
    pub is_done: bool,
    /// How many times the model's hook ran.
    #[default]
    pub saves: i64,
    pub starts_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub plan: BelongsTo<Plan>,
}

impl laravel::model::Hooks for Step {
    async fn updating(&mut self, _changes: &laravel::model::Changes<Self>) -> laravel::Result<()> {
        if self.name == "Stuck" {
            let mut errors = laravel::validation::InvalidInput::new();
            errors.add("position", "It stays where it is.");
            return Err(errors.into());
        }
        self.saves += 1;
        Ok(())
    }
}

pub struct StepPolicy;

#[laravel::auth::policy]
impl StepPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _step: &Step) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(user: &User, step: &Step) -> laravel::auth::Access {
        if step.name == "Signed" {
            return laravel::auth::Access::deny("It is signed");
        }
        (user.is_admin || !step.is_done).into()
    }
    pub fn delete(_user: &User, _step: &Step) -> bool {
        false
    }
}

#[laravel::input(fills = Step)]
#[validate(anyone)]
pub struct StoreStep {
    pub name: String,
}

#[laravel::input(fills = Plan)]
#[validate(anyone)]
pub struct StorePlan {
    pub name: String,
}

#[laravel::input(fills = Tag)]
#[validate(anyone)]
pub struct StoreTag {
    pub name: String,
}

pub struct Plans;

#[navis::resource(input = StorePlan, relations(steps, shown))]
impl Resource for Plans {
    type Model = Plan;

    fn relations(relations: Relations<Plan>) -> Relations<Plan> {
        relations
            .list(Plan::steps)
            .without_create()
            .list(Plan::shown)
            .read_only()
    }
}

pub struct Tags;

#[navis::resource(input = StoreTag, relations(steps))]
impl Resource for Tags {
    type Model = Tag;
}

pub struct Steps;

#[navis::resource(input = StoreStep, policy = StepPolicy, relations(plan))]
impl Resource for Steps {
    type Model = Step;

    fn query(query: Builder<Step>, user: &User) -> Builder<Step> {
        if user.is_admin {
            query
        } else {
            query.filter(Step::is_hidden.eq(false))
        }
    }

    fn table(table: Table<Step>) -> Table<Step> {
        table
            .column(Step::name)
            .searchable()
            .sortable()
            .column(Step::position)
            .sortable()
            .filter(Step::is_done)
            .tab("Done", Step::is_done.eq(true))
            .group_rows_by(Step::is_done)
            .page_sizes([PageSize::Rows(2), PageSize::Rows(25)])
            .per_page(PageSize::Rows(25))
            .reorderable_rows(Step::position)
    }
}

#[navis::page(slug = "today")]
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today").add(RecordList::<Steps>::new()))
}

/// The admin, a clerk, and two plans: one with the steps `positions` gives, A, B, C.., and one with
/// two of its own, X at 1 and Y at 2.
async fn steps(connection: ConnectionConfig, positions: &[Option<i32>]) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                for name in ["plans", "tags"] {
                    tx.schema()
                        .create(name, |table| {
                            table.id();
                            table.string("name");
                        })
                        .await?;
                }
                tx.schema()
                    .create("step_tag", |table| {
                        table.big_integer("step_id");
                        table.big_integer("tag_id");
                    })
                    .await?;
                tx.schema()
                    .create("steps", |table| {
                        table.id();
                        table.big_integer("plan_id");
                        table.string("name");
                        table.integer("position").nullable();
                        table.boolean("is_hidden").default(false);
                        table.boolean("is_done").default(false);
                        table.big_integer("saves").default(0);
                        table.timestamp("starts_at").nullable();
                        table.timestamp("updated_at").nullable();
                    })
                    .await
            })
            .await?;
            for name in ["One", "Two"] {
                create!(Plan { name: name }).await?;
            }
            let tag = create!(Tag { name: "Urgent" }).await?;
            let own = positions
                .iter()
                .zip(b'A'..)
                .map(|(position, name)| (1_i64, char::from(name), *position));
            for (plan, name, position) in own.chain([(2, 'X', Some(1)), (2, 'Y', Some(2))]) {
                let step = create!(Step {
                    plan_id: plan,
                    name: name.to_string(),
                    position: position,
                    starts_at: Some(at()),
                    updated_at: Some(at()),
                })
                .await?;
                tag.steps().attach(step.id).await?;
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password",
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

/// A moment with its seconds, long ago.
fn at() -> Timestamp {
    "2025-03-04T05:06:07Z".parse().unwrap()
}

/// Only the steps of the plan 1, as most tests want them.
async fn plan(connection: ConnectionConfig, positions: &[Option<i32>]) -> laravel::Result<(Application, User, User)> {
    let (app, admin, clerk) = steps(connection, positions).await?;
    app.scope(async || Step::query().filter(Step::plan_id.eq(2)).delete().await)
        .await?;
    Ok((app, admin, clerk))
}

async fn all(app: &Application) -> laravel::Result<Vec<Step>> {
    let mut steps = app.scope(async || Step::query().get().await).await?;
    steps.sort_by_key(|step| (step.position.is_none(), step.position, step.id));
    Ok(steps)
}

/// The names of the steps in their order, with their positions: `B1 A2`.
async fn order(app: &Application) -> laravel::Result<String> {
    let steps = all(app).await?;
    let named = steps.iter().map(|step| match step.position {
        Some(position) => format!("{}{position}", step.name),
        None => format!("{}-", step.name),
    });
    Ok(named.collect::<Vec<_>>().join(" "))
}

/// Sets what `change` does to the step `name`.
async fn with(app: &Application, name: &str, change: impl FnOnce(&mut Step)) -> laravel::Result<()> {
    app.scope(async || {
        let mut step = Step::query().filter(Step::name.eq(name)).first_or_fail().await?;
        change(&mut step);
        Step::query()
            .filter(Step::id.eq(step.id))
            .update()
            .name(step.name)
            .is_hidden(step.is_hidden)
            .is_done(step.is_done)
            .await
    })
    .await?;
    Ok(())
}

async fn send(app: &Application, user: &User, id: i64, fields: &[(&str, &str)]) -> TestResponse {
    let fields: Vec<(String, String)> = fields
        .iter()
        .map(|(name, value)| ((*name).into(), (*value).into()))
        .collect();
    app.post(format!("/admin/steps/{id}/_move"))
        .acting_as(user)
        .form(fields)
        .await
}

/// How many rows of `page` may be moved.
fn movable(page: &TestResponse) -> usize {
    page.text().matches("data-row-grip=").count()
}

const FOUR: [Option<i32>; 4] = [Some(1), Some(2), Some(3), Some(4)];

async fn rows_move_only_where_the_list_shows_them_all_in_order(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = plan(connection, &FOUR).await?;
    for (address, rows) in [
        ("/admin/steps", 4),
        ("/admin/steps?sort=position", 4),
        ("/admin/steps?per_page=2&page=2", 2),
        ("/admin/related/plans/1/steps", 4),
        ("/admin/steps?sort=-position", 0),
        ("/admin/steps?sort=name", 0),
        ("/admin/steps?search=A", 0),
        ("/admin/steps?is_done=no", 0),
        ("/admin/steps?tab=done", 0),
        ("/admin/steps?group=is_done", 0),
        ("/admin/related/plans/1/steps?sort=name", 0),
        ("/admin/related/plans/1/shown", 0),
        ("/admin/related/tags/1/steps", 0),
        ("/admin/today", 0),
    ] {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok().assert_see("steps");
        assert_eq!(movable(&page), rows, "{address}");
        assert_eq!(page.text().contains("data-row-order"), rows > 0, "{address}");
    }
    // Nothing is above the first or below the last, whatever the page.
    let disabled = |page: &TestResponse| page.text().matches("value=\"up\" disabled").count();
    assert_eq!(disabled(&app.get("/admin/steps?per_page=2").acting_as(&admin).await), 1);
    assert_eq!(
        disabled(&app.get("/admin/steps?per_page=2&page=2").acting_as(&admin).await),
        0
    );
    Ok(())
}

async fn who_may_not_change_a_record_does_not_move_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = plan(connection, &FOUR).await?;
    with(&app, "A", |step| step.is_done = true).await?;
    with(&app, "B", |step| step.name = "Signed".into()).await?;
    with(&app, "C", |step| step.is_hidden = true).await?;
    let page = app.get("/admin/steps").acting_as(&clerk).await;
    page.assert_see("It is signed").assert_dont_see("/admin/steps/1/_move");
    assert_eq!(movable(&page), 1);
    let before = order(&app).await?;
    send(&app, &clerk, 1, &[("way", "down")]).await.assert_forbidden();
    send(&app, &clerk, 2, &[("way", "down")]).await.assert_forbidden();
    // Not theirs to see, or no record at all: the one answer.
    send(&app, &clerk, 3, &[("way", "down")]).await.assert_not_found();
    send(&app, &clerk, 99, &[("way", "down")]).await.assert_not_found();
    // Nor is a place beside one.
    for (id, place) in [(4, "3"), (4, "99"), (4, "x")] {
        let answer = send(&app, &clerk, id, &[("before", place)]).await;
        answer.assert_redirect_to("/admin/steps");
        let page = app
            .get("/admin/steps")
            .acting_as(&clerk)
            .with_cookies_from(&answer)
            .await;
        page.assert_see("Nothing was moved: the list has changed.");
    }
    assert_eq!(order(&app).await?, before);
    // The others may come to stand beside one they may not change.
    send(&app, &clerk, 4, &[("before", "1")]).await;
    assert_eq!(order(&app).await?, "D1 A2 Signed3 C4");
    Ok(())
}

async fn a_move_writes_positions_alone(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = plan(connection, &FOUR).await?;
    let log = QueryLog::listen(&app).await;
    let (answer, queries) = log
        .count(send(
            &app,
            &admin,
            4,
            &[("before", "2"), ("back", "/admin/steps?page=1")],
        ))
        .await;
    answer.assert_redirect_to("/admin/steps?page=1");
    assert_eq!(order(&app).await?, "A1 D2 B3 C4");
    let writes = queries.iter().filter(|sql| sql.starts_with("update")).count();
    // The lock, the two that make way and the record itself.
    assert_eq!(writes, 3, "{queries:#?}");
    for step in all(&app).await? {
        assert_eq!(step.starts_at, Some(at()), "{}", step.name);
        let moved = step.name == "D";
        assert_eq!(step.updated_at == Some(at()), !moved, "{}", step.name);
        assert_eq!(step.saves, i64::from(moved), "the hooks run for the record moved");
    }
    // Where it stands already: nothing to write.
    let (_, queries) = log.count(send(&app, &admin, 4, &[("after", "1")])).await;
    assert_eq!(queries.iter().filter(|sql| sql.starts_with("update")).count(), 1);
    // The end always has room.
    let (_, queries) = log.count(send(&app, &admin, 1, &[("after", "3")])).await;
    assert_eq!(queries.iter().filter(|sql| sql.starts_with("update")).count(), 2);
    assert_eq!(order(&app).await?, "D2 B3 C4 A5");
    Ok(())
}

async fn buttons_move_past_a_page_s_end_and_past_hidden_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = plan(connection, &FOUR).await?;
    // The first row of the second page.
    let back = "/admin/steps?per_page=2&page=2";
    let answer = send(&app, &admin, 3, &[("way", "up"), ("back", back)]).await;
    answer.assert_redirect_to(back);
    assert_eq!(order(&app).await?, "A1 C2 B3 D4");
    send(&app, &admin, 1, &[("way", "up")]).await;
    send(&app, &admin, 4, &[("way", "down")]).await;
    assert_eq!(order(&app).await?, "A1 C2 B3 D4", "nowhere to go");
    // A clerk sees A, B and D: past C and B in one step.
    with(&app, "C", |step| step.is_hidden = true).await?;
    send(&app, &clerk, 1, &[("way", "down")]).await;
    assert_eq!(order(&app).await?, "C2 B3 A4 D5");
    Ok(())
}

async fn equal_and_empty_positions_are_numbered(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = plan(connection, &[Some(0), Some(0), Some(0), None, None]).await?;
    send(&app, &admin, 2, &[("before", "1")]).await;
    assert_eq!(order(&app).await?, "B0 A1 C2 D3 E4");
    send(&app, &admin, 5, &[("way", "up")]).await;
    assert_eq!(order(&app).await?, "B0 A1 C2 E3 D4");
    Ok(())
}

async fn a_related_list_orders_its_own_rows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = steps(connection, &FOUR).await?;
    let via = ("_via", "plans/1/steps");
    send(&app, &admin, 3, &[("before", "1"), via]).await.assert_redirect();
    assert_eq!(order(&app).await?, "C1 X1 A2 Y2 B3 D4");
    // A record of another list, moved or beside, isn't in this one.
    send(&app, &admin, 5, &[("way", "down"), via]).await.assert_not_found();
    send(&app, &admin, 1, &[("before", "5"), via]).await.assert_redirect();
    // Lists that only show the order, and those that aren't.
    for via in ["plans/1/shown", "tags/1/steps"] {
        send(&app, &admin, 1, &[("way", "down"), ("_via", via)])
            .await
            .assert_forbidden();
    }
    for via in ["plans/9/steps", "plans/1/name", "nothing"] {
        send(&app, &admin, 1, &[("way", "down"), ("_via", via)])
            .await
            .assert_not_found();
    }
    assert_eq!(order(&app).await?, "C1 X1 A2 Y2 B3 D4");
    // The resource's own list has the steps of every plan: each gets a place of its own.
    send(&app, &admin, 6, &[("before", "1")]).await;
    assert_eq!(order(&app).await?, "C1 X2 Y3 A4 B5 D6");
    Ok(())
}

async fn what_is_no_move_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = plan(connection, &FOUR).await?;
    for fields in [
        &[][..],
        &[("way", "left")],
        &[("way", "up"), ("before", "1")],
        &[("before", "1"), ("after", "2")],
    ] {
        send(&app, &admin, 3, fields).await.assert_unprocessable();
    }
    // A table whose rows nobody orders.
    let answer = app
        .post("/admin/plans/1/_move")
        .acting_as(&admin)
        .form([("way", "down")])
        .await;
    answer.assert_not_found();
    assert_eq!(order(&app).await?, "A1 B2 C3 D4");
    // What the model's hook finds wrong takes the whole move back.
    with(&app, "D", |step| step.name = "Stuck".into()).await?;
    let answer = app
        .post("/admin/steps/4/_move")
        .acting_as(&admin)
        .header("hx-request", "true")
        .form([("before", "1")])
        .await;
    answer.assert_no_content();
    assert_eq!(order(&app).await?, "A1 B2 C3 Stuck4");
    Ok(())
}

async fn moves_at_once_wait_for_each_other(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = plan(connection, &[Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]).await?;
    for _ in 0..5 {
        let (one, two, three, four) = tokio::join!(
            send(&app, &admin, 6, &[("before", "1")]),
            send(&app, &clerk, 1, &[("after", "6")]),
            send(&app, &admin, 3, &[("way", "up")]),
            send(&app, &clerk, 2, &[("before", "5")]),
        );
        for answer in [one, two, three, four] {
            answer.assert_redirect();
        }
        let steps = all(&app).await?;
        assert_eq!(steps.len(), 6);
        assert!(
            steps.windows(2).all(|two| two[0].position < two[1].position),
            "{}",
            order(&app).await?
        );
    }
    Ok(())
}

/// SQLite in a file, where every request has a connection of its own.
#[tokio::test]
async fn moves_at_once_in_one_file_wait_too() -> laravel::Result<()> {
    let file = std::env::temp_dir().join(format!("navis-row-order-{}.sqlite", std::process::id()));
    std::fs::write(&file, "")?;
    let mut connection = ConnectionConfig::new(format!("sqlite:{}", file.display()));
    connection.max_connections = 5;
    let moved = moves_at_once_wait_for_each_other(connection).await;
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{end}", file.display()));
    }
    moved
}

on_each_database! {
    rows_move_only_where_the_list_shows_them_all_in_order => "navis_row_order_offered",
    who_may_not_change_a_record_does_not_move_it => "navis_row_order_policy",
    a_move_writes_positions_alone => "navis_row_order_writes",
    buttons_move_past_a_page_s_end_and_past_hidden_records => "navis_row_order_pages",
    equal_and_empty_positions_are_numbered => "navis_row_order_equal",
    a_related_list_orders_its_own_rows => "navis_row_order_related",
    what_is_no_move_is_refused => "navis_row_order_forged",
    moves_at_once_wait_for_each_other => "navis_row_order_at_once",
}
