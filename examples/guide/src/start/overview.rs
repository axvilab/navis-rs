use laravel::auth::{Access, policy};
use navis::block::{Grid, Stat};
use navis::{Columns, Icon, Page, PageContext};

use super::Supplier;
use crate::user::User;
use crate::values::Voyage;

#[navis::page(icon = Icon::Gauge)]
pub async fn fleet(_cx: PageContext<User>) -> navis::Result<Page> {
    let suppliers = Supplier::query().filter(Supplier::is_active.eq(true)).count().await?;
    let voyages = Voyage::query().count().await?;

    Ok(Page::new("Fleet").add(
        Grid::new(Columns::Two)
            .add(Stat::new("Active suppliers", suppliers))
            .add(Stat::new("Voyages", voyages)),
    ))
}

pub struct VoyagePolicy;

#[policy]
impl VoyagePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _voyage: &Voyage) -> bool {
        true
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    pub fn update(_user: &User, _voyage: &Voyage) -> bool {
        true
    }

    pub fn delete(_user: &User, voyage: &Voyage) -> Access {
        if voyage.arrived() {
            return Access::deny("A finished voyage stays on record");
        }
        Access::allow()
    }
}
