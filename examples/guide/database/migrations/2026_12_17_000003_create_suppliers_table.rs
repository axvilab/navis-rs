use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("suppliers", |table| {
            table.id();
            table.string("name");
            table.string("email").nullable();
            table.big_integer("credit_limit_cents");
            table.date("partner_since").nullable();
            table.boolean("is_active");
            table.timestamps();
        })
        .await
}
