//! `navis:plugin`: writes a crate that adds to the panel.

use std::path::PathBuf;

use laravel::console::{Console, clap};
use laravel::container::Inject;
use laravel::str::Str;

use super::source::Package;
use super::{names, refuse};
use crate::panel::State;
use crate::resource::words;

/// Write a plugin of the panel: a crate of its own, with a page to begin with.
///
/// Nothing that exists is changed: the command writes the crate and prints the lines that add it
/// to the application.
#[derive(clap::Parser)]
#[command(name = "navis:plugin")]
pub(super) struct MakePlugin {
    /// The plugin, such as `Activity log`; its crate is `navis-activity-log`. Asked for when left
    /// out.
    name: Option<String>,
    /// The folder for the crate. `packages` by default.
    #[arg(long, value_name = "PATH")]
    path: Option<PathBuf>,
}

#[laravel::console::command]
impl MakePlugin {
    async fn handle(self, state: Inject<State>, console: &mut Console) -> laravel::Result<u8> {
        let typed = match self.name {
            Some(name) => name,
            None => {
                console
                    .ask("What is the plugin called?")
                    .placeholder("Activity log")
                    .required(true)
                    .validate(|name: &String| names::plugin(name).map(drop))
                    .await?
            }
        };
        let planned = names::plugin(&typed).and_then(|name| {
            super::check_page_address(&state, &name)?;
            let krate = format!("navis-{}", name.replace('_', "-"));
            let base = laravel::config().app.base_path.clone();
            let package = Package::new(&base, self.path.as_deref(), &krate)?;
            package.write(&manifest(&krate), &contents(&name, &krate))?;
            Ok((name, krate, package))
        });
        let (name, krate, package) = match planned {
            Ok(planned) => planned,
            Err(why) => return Ok(refuse(console, &why)),
        };
        let plugin = name.studly();
        console.success(format!("Plugin `{plugin}` created at `{}`.", package.shown()));
        console.note(
            "Add to `[dependencies]` in `Cargo.toml`:",
            format!("{krate} = {{ path = \"{}\" }}", package.shown()),
        );
        console.note(
            "Add to the panel:",
            format!(".plugin({}::{plugin})", krate.replace('-', "_")),
        );
        Ok(0)
    }
}

/// The crate's `Cargo.toml`, with the versions this panel is built with.
fn manifest(krate: &str) -> String {
    let navis = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));
    format!(
        "[package]
name = \"{krate}\"
version = \"0.1.0\"
edition = \"2024\"

[dependencies]
laravel-rust = {{ version = \"0.4\", default-features = false, features = [\"database\"] }}
navis = \"{navis}\"

# The application chooses its database; the plugin's own tests need one.
[dev-dependencies]
laravel-rust = {{ version = \"0.4\", default-features = false, features = [\"database-sqlite\"] }}
"
    )
}

/// The crate's `src/lib.rs`, as `rustfmt` leaves it.
fn contents(name: &str, krate: &str) -> String {
    let title = words(name);
    let plugin = name.studly();
    let mut signature = format!("pub async fn {name}<U: PanelUser>(_cx: PageContext<U>) -> navis::Result<Page> {{");
    if signature.len() > super::WIDTH {
        signature =
            format!("pub async fn {name}<U: PanelUser>(\n    _cx: PageContext<U>,\n) -> navis::Result<Page> {{");
    }
    format!(
        "//! {title}: a plugin for the Navis admin panel.

use laravel::foundation::ServiceProvider;
use navis::block::Text;
use navis::{{Extension, Page, PageContext, PanelUser, Plugin}};

/// Added to a panel with `.plugin({plugin})`.
pub struct {plugin};

impl ServiceProvider for {plugin} {{}}

impl<U: PanelUser> Plugin<U> for {plugin} {{
    const NAME: &'static str = {krate:?};

    fn extend(&self, panel: Extension<U>) -> Extension<U> {{
        panel.page::<{name}>()
    }}
}}

#[navis::page(plugin)]
{signature}
    Ok(Page::new({title:?}).add(Text::new(\"Nothing here yet.\")))
}}
"
    )
}

#[cfg(test)]
mod tests {
    use super::{contents, manifest};

    #[test]
    fn the_crate_asks_for_the_framework_the_panel_is_built_with() {
        let version = |manifest: &str| {
            let (_, rest) = manifest.split_once("laravel-rust = { version = \"").unwrap();
            rest.split_once('"').unwrap().0.to_owned()
        };
        assert_eq!(
            version(&manifest("navis-notes")),
            version(include_str!("../../Cargo.toml"))
        );
    }

    #[test]
    fn a_long_name_is_wrapped() {
        let file = contents("monthly_sales_report_by_country_and_city", "navis-x");
        assert!(
            file.contains(
                "
pub async fn monthly_sales_report_by_country_and_city<U: PanelUser>(
    _cx: PageContext<U>,
) -> navis::Result<Page> {
    Ok("
            ),
            "{file}"
        );
    }
}
