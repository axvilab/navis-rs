//! The search's `ILIKE` folds the case of every alphabet, as `AllRows` does, not only of ASCII.

use laravel::Application;
use laravel_duckdb::{self as duck, RegistersDuckDb};

#[tokio::test]
async fn ilike_folds_the_case_of_every_alphabet() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .refresh_duckdb()
        .create();
    let found = app
        .scope(async || {
            duck::query!("SELECT 'Київ' ILIKE '%КИЇВ%' AND 'Ärger' ILIKE '%äRG%' AND 'Ωμέγα' ILIKE '%ΩΜΈ%'")
                .scalar::<bool>()
                .await
        })
        .await?;
    assert_eq!(found, Some(true));
    Ok(())
}
