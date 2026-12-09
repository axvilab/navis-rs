use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("order_lines", |table| {
            table.id();
            table.big_integer("order_id").index();
            table.big_integer("product_id").index();
            table.integer("quantity");
            table.big_integer("price_cents");
            table.timestamps();
        })
        .await
}
