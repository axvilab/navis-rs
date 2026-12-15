// Folding groups, entries under others, and links of the application's own, also from a function.
use laravel::model::model;
use navis::block::Badge;
use navis::{Icon, MenuGroup, MenuItem, MenuParent, Page, PageContext, Panel, Resource, url};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Receipt).sort(2).collapsible();
const SYSTEM: MenuGroup = MenuGroup::new("System").collapsed();

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Product;
}

pub struct Refunds;

#[navis::resource]
impl Resource for Refunds {
    type Model = Product;
    const GROUP: Option<MenuGroup> = Some(SALES);
    const SORT: i32 = 5;
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());
}

pub struct Notes;

#[navis::resource]
impl Resource for Notes {
    type Model = Product;
    const UNDER: Option<MenuParent> = Some(MenuParent::page::<help>());
}

#[navis::page]
async fn help(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Help"))
}

#[navis::page(under = Orders, sort = -1)]
async fn returns(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Returns"))
}

async fn failed_jobs(cx: &PageContext<User>) -> navis::Result<Option<Badge>> {
    Ok((cx.user().id == 1).then(|| Badge::new("3")))
}

fn queue() -> MenuItem<User> {
    MenuItem::link("Queue", "/horizon")
        .group(SYSTEM)
        .sort(9)
        .allowed(|cx: &PageContext<User>| cx.user().id == 1)
        .badge_using(async |cx: PageContext<User>| failed_jobs(&cx).await)
}

fn main() {
    let _ = Panel::<User>::new()
        .menu([
            MenuItem::link("Shop", "https://shop.example.com").icon(Icon::Store).new_tab(),
            queue(),
        ])
        .user_menu([
            MenuItem::link("Help", url::page::<help>()).icon(Icon::CircleQuestionMark),
            MenuItem::link(String::from("Status"), "/status").allowed(|cx: &PageContext<User>| cx.user().id == 1),
        ]);
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}
