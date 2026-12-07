use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("customers", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.string("city");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("orders", |table| {
            table.id();
            table.string("number").unique();
            table.big_integer("customer_id").index();
            table.string("status");
            table.big_integer("total_cents");
            table.timestamp("placed_at");
            table.timestamps();
        })
        .await
}
