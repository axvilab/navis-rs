use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bookings", |table| {
            table.id();
            table.string("reference").unique();
            table.string("guest");
            table.string("status");
            table.string("reason").nullable();
            table.big_integer("deposit_cents").nullable();
            table.text("notes").nullable();
            table.timestamps();
        })
        .await
}
