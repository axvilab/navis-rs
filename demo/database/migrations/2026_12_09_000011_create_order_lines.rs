use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
