use navis::block::Text;
use navis::{Page, PageContext};

use crate::models::User;

#[navis::page]
pub async fn sales_report(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Sales report").add(Text::new("Nothing here yet.")))
}
