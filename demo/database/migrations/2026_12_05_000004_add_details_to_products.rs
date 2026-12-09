use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("products", |table| {
            table.json("tags").nullable();
            table.json("finishes").nullable();
            table.json("contents").nullable();
            table.json("specs").nullable();
        })
        .await
}
