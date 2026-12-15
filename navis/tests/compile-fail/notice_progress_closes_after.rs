// A notice that follows a batch stays until the batch ends.
use std::time::Duration;

use laravel::queue::BatchId;
use navis::Notice;

fn sending(batch: BatchId) -> Notice {
    Notice::new("Sending the newsletter")
        .progress(batch)
        .closes_after(Duration::from_secs(5))
        .into()
}

fn main() {
    let _ = sending;
}
