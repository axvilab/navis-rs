use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("addresses", |table| {
            table.id();
            table.big_integer("customer_id").index();
            table.string("street");
            table.string("city");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .alter("orders", |table| {
            table.big_integer("address_id").nullable();
        })
        .await
}
