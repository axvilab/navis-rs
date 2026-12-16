//! An example plugin: a resource, a page of the panel, a page of a record and a page for the
//! records of the application's resources, each for a panel of any type of user, with a block and a field's control of its own.

mod counted;
mod timeline;

pub use counted::Counted;
pub use timeline::{Change, Timeline};

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db::Builder;
use laravel::foundation::ServiceProvider;
use laravel::model::{CreateBuilder, model};
use navis::block::{Badge, Detail, Text};
use navis::{
    Action, Actions, AnyRecord, Done, Extension, Form, Language, MenuItem, MenuParent, Operation, Page, PageContext,
    PageSize, PanelUser, Plugin, RecordContext, Records, Resource, Table, url,
};

laravel::db::migrations!(pub fn migrations = "database/migrations");

#[model]
pub struct Activity {
    pub id: i64,
    pub what: String,
    pub by: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
}

#[laravel::input(fills = Activity)]
#[validate(anyone)]
pub struct StoreActivity {
    #[validate(required)]
    pub what: String,
}

pub struct Activities<U>(PhantomData<fn() -> U>);

#[navis::resource(plugin)]
impl<U: PanelUser> Resource for Activities<U> {
    type Model = Activity;

    fn table(table: Table<Activity>) -> Table<Activity> {
        table.column(Activity::what)
    }

    fn form(form: Form<Activity>) -> Form<Activity> {
        form.field(Activity::what).kind(Counted { most: 80 })
    }

    fn actions(actions: Actions<Activity>) -> Actions<Activity> {
        actions.row(
            Action::new("Sign")
                .on_record()
                .run(async |cx: RecordContext<U, Activity>| {
                    Ok(Done::notice(format!("Signed by {}", cx.user().name())))
                }),
        )
    }

    /// Nobody sees another's secrets.
    fn query(query: Builder<Activity>, user: &U) -> Builder<Activity> {
        query.filter(Activity::what.ne(format!("secret of {}", user.email())))
    }

    async fn allowed(cx: &PageContext<U>, operation: Operation<'_, Activity>) -> bool {
        match operation {
            Operation::Delete(activity) => activity.by == cx.user().name(),
            _ => cx.user().can_access_panel(),
        }
    }

    async fn store(
        cx: PageContext<U>,
        _input: &StoreActivity,
        create: CreateBuilder<Activity>,
    ) -> navis::Result<Activity> {
        create.set(Activity::by, cx.user().name()).await
    }

    async fn badge(cx: PageContext<U>) -> navis::Result<Option<Badge>> {
        Ok(Some(Badge::new(format!("for {}", cx.user().name()))))
    }
}

/// A resource that names no user, for any panel.
pub struct PlainActivities;

#[navis::resource(plugin)]
impl Resource for PlainActivities {
    type Model = Activity;
    const UNDER: Option<MenuParent> = None;
}

/// A page of the panel, named without its user: `.page::<activity_settings>()`.
#[navis::page(plugin, under = Activities<U>, allowed = may_open, badge = settings_badge)]
pub async fn activity_settings<U: PanelUser>(cx: PageContext<U>) -> navis::Result<Page> {
    Ok(Page::new("Settings of the log")
        .add(Text::new(format!("Hello {}", cx.user().name())))
        .add(Text::new(url::list::<Activities<U>>().to_string())))
}

fn may_open<U: PanelUser>(cx: &PageContext<U>) -> bool {
    cx.user().name() != "Barred"
}

async fn settings_badge<U: PanelUser>(_cx: PageContext<U>) -> navis::Result<Option<Badge>> {
    Ok(Some(Badge::new("settings badge")))
}

/// A page of a record, named with its user: `.page::<signature<U>>()`.
#[navis::page(plugin, resource = Activities<U>)]
pub async fn signature<U: PanelUser>(cx: RecordContext<U, Activity>) -> navis::Result<Page> {
    let record = cx.record();
    let around = Activities::<U>::query(Activity::query(), cx.user())
        .filter(Activity::subject_type.eq(record.subject_type.clone()))
        .filter(Activity::subject_id.eq(record.subject_id))
        .latest(Activity::id)
        .get()
        .await?;
    Ok(Page::new("Signature")
        .add(Timeline::new(around.into_iter().map(|activity| Change {
            what: activity.what,
            by: activity.by,
        })))
        .add(Detail::new("What", record.what.clone()))
        .add(Text::new(url::record_page::<signature<U>>(record).to_string())))
}

/// A page of any record, for the resources `ActivityLog::on` names.
#[navis::page(label = "History", allowed = may_read_history)]
pub async fn history<U: PanelUser>(_cx: PageContext<U>, record: AnyRecord) -> navis::Result<Page> {
    let changes = Activity::query()
        .filter(Activity::subject_type.eq(record.morph_name()))
        .filter(Activity::subject_id.eq(record.key().parse::<i64>().ok()))
        .latest(Activity::id)
        .get()
        .await?;
    Ok(
        Page::new(format!("History of {}", record.title())).add(Timeline::new(changes.into_iter().map(|activity| {
            Change {
                what: activity.what,
                by: activity.by,
            }
        }))),
    )
}

fn may_read_history<U: PanelUser>(cx: &PageContext<U>, _record: &AnyRecord) -> bool {
    cx.user().name() != "Barred"
}

/// What the plugin binds for the application.
pub struct Keeps(pub u32);

pub struct ActivityLog<U> {
    keep: u32,
    rows: u16,
    on: Option<Records>,
    user: PhantomData<fn() -> U>,
}

impl<U: PanelUser> ActivityLog<U> {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            keep: 30,
            rows: 25,
            on: None,
            user: PhantomData,
        }
    }

    pub fn keep(mut self, days: u32) -> Self {
        self.keep = days;
        self
    }

    /// How many activities a page of the list holds.
    pub fn rows(mut self, rows: u16) -> Self {
        self.rows = rows;
        self
    }

    /// Whose records get the page with their history: none unless told.
    pub fn on(mut self, records: Records) -> Self {
        self.on = Some(records);
        self
    }
}

impl<U: PanelUser> Plugin<U> for ActivityLog<U> {
    const NAME: &'static str = "navis-activity";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        let rows = PageSize::Rows(self.rows);
        let panel = match &self.on {
            Some(records) => panel.record_page::<history>(records.clone()),
            None => panel,
        };
        panel
            .resource::<Activities<U>>()
            .adjust::<Activities<U>>(|log| log.table(move |table| table.per_page(rows)))
            .page::<activity_settings>()
            .page::<signature<U>>()
            .menu([MenuItem::link("Log files", "/logs").allowed(|cx: &PageContext<U>| cx.user().can_access_panel())])
            .templates(laravel::embed!("resources/views"))
            .assets(laravel::embed!("public"))
            .translations(Language::Uk, include_str!("../lang/uk.json"))
    }
}

impl<U: PanelUser> ServiceProvider for ActivityLog<U> {
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.instance(Keeps(self.keep));
        app.routing().web(|route| {
            route.get("/logs", async || "the log files");
        });
    }

    async fn boot(&self, app: &laravel::container::Container) -> laravel::Result<()> {
        app.resolve::<Keeps>().await.map(|_| ())
    }
}
