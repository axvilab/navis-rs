//! `navis:page`: writes a page of blocks.

use std::path::PathBuf;

use laravel::console::{Console, clap};
use laravel::container::Inject;

use super::source::Source;
use super::{names, refuse};
use crate::panel::State;
use crate::resource::words;

/// Write a page of the panel, built of blocks.
///
/// Nothing that exists is changed: the command writes one new file and prints the lines that add
/// it to the application.
#[derive(clap::Parser)]
#[command(name = "navis:page")]
pub(super) struct MakePage {
    /// The page, such as `Reports` or `sales report`. Asked for when left out.
    name: Option<String>,
    /// Make it the dashboard, the page at the panel's own address.
    #[arg(long)]
    dashboard: bool,
    /// The folder for the file, or the file itself, under `src`. `src/admin` by default.
    #[arg(long, value_name = "PATH")]
    path: Option<PathBuf>,
}

#[laravel::console::command]
impl MakePage {
    async fn handle(self, state: Inject<State>, console: &mut Console) -> laravel::Result<u8> {
        if self.dashboard
            && let Some(page) = state.0.dashboard
        {
            let why = format!("the panel already has a dashboard, the page `{}`", page.name);
            return Ok(refuse(console, &why));
        }
        let typed = match self.name {
            Some(name) => name,
            None => {
                let question = console
                    .ask("What is the page called?")
                    .required(true)
                    .validate(|name: &String| names::page(name).map(drop));
                if self.dashboard {
                    question.default("Dashboard").await?
                } else {
                    question.placeholder("Reports").await?
                }
            }
        };
        let planned = names::page(&typed).and_then(|name| {
            let base = laravel::config().app.base_path.clone();
            let source = Source::new(&base, self.path.as_deref(), &name)?;
            if !self.dashboard {
                let address = name.replace('_', "-");
                if names::is_reserved(&address) {
                    return Err(format!(
                        "`{}` is a page of the panel's own; give this one another name",
                        state.0.url(&format!("/{address}"))
                    ));
                }
                super::check_address(&state, &address)?;
            }
            source.write(&contents(&name, self.dashboard, state.0.user_type))?;
            Ok((name, source))
        });
        let (name, source) = match planned {
            Ok(planned) => planned,
            Err(why) => return Ok(refuse(console, &why)),
        };
        let what = if self.dashboard { "Dashboard" } else { "Page" };
        console.success(format!("{what} `{name}` created at `{}`.", source.shown()));
        super::print_lines(console, &source);
        Ok(0)
    }
}

/// The page's file, as `rustfmt` leaves it.
fn contents(name: &str, dashboard: bool, user: &str) -> String {
    let title = words(name);
    let (attribute, block) = if dashboard {
        // What the panel shows there without a page of the application's.
        ("#[navis::page(dashboard)]", "Shortcuts::new()")
    } else {
        ("#[navis::page]", "Text::new(\"Nothing here yet.\")")
    };
    let import = block.split("::").next().unwrap_or(block);
    let cx = format!("_cx: PageContext<{user}>");
    let mut signature = format!("pub async fn {name}({cx}) -> navis::Result<Page> {{");
    if signature.len() > super::WIDTH {
        signature = format!("pub async fn {name}(\n    {cx},\n) -> navis::Result<Page> {{");
    }
    format!(
        "use navis::block::{import};
use navis::{{Page, PageContext}};

use crate::models::{user};

{attribute}
{signature}
    Ok(Page::new({title:?}).add({block}))
}}
"
    )
}

#[cfg(test)]
mod tests {
    use super::contents;

    #[test]
    fn a_page_is_a_function_and_its_blocks() {
        assert_eq!(
            contents("reports", false, "User"),
            "use navis::block::Text;
use navis::{Page, PageContext};

use crate::models::User;

#[navis::page]
pub async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(\"Reports\").add(Text::new(\"Nothing here yet.\")))
}
"
        );
        assert!(
            contents("monthly_sales_report_by_country_and_city", false, "User").contains(
                "
pub async fn monthly_sales_report_by_country_and_city(
    _cx: PageContext<User>,
) -> navis::Result<Page> {
    Ok("
            )
        );
    }

    #[test]
    fn the_dashboard_starts_with_the_panels_own_shortcuts() {
        let file = contents("dashboard", true, "Staff");
        assert!(file.contains("use crate::models::Staff;"), "{file}");
        assert!(file.contains("#[navis::page(dashboard)]\npub async fn dashboard(_cx: PageContext<Staff>)"));
        assert!(file.contains("Ok(Page::new(\"Dashboard\").add(Shortcuts::new()))"));
    }
}
