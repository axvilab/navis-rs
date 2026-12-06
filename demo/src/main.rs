use std::process::ExitCode;

fn main() -> ExitCode {
    match app::app::configure() {
        Ok(app) => app.run(),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
