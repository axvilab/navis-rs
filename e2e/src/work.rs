//! Actions, a record's related list, windows, steps and tabs, and rows in an order of their own.

use laravel::model::{BelongsTo, model};
use navis::{
    Action, Actions, Color, Complete, Currency, Done, Form, Icon, Notice, Place, RecordContext, Resource, Table,
};

use crate::fields::Harbor;
use crate::rows::{Entry, StoreEntry};
use crate::user::User;

#[model]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub is_done: bool,
    pub position: Option<i32>,
    pub harbor_id: i64,
    #[belongs_to]
    pub harbor: BelongsTo<Harbor>,
}

#[laravel::input(fills = Task)]
#[validate(anyone)]
pub struct StoreTask {
    #[validate(required, max_length(40))]
    pub title: String,
    pub is_done: bool,
    pub harbor_id: i64,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Rename {
    #[validate(required, max_length(40))]
    pub title: String,
}

/// Opens in windows, and its rows are put in order by hand.
pub struct Tasks;

#[navis::resource(input = StoreTask, relations(harbor))]
impl Resource for Tasks {
    type Model = Task;
    const ICON: Icon = Icon::ListTodo;

    fn table(table: Table<Task>) -> Table<Task> {
        table
            .column(Task::title)
            .searchable()
            .column(Task::is_done)
            .label("Done")
            .column(Task::harbor)
            .reorderable_rows(Task::position)
    }

    fn form(form: Form<Task>) -> Form<Task> {
        form.create_in(Place::Modal).edit_in(Place::Drawer)
    }

    fn actions(actions: Actions<Task>) -> Actions<Task> {
        actions
            .row(Action::new("Finish").icon(Icon::Check).confirm("Finish :title?").run(
                async |cx: RecordContext<User, Task>| {
                    let mut task = cx.into_record();
                    task.update().is_done(true).await?;
                    Ok(Done::notice("Finished"))
                },
            ))
            .row(
                Action::new("Rename")
                    .run(async |cx: RecordContext<User, Task>, input: Rename| {
                        let mut task = cx.into_record();
                        task.update().title(input.title).await?;
                        Ok(Done::notice("Renamed"))
                    })
                    .form(|form| form.field(Rename::title)),
            )
            .row(Action::new("Remind me").run(async |cx: RecordContext<User, Task>| {
                Notice::new(format!("Remember {}", cx.record().title))
                    .color(Color::Info)
                    .markdown("It is **not** done yet.")
                    .link("Open", "/admin/tasks")
                    .keep_for(cx.user())
                    .await?;
                Ok(Done::notice("Kept in the bell"))
            }))
            .bulk(Action::new("Finish all").run_many(async |tasks: Vec<Task>| {
                for mut task in tasks {
                    task.update().is_done(true).await?;
                }
                Ok(Done::notice("All finished"))
            }))
    }
}

/// A form in steps.
pub struct SteppedEntries;

#[navis::resource(input = StoreEntry)]
impl Resource for SteppedEntries {
    type Model = Entry;
    const SLUG: Option<&'static str> = Some("stepped-entries");

    fn form(form: Form<Entry>) -> Form<Entry, impl Complete> {
        form.step("What")
            .field(Entry::number)
            .field(Entry::kind)
            .step("How many")
            .field(Entry::quantity)
            .field(Entry::amount_cents)
            .money_minor(Currency::USD)
            .field(Entry::sent_on)
            .field(Entry::is_paid)
    }
}

/// The same form in tabs.
pub struct TabbedEntries;

#[navis::resource(input = StoreEntry)]
impl Resource for TabbedEntries {
    type Model = Entry;
    const SLUG: Option<&'static str> = Some("tabbed-entries");

    fn table(table: Table<Entry>) -> Table<Entry> {
        table
            .column(Entry::number)
            .editable()
            .searchable()
            .column(Entry::kind)
            .editable()
            .column(Entry::is_paid)
            .editable()
            .reorderable_columns()
    }

    fn form(form: Form<Entry>) -> Form<Entry, impl Complete> {
        form.tab("What")
            .field(Entry::number)
            .field(Entry::kind)
            .tab("How many")
            .field(Entry::quantity)
            .field(Entry::amount_cents)
            .money_minor(Currency::USD)
            .field(Entry::sent_on)
            .field(Entry::is_paid)
    }
}
