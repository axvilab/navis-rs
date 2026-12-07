use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("collections", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("collection_product", |table| {
            table.big_integer("collection_id").index();
            table.big_integer("product_id").index();
            table.boolean("featured").default(false);
        })
        .await
}
