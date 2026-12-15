// A notice follows a batch; one job has no progress.
use laravel::queue::JobId;
use navis::Notice;

fn sending(job: JobId) -> Notice {
    Notice::new("Sending the newsletter").progress(job).into()
}

fn main() {
    let _ = sending;
}
