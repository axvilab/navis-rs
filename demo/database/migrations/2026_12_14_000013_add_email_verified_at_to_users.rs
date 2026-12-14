use laravel::db::Transaction;

/// When a user verified their email address. The accounts there already count as verified.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.timestamp("email_verified_at").nullable();
        })
        .await?;
    tx.query("UPDATE users SET email_verified_at = CURRENT_TIMESTAMP")
        .statement()
        .await?;
    Ok(())
}
