//! The code of `docs/fields/{text,numbers,dates}.md`.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time, Weekday};
use navis::{Currency, Form, Icon, Panel, Resource, Table};

use crate::start::VoyagePolicy;
use crate::user::User;

#[model]
pub struct Voyage {
    pub id: i64,
    pub name: String,
    pub port: String,
    pub cargo: Option<String>,
    pub report: Option<String>,
    pub crew: i32,
    pub distance: f64,
    pub freight_cents: i64,
    pub departs_on: Date,
    pub boards_at: Option<Time>,
    pub arrives_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Voyage {
    pub fn arrived(&self) -> bool {
        self.arrives_at.is_some_and(|at| at < laravel::now().timestamp())
    }
}

#[laravel::input(fills = Voyage)]
#[validate(anyone)]
pub struct StoreVoyage {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required)]
    pub port: String,
    pub cargo: Option<String>,
    pub report: Option<String>,
    #[validate(between(1, 40))]
    pub crew: i32,
    #[validate(min_value(0))]
    pub distance: f64,
    #[validate(min_value(0))]
    pub freight_cents: i64,
    pub departs_on: Date,
    pub boards_at: Option<Time>,
    pub arrives_at: Option<Timestamp>,
}

pub struct Voyages;

#[navis::resource(input = StoreVoyage, policy = VoyagePolicy)]
impl Resource for Voyages {
    type Model = Voyage;
    const ICON: Icon = Icon::Ship;

    fn table(table: Table<Voyage>) -> Table<Voyage> {
        table.column(Voyage::name).column(Voyage::departs_on)
    }

    fn form(form: Form<Voyage>) -> Form<Voyage> {
        form.field(Voyage::name)
            .placeholder("Where from and where to")
            .autofocus()
            .field(Voyage::port)
            .suggestions(["Gdansk", "Odesa", "Rotterdam"])
            .field(Voyage::cargo)
            .textarea()
            .field(Voyage::report)
            .markdown()
            .field(Voyage::crew)
            .field(Voyage::distance)
            .helper("In nautical miles.")
            .field(Voyage::freight_cents)
            .label("Freight")
            .money_minor(Currency::EUR)
            .field(Voyage::departs_on)
            .field(Voyage::boards_at)
            .field(Voyage::arrives_at)
    }
}

/// The guide's own panel leaves the first day to the language.
pub fn monday_first(panel: Panel<User>) -> Panel<User> {
    panel.first_day(Weekday::Monday)
}
