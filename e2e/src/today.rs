//! A page with blocks fetched on their own.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use navis::block::{Live, Stat};
use navis::{Page, PageContext};

use crate::user::User;

static ASKED: AtomicU32 = AtomicU32::new(0);
static TRIED: AtomicU32 = AtomicU32::new(0);

#[navis::page(label = "Today")]
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today")
        .add(Live::new(counted).refresh(Duration::from_secs(1)))
        .add(Live::new(breaks_once).lazy()))
}

async fn counted() -> navis::Result<Stat> {
    Ok(Stat::new("Asked", ASKED.fetch_add(1, Ordering::Relaxed)))
}

/// Fails the first time, so there is something to try again.
async fn breaks_once() -> navis::Result<Stat> {
    if TRIED.fetch_add(1, Ordering::Relaxed) == 0 {
        return Err(laravel::Error::msg("the first try fails"));
    }
    Ok(Stat::new("Came late", 1))
}
