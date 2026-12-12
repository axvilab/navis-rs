use std::process::ExitCode;

fn main() -> ExitCode {
    // The demo reads `.env` from the folder it starts in. Without it there is no APP_KEY and every
    // page answers 400, so say so instead of serving broken pages.
    if !std::path::Path::new(".env").exists() {
        eprintln!("No .env here. Start the demo from its folder: cd demo && cp -n .env.example .env && cargo run");
        return ExitCode::FAILURE;
    }
    // The SQLite file lives in storage/app; without the folder every page fails with a
    // database error that doesn't say why.
    if !std::path::Path::new("storage/app").is_dir() {
        eprintln!(
            "No storage/app folder for the database. Create and fill it: mkdir -p storage/app && cargo run -- migrate && cargo run -- db:seed"
        );
        return ExitCode::FAILURE;
    }
    match app::app::configure() {
        Ok(app) => app.run(),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
