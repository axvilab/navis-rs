use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("collections", |table| {
            table.string("color").nullable();
        })
        .await
}
