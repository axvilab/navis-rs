use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name");
            table.string("sku").unique();
            table.string("category");
            table.big_integer("price_cents");
            table.integer("stock").default(0);
            table.string("status");
            table.boolean("is_featured").default(false);
            table.date("released_on").nullable();
            table.timestamps();
        })
        .await
}
