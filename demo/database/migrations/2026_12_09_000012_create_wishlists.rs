use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("wishlists", |table| {
            table.big_integer("customer_id").index();
            table.big_integer("product_id").index();
        })
        .await
}
