//! A field that offers what fits one kept from some users goes with it, so a new record must be
//! saved without it: one its input struct can't go without stops the application at start. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use laravel::Enum;
use laravel::model::model;
use navis::{Form, PageContext, Resource};
use serde::{Deserialize, Serialize};
use support::{User, app, sqlite};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Deck {
    Upper,
    Lower,
}

#[model]
pub struct Berth {
    pub id: i64,
    pub deck: Option<Deck>,
    pub below: Deck,
}

#[laravel::input(fills = Berth)]
#[validate(anyone)]
pub struct StoreBerth {
    pub deck: Option<Deck>,
    pub below: Deck,
}

pub struct Berths;

#[navis::resource(input = StoreBerth)]
impl Resource for Berths {
    type Model = Berth;

    fn form(form: Form<Berth>) -> Form<Berth> {
        form.field(Berth::deck)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .field(Berth::below)
            .choices_for(Berth::deck, |_: Deck| [Deck::Lower])
    }
}

#[tokio::test]
#[should_panic(
    expected = "keeps the field `below` from some users (it offers what fits `deck`, which is `.allowed(..)`), and a new record is saved without it then, so `StoreBerth::below` must be an `Option`/`Sometimes`"
)]
async fn a_required_field_can_t_wait_for_one_kept_back() {
    let _ = app(sqlite()).await;
}
