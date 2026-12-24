use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entries", |table| {
            table.id();
            table.string("number");
            table.string("kind");
            table.integer("quantity");
            table.big_integer("amount_cents");
            table.date("sent_on").nullable();
            table.boolean("is_paid");
        })
        .await
}
