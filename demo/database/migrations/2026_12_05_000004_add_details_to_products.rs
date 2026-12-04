use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("products", |table| {
            table.json("tags").nullable();
            table.json("finishes").nullable();
            table.json("contents").nullable();
            table.json("specs").nullable();
        })
        .await
}
