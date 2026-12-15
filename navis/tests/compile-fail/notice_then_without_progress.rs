// What a notice says once its batch is done, and "Stop", need a batch to follow.
use navis::Notice;

fn main() {
    let _ = Notice::new("Sending the newsletter").then("The newsletter is sent");
    let _ = Notice::new("Sending the newsletter").cancellable();
}
