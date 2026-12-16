//! Activity log: a plugin for the Navis admin panel.

use laravel::foundation::ServiceProvider;
use navis::block::Text;
use navis::{Extension, Page, PageContext, PanelUser, Plugin};

/// Added to a panel with `.plugin(ActivityLog)`.
pub struct ActivityLog;

impl ServiceProvider for ActivityLog {}

impl<U: PanelUser> Plugin<U> for ActivityLog {
    const NAME: &'static str = "navis-activity-log";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel.page::<activity_log>()
    }
}

#[navis::page(plugin)]
pub async fn activity_log<U: PanelUser>(_cx: PageContext<U>) -> navis::Result<Page> {
    Ok(Page::new("Activity log").add(Text::new("Nothing here yet.")))
}
