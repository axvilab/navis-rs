use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("products", |table| {
            table.big_integer("cost_cents").nullable();
        })
        .await?;
    tx.schema()
        .alter("users", |table| {
            table.boolean("sees_costs").default(false);
        })
        .await
}
