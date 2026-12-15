//! The shop's queued work: an invoice by mail for each order, and who runs it.

use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::process::Process;
use laravel::queue::{Queueable, job};
use laravel::task;

use crate::models::{Order, OrderStatus};

/// Mails an order's invoice, or would: the shop has no mail server, so it only takes as long as
/// one does. An order that was cancelled has no invoice to send.
#[derive(Queueable)]
pub struct SendInvoice {
    pub order_id: i64,
}

#[job(name = "invoices.send", tries = 1)]
impl SendInvoice {
    async fn handle(self) -> laravel::Result<()> {
        task::sleep(200.milliseconds()).await;
        let order = Order::find_or_fail(self.order_id).await?;
        if order.status == OrderStatus::Cancelled {
            return Err(laravel::Error::msg(format!(
                "the order {} was cancelled: there is no invoice to send",
                order.number
            )));
        }
        Ok(())
    }
}

/// Runs the queue's jobs beside the server, so the demo is one command: once a second it looks
/// for jobs and, when there are some, starts the framework's own worker, which leaves when none
/// is left. An application in production keeps `queue:work` running by itself.
pub fn with_worker(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_ticks(|ticks, _| {
        ticks
            .every(1.second(), work)
            .name("queue-worker")
            .when(|host| host.is_server());
    })
}

async fn work() -> laravel::Result<()> {
    // Without the queue's tables there are no jobs either: `cargo run -- migrate` makes them.
    let waiting = db::table("jobs").filter(col("reserved_at").is_null()).exists().await;
    if !waiting.unwrap_or(false) {
        return Ok(());
    }
    let demo = std::env::current_exe()?.display().to_string();
    // What it says shows with the server's log, a mail's link to reset a password among it.
    Process::new([demo.as_str(), "queue:work", "--stop-when-empty"])
        .forever()
        .quietly()
        .on_output(|output| eprint!("{}", output.text()))
        .run()
        .await?;
    Ok(())
}
