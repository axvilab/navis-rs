use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("collections", |table| {
            table.integer("position").nullable();
        })
        .await
}
