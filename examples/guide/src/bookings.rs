//! The code of `docs/fields/settings.md`.

use laravel::Enum;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use navis::{Action, Currency, Filled, Form, Icon, PageContext, Resource, Table, Values};
use serde::{Deserialize, Serialize};

use crate::user::User;

#[model]
pub struct Booking {
    pub id: i64,
    pub reference: String,
    pub guest: String,
    pub status: BookingStatus,
    pub reason: Option<String>,
    pub deposit_cents: Option<i64>,
    pub notes: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BookingStatus {
    Requested,
    Confirmed,
    Cancelled,
}

#[laravel::input(fills = Booking)]
#[validate(anyone)]
pub struct StoreBooking {
    #[validate(required, max_length(12), unique(Booking::reference))]
    pub reference: Sometimes<String>,
    #[validate(required)]
    pub guest: String,
    pub status: BookingStatus,
    #[validate(required_if(status, "cancelled"))]
    pub reason: Sometimes<Option<String>>,
    pub deposit_cents: Option<i64>,
    pub notes: Option<String>,
}

fn managers(cx: &PageContext<User>) -> bool {
    cx.user().is_manager()
}

pub struct Bookings;

#[navis::resource(input = StoreBooking)]
impl Resource for Bookings {
    type Model = Booking;
    const ICON: Icon = Icon::BookOpen;

    fn table(table: Table<Booking>) -> Table<Booking> {
        table
            .column(Booking::reference)
            .column(Booking::guest)
            .column(Booking::status)
            .badge()
    }

    fn form(form: Form<Booking>) -> Form<Booking> {
        form.field(Booking::reference)
            .helper("Printed on the ticket.")
            .disabled_on_edit()
            .suffix_action(Action::new("Make a reference").icon(Icon::WandSparkles).run_form(
                async |_booking: Option<Booking>, _form: Values<Booking>| {
                    Ok(Filled::set(Booking::reference, laravel::str::random(8).to_uppercase()))
                },
            ))
            .field(Booking::guest)
            .label("Guest's name")
            .placeholder("As in the passport")
            .field(Booking::status)
            .field(Booking::reason)
            .visible_when(Booking::status, BookingStatus::Cancelled)
            .field(Booking::deposit_cents)
            .label("Deposit")
            .money_minor(Currency::EUR)
            .allowed(managers)
            .field(Booking::notes)
            .textarea()
            .wide()
    }
}
