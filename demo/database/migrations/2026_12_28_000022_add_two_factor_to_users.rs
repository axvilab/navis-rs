use laravel::db::Transaction;

/// The key of a user's authenticator app and their recovery codes, encrypted.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.text("two_factor").nullable();
        })
        .await
}
