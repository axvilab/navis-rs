use navis::block::Shortcuts;
use navis::{Page, PageContext};

use crate::models::User;

#[navis::page(dashboard)]
pub async fn dashboard(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Dashboard").add(Shortcuts::new()))
}
