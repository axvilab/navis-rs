//! Fields that depend on others, several files, records picked together, checks while the form is
//! filled in, and work done by a queue.

use std::time::Duration;

use laravel::Enum;
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, BelongsToMany, model};
use laravel::queue;
use laravel::validation::Sometimes;
use navis::{Action, Actions, Complete, Done, Form, Icon, Notice, Resource, Table};
use serde::{Deserialize, Serialize};

use crate::fields::Harbor;
use crate::work::Task;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Boat {
    Canoe,
    Ferry,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Paddle,
    Diesel,
    Electric,
}

impl Boat {
    fn engines(self) -> Vec<Engine> {
        match self {
            Self::Canoe => vec![Engine::Paddle, Engine::Electric],
            Self::Ferry => vec![Engine::Diesel, Engine::Electric],
        }
    }
}

#[model]
pub struct Trip {
    pub id: i64,
    pub name: String,
    pub harbor_id: i64,
    pub task_id: Option<i64>,
    pub boat: Boat,
    pub engine: Engine,
    pub is_long: bool,
    pub nights: Option<i32>,
    pub gallery: Option<Json<Vec<String>>>,
    #[belongs_to]
    pub harbor: BelongsTo<Harbor>,
    #[belongs_to]
    pub task: BelongsTo<Option<Task>>,
    #[belongs_to_many]
    pub stops: BelongsToMany<Harbor>,
}

#[laravel::input(fills = Trip)]
#[validate(anyone)]
pub struct StoreTrip {
    #[validate(required, max_length(12))]
    pub name: String,
    pub harbor_id: i64,
    pub task_id: Option<i64>,
    pub boat: Boat,
    pub engine: Engine,
    pub is_long: bool,
    pub nights: Sometimes<Option<i32>>,
    #[fill(skip)]
    #[validate(max_items(4), each(image))]
    pub gallery: Vec<UploadedFile>,
    #[fill(skip)]
    pub stops: Vec<i64>,
}

pub struct Trips;

#[navis::resource(input = StoreTrip, relations(harbor, task), files(gallery), sync(stops))]
impl Resource for Trips {
    type Model = Trip;
    const ICON: Icon = Icon::Ship;

    fn table(table: Table<Trip>) -> Table<Trip> {
        table
            .column(Trip::name)
            .editable()
            .column(Trip::harbor)
            .column(Trip::is_long)
            .reorderable_columns()
    }

    fn form(form: Form<Trip>) -> Form<Trip, impl Complete> {
        form.precognitive(true)
            .field(Trip::name)
            .field(Trip::harbor)
            .field(Trip::task)
            .options_for(Trip::harbor, |tasks, harbor: i64| {
                tasks.filter(Task::harbor_id.eq(harbor))
            })
            .field(Trip::boat)
            .field(Trip::engine)
            .choices_for(Trip::boat, |boat: Boat| boat.engines())
            .field(Trip::is_long)
            .field(Trip::nights)
            .visible_when(Trip::is_long, true)
            .field(Trip::stops)
            .field(Trip::gallery)
    }

    fn actions(actions: Actions<Trip>) -> Actions<Trip> {
        actions.bulk(Action::new("Sail").run_many(async |trips: Vec<Trip>| {
            // A few jobs for each, so the bar is seen moving, and enough of South's to stop it on the way.
            let legs = trips.iter().flat_map(|trip| {
                let legs = if trip.name == "South" { 40 } else { 4 };
                (0..legs).map(move |leg| Leg { trip: trip.id, leg })
            });
            let batch = queue::batch(legs).allow_failures().await?;
            Ok(Done::notice(
                Notice::new("Sailing")
                    .progress(batch)
                    .then("Everyone is back")
                    .cancellable(),
            ))
        }))
    }
}

#[derive(queue::Queueable)]
pub struct Leg {
    trip: i64,
    leg: u8,
}

#[queue::job]
impl Leg {
    async fn handle(self) {
        tokio::time::sleep(Duration::from_millis(400)).await;
        tracing::info!("Trip {} sailed its leg {}", self.trip, self.leg);
    }
}
