//! What the panel's layout needs on every page: the brand, the menu, the user and their menu.

use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::i18n;
use crate::menu::{Items, Link, arranged};
use crate::panel::{Navigation, Settings};
use crate::resource::Kind;
use crate::user::PanelUser;
use crate::{Color, Density, Icon, Language, MenuGroup};

/// The session key of the language a user picked.
pub(crate) const LANGUAGE_KEY: &str = "navis.language";
/// The session key of the page a guest wanted before they were sent to sign in.
pub(crate) const NEXT_KEY: &str = "navis.next";

/// The session key of the notices to show on the next page.
pub(crate) const NOTICES_KEY: &str = "navis.notices";

/// The cookie that keeps the theme a user picked in their menu.
pub(crate) const THEME_COOKIE: &str = "navis_theme";
/// The cookie that keeps the density a user picked in their menu.
pub(crate) const DENSITY_COOKIE: &str = "navis_density";

/// The colours a user picked: light, dark, or as their system says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

impl Theme {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    /// The theme `as_str` names, else `None`.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        [Self::Light, Self::Dark, Self::System]
            .into_iter()
            .find(|theme| theme.as_str() == name)
    }
}

/// How a user's pages look: the theme and density they picked, kept in cookies so the page is
/// drawn by them with or without the script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub theme: Theme,
    pub density: Density,
}

/// The look of this request: what the user picked where the panel lets them, else the panel's.
pub(crate) fn look(settings: &Settings, request: &Request) -> Look {
    let picked = |name: &str| request.cookie(name);
    let theme = picked(THEME_COOKIE)
        .filter(|_| settings.theme_switch)
        .and_then(|name| Theme::parse(&name))
        .unwrap_or(match settings.default_mode {
            crate::theme::Mode::Light => Theme::Light,
            crate::theme::Mode::Dark => Theme::Dark,
            _ => Theme::System,
        });
    let density = picked(DENSITY_COOKIE)
        .filter(|_| settings.density_switch)
        .and_then(|name| Density::parse(&name))
        .unwrap_or(settings.density);
    Look { theme, density }
}

/// A message shown in the corner of the next page, such as "Deleted".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notice {
    pub title: String,
    pub body: Option<String>,
    /// Its body is Markdown.
    #[serde(default)]
    pub markdown: bool,
    /// Read from `tone` too: notices kept in a session before colours had one name.
    #[serde(alias = "tone")]
    pub color: Color,
    /// An icon's name, in place of the colour's.
    #[serde(default)]
    pub icon: Option<String>,
    /// Closes by itself after this many milliseconds, in place of its colour's habit.
    #[serde(default)]
    pub closes_after: Option<u64>,
    /// Stays until it is closed.
    #[serde(default)]
    pub stays_open: bool,
    /// A link inside it: its text and where it leads.
    #[serde(default)]
    pub link: Option<(String, String)>,
    /// Its buttons, as their blocks are drawn from. They name an action and a record and are
    /// trusted with nothing: the action asks who may run it.
    #[serde(default)]
    pub actions: Vec<Value>,
    /// `sm`, `md` or `lg`.
    #[serde(default)]
    pub size: Option<String>,
    /// The batch of queued jobs it follows.
    #[serde(default)]
    pub batch: Option<crate::progress::Follow>,
}

impl Notice {
    pub(crate) fn new(color: Color, title: String) -> Self {
        Self {
            title,
            body: None,
            markdown: false,
            color,
            icon: None,
            closes_after: None,
            stays_open: false,
            link: None,
            actions: Vec::new(),
            size: None,
            batch: None,
        }
    }

    /// The notice as a page shows it: good news closes after `close_after` milliseconds, bad
    /// news and a notice with buttons stay until they are closed, unless the notice says
    /// otherwise. Its buttons are blocks still to be drawn.
    pub(crate) fn view(&self, close_after: u64) -> Value {
        if let Some(follow) = &self.batch {
            return self.following(follow);
        }
        let (icon, habit) = match self.color {
            Color::Warning => (Icon::TriangleExclamationPoint, None),
            Color::Danger => (Icon::CircleX, None),
            Color::Success => (Icon::CircleCheck, Some(close_after)),
            _ => (Icon::Info, Some(close_after)),
        };
        let habit = habit.filter(|_| self.actions.is_empty());
        let icon = self.icon.as_deref().and_then(Icon::from_name).unwrap_or(icon);
        let duration = if self.stays_open {
            None
        } else {
            self.closes_after.or(habit)
        };
        let status = self.color.as_str();
        json!({
            "title": self.title,
            "body": self.body.as_ref().filter(|_| !self.markdown),
            "body_html": self.body.as_ref().filter(|_| self.markdown).map(|text| crate::markdown::to_html(text)),
            "status": status,
            "icon": icon.svg("nv-icon"),
            "icon_name": icon.name(),
            "duration": duration,
            "link": self.link.as_ref().and_then(|(label, url)| {
                let url = crate::url::link_address(url.clone())?;
                Some(json!({ "label": label, "url": url }))
            }),
            "actions": self.actions,
            "size": self.size,
            "batch": null,
            "progress": null,
        })
    }

    /// The notice while the batch it follows runs: it stays, says nothing yet of good or bad, and
    /// has a bar, which is empty until the batch was asked about.
    pub(crate) fn following(&self, follow: &crate::progress::Follow) -> Value {
        let running = Self {
            color: Color::Info,
            stays_open: true,
            batch: None,
            ..self.clone()
        };
        let mut view = running.view(0);
        view["batch"] = Value::from(follow.id());
        view["progress"] = follow.view(&self.title);
        view
    }
}

/// The notices as an answer's header gives them to the page's script, their buttons drawn.
pub(crate) fn drawn_views(settings: &Settings, notices: &[Notice]) -> laravel::Result<Vec<Value>> {
    let close_after = close_after(settings);
    notices.iter().map(|notice| drawn(notice.view(close_after))).collect()
}

/// A notice's view with its buttons and its bar drawn, as `partials/notices-json.html` draws
/// them for a page.
pub(crate) fn drawn(mut view: Value) -> laravel::Result<Value> {
    let draw = |template: &str, data: Value| -> laravel::Result<Value> {
        Ok(Value::from(laravel::view::view(template, data).render()?.into_string()))
    };
    view["actions"] = match view["actions"].take() {
        Value::Array(nodes) if !nodes.is_empty() => draw("navis::partials.blocks", json!({ "nodes": nodes }))?,
        _ => Value::Null,
    };
    if !view["progress"].is_null() {
        view["progress"] = draw(
            "navis::partials.notice-progress",
            json!({ "progress": view["progress"].take() }),
        )?;
    }
    Ok(view)
}

/// What a button that runs a row action is drawn from: the action's address, and its label for a
/// button without one. `resource` and `name` are what [`Button::action`](crate::block::Button)
/// was given.
///
/// # Errors
///
/// With what is wrong, when the panel has no such resource or it lists no such row action.
pub(crate) fn row_action(settings: &Settings, resource: &str, name: &str) -> Result<Value, String> {
    let Some(of) = settings.resources.get(resource) else {
        return Err(format!(
            "Navis: `Button::action` runs `{name}` of `{resource}`, a resource this panel doesn't have"
        ));
    };
    if let Some(action) = of.action(Kind::Row, name) {
        return Ok(json!({
            "url": settings.url(&format!("/{resource}/{}/{name}", Kind::Row.path())),
            "label": action.label,
        }));
    }
    Err(if of.action(Kind::Bulk, name).is_some() {
        format!(
            "Navis: `Button::action` runs `{name}`, which `{resource}` lists as a bulk action; a button runs a row action, `.row(Action::new(..))`"
        )
    } else {
        format!(
            "Navis: `Button::action` runs `{name}`, which `{resource}` doesn't list; add `.row(Action::new(..))` with that name to its `fn actions`"
        )
    })
}

/// A notice with its captions, its title, its link's text and its buttons', in the user's language. Its body
/// is free text, which may be data, and stays as it was written.
pub(crate) fn translated(settings: &Settings, lang: &str, mut notice: Notice) -> Notice {
    let text = |key: &str| settings.i18n.get(lang, key, &[]);
    notice.title = text(&notice.title);
    notice.link = notice.link.map(|(label, url)| (text(&label), url));
    if let Some(follow) = &mut notice.batch {
        follow.then = follow.then.as_deref().map(text);
    }
    let names = i18n::Names {
        i18n: &settings.i18n,
        lang,
    };
    for action in &mut notice.actions {
        crate::block::translate_captions(action, &names);
    }
    notice
}

/// How long good news stays, in milliseconds, as the panel says.
pub(crate) fn close_after(settings: &Settings) -> u64 {
    u64::try_from(settings.notices_close_after.as_millis()).unwrap_or(u64::MAX)
}

/// The notices sent with `Notice::send` while this page was drawn, for the layout, which asks
/// twice: first with `keep`, for those it shows as callouts, and last, once the page's own code
/// has run, for those the script shows.
pub(crate) fn sent_views(settings: &Settings, lang: &str, keep: bool) -> Vec<Value> {
    let sent = if keep {
        crate::action::sent()
    } else {
        crate::action::take_sent()
    };
    sent.into_iter()
        .map(|notice| translated(settings, lang, notice).view(close_after(settings)))
        .collect()
}

/// Who is looking at the panel, and what surrounds every page they see.
pub(crate) struct Visitor<'a, U> {
    pub lang: &'a str,
    pub look: Look,
    /// `None` on the sign-in page.
    pub user: Option<&'a U>,
    /// The addresses of the resources the user may see, for the menu.
    pub resources: &'a [String],
    /// The addresses of the application's pages the user may open, for the menu.
    pub pages: &'a [String],
    pub notices: &'a [Notice],
    /// The batches of queued jobs the user follows.
    pub followed: &'a [crate::progress::Followed],
    /// The menu's badges, by the address of the resource or page they stand beside.
    pub badges: &'a BTreeMap<String, Value>,
    /// The application's own entries of the menu and of the user menu that the user gets.
    pub items: &'a Items,
    /// How many of the notices kept for the user aren't read.
    pub unread: u64,
}

impl<'a, U> Visitor<'a, U> {
    /// Whoever isn't signed in: the panel's name, look and languages, and no menu.
    pub(crate) const fn guest(lang: &'a str, look: Look) -> Self {
        Self {
            lang,
            look,
            user: None,
            resources: &[],
            pages: &[],
            notices: &[],
            followed: &[],
            badges: const { &BTreeMap::new() },
            items: const { &Items::NONE },
            unread: 0,
        }
    }
}

/// The language of this request: the one the user picked, else the browser's, else the panel's.
pub(crate) fn language(settings: &Settings, request: &Request) -> String {
    let picked: Option<String> = request.session().ok().and_then(|session| session.get(LANGUAGE_KEY));
    let lang = picked
        .and_then(|code| settings.i18n.enabled(&code))
        .unwrap_or_else(|| settings.i18n.pick(request.header("accept-language")));
    // Templates and the framework's messages come in this language without being told each time.
    crate::i18n::speak(&lang);
    lang
}

/// Answers the panel's requests in their reader's language from the start, so the framework words
/// what is wrong with a form in it.
#[laravel::http::middleware]
pub(crate) async fn speak_reader_s_language(
    request: Request,
    next: laravel::http::Next,
    settings: Arc<Settings>,
) -> laravel::http::Response {
    language(&settings, &request);
    next.run(request).await
}

/// One page of the panel, as its handler describes it.
pub(crate) struct Page<'a> {
    /// The page's title.
    pub title: String,
    /// The path of the menu item the page belongs to, relative to the panel.
    pub current: &'a str,
}

/// The day the calendar's weeks start on in `lang`, Sunday as 0: the panel's, else the
/// language's.
pub(crate) fn first_day(settings: &Settings, lang: &str) -> i8 {
    settings
        .first_day
        .unwrap_or_else(|| crate::format::first_day(lang))
        .to_sunday_zero_offset()
}

/// The zone of the panel's clock, by its IANA name, for the calendar's "today" and "now".
pub(crate) fn time_zone(settings: &Settings) -> &str {
    settings.timezone.iana_name().unwrap_or("UTC")
}

/// The data of the layout for `page`.
pub(crate) fn context<U: PanelUser>(settings: &Settings, visitor: &Visitor<'_, U>, page: &Page<'_>) -> Value {
    let (lang, user) = (visitor.lang, visitor.user);
    let text = |key: &str| settings.i18n.get(lang, key, &[]);
    let url = |path: &str| settings.url(path);
    let home = url("/");

    let navigation = navigation(settings, lang, visitor, page.current);
    let notices: Vec<Value> = visitor
        .notices
        .iter()
        .map(|notice| notice.view(close_after(settings)))
        .chain(visitor.followed.iter().map(|followed| followed.tell(settings, lang)))
        .collect();

    let sign_out = json!({
        "label": text("Sign out"),
        "url": url("/logout"),
        "icon": Icon::LogOut.svg("nv-icon"),
        "new_tab": false,
        "color": "gray",
        "post": true,
        "confirm": [
            text("Sign out?"),
            text("Anything not saved on this page will be lost."),
            text("Sign out"),
        ],
    });

    // The profile page, first in the menu, when the panel has one.
    let profile = settings.profile.map(|_| {
        json!({
            "label": text("Profile"),
            "url": url("/profile"),
            "icon": Icon::CircleUser.svg("nv-icon"),
            "new_tab": false,
            "color": "gray",
            "post": false,
            "confirm": null,
        })
    });

    // The application's own entries, set apart above "Sign out".
    let own: Vec<Value> = visitor
        .items
        .user_menu
        .iter()
        .map(|item| {
            json!({
                "label": text(&item.label),
                "url": item.url(),
                "icon": item.icon.map(|icon| icon.svg("nv-icon")),
                "new_tab": item.new_tab,
                "color": "gray",
                "post": false,
                "confirm": null,
            })
        })
        .collect();
    let own = if own.is_empty() { Vec::new() } else { vec![own] };

    // The mark and the name side by side; the mark alone as an image for the folded sidebar and
    // the tab's icon.
    let logo = format!(
        r#"{}<span class="nv-brand-name">{}</span>"#,
        settings.mark,
        crate::html::escape(&settings.brand)
    );
    let mark_url = format!("data:image/svg+xml,{}", data_url(&settings.mark));
    // The application's own mark is the tab's icon too; until it sets one, the layout links
    // Navis's logo.
    let favicon = settings
        .favicon
        .clone()
        .or_else(|| (settings.mark != crate::panel::DEFAULT_MARK).then(|| mark_url.clone()));
    let (logo_url, dark_logo, logo_height) = match &settings.logo {
        Some((url, dark, height)) => (Some(url.clone()), dark.clone(), height.clone()),
        None => (None, None, "1.9rem".to_owned()),
    };

    let languages: Vec<Value> = settings
        .i18n
        .languages()
        .iter()
        .map(|language| json!({ "code": language.code(), "tag": language.tag(), "name": language.name() }))
        .collect();
    let user_view = user.map(|user| json!({ "name": user.name(), "email": user.email() }));
    let name = user.map(PanelUser::name).unwrap_or_default();
    let email = user.map(PanelUser::email).unwrap_or_default();
    let initials = Some(initials_of(&name))
        .filter(|initials| !initials.is_empty())
        .unwrap_or_else(|| initials_of(&email));

    let mut context = json!({
        "lang": lang,
        // As `lang=""` reads it: `pt-BR` for `pt_BR`.
        "lang_tag": Language::custom(lang).tag(),
        "first_day": first_day(settings, lang),
        "time_zone": time_zone(settings),
        // How many columns a form lays its fields out in, unless it says.
        "form_columns": settings.form_columns.count(),
        "dir": if i18n::is_rtl(lang) { "rtl" } else { "ltr" },
        "density": visitor.look.density.as_str(),
        "theme": {
            "choice": visitor.look.theme.as_str(),
            "css": settings.theme_css,
            "light_frame": settings.light_frame,
            "stylesheets": settings.stylesheets,
            "switcher": settings.theme_switch,
        },
        "top_navigation": settings.navigation == Navigation::Top,
        // A page's own content width, as CSS; the layout's by default.
        "content_width": null,
        "has_navigation": user.is_some(),
        "title": page.title,
        "current": page.current,
        "brand": {
            "name": settings.brand,
            // "HS" for "Harbor Supplies", "N" for "Navis": what fills the pages before the panel.
            "initials": initials_of(&settings.brand),
            "favicon": favicon,
            "mark": mark_url,
            // A logo of the application's own takes the place of the mark and the name.
            "logo_html": if logo_url.is_some() { None } else { Some(logo) },
            "logo": logo_url,
            "dark_logo": dark_logo,
            "logo_height": logo_height,
        },
        "user_density_switch": settings.density_switch,
        "panel": settings.path,
        "home": home,
        "navigation": navigation,
        "user": user_view,
        "user_menu": { "above": profile.into_iter().collect::<Vec<_>>(), "groups": own, "sign_out": sign_out },
        "user_avatar_src": user.and_then(PanelUser::avatar_url),
        "user_avatar_hue": hue_of(&email),
        "user_initials": initials,
        "languages": languages,
        "notice_position": settings.notice_position.unwrap_or_default().as_str(),
        "flashed_notifications": notices,
        // What a failed request in the page says, by status, else "default". Inside a <script>.
        "error_notifications": json!({
            "default": { "title": text("Something went wrong"), "body": text("Nothing was changed. Try again in a moment.") },
            "403": { "title": text("You may not do this"), "body": "" },
            "404": { "title": text("This record is gone"), "body": text("Someone may have deleted it. Reload the page to see what is left.") },
        })
        .to_string()
        .replace("</", "<\\/"),
        // The page header's parts a page may set: the trail above the heading, the link back
        // to the level above on a narrow window, a line under the heading and its button.
        "breadcrumbs": [],
        "back": null,
        "heading": page.title,
        "subheading": null,
        "header_action": null,
    });
    // Unless the panel says where notices pop up, a narrow window shows them at its foot.
    context["notices_at_foot"] = Value::from(settings.notice_position.is_none());
    // The bell of the top bar, when the panel has one.
    context["bell"] = match user {
        Some(_) if settings.bell => json!({
            "url": url("/_notices"),
            "count_url": url("/_notices/count"),
            "latest_url": url("/_notices/latest"),
            "unread": visitor.unread,
        }),
        _ => Value::Null,
    };
    // How many of a field's picked records show before "+N".
    context["chip_values"] = Value::from(settings.chip_values);
    // The search in the top bar: where it asks, and after how long a pause in typing.
    context["panel_search"] = match user {
        Some(_) if settings.search.is_some() => json!({
            "url": url("/_search"),
            "pause": u64::try_from(settings.debounce.as_millis()).unwrap_or(u64::MAX),
        }),
        _ => Value::Null,
    };
    context
}

/// The menu: the dashboard, then the entries the user gets, each group under its heading and each
/// entry with those under it, in the order [`arranged`] puts them.
fn navigation<U>(settings: &Settings, lang: &str, visitor: &Visitor<'_, U>, current: &str) -> Value {
    let drawn = |link: Link<'_>| match link {
        Link::Resource(info) => {
            let path = format!("/{}", info.slug);
            entry(
                settings,
                visitor,
                current,
                &path,
                &info.plural(&settings.i18n, lang),
                info.icon,
            )
        }
        Link::Page(slug, page) => {
            let label = settings.i18n.get(lang, page.label, &[]);
            let icon = page.icon.unwrap_or(Icon::File);
            entry(settings, visitor, current, &format!("/{slug}"), &label, icon)
        }
        Link::Item(item, badge) => json!({
            "url": item.url(),
            "label": settings.i18n.get(lang, &item.label, &[]),
            "new_tab": item.new_tab,
            "active": false,
            "icon": item.icon.unwrap_or(Icon::Link).svg("nv-nav-icon"),
            "badge": badge,
        }),
    };
    let active = |item: &Value| item["active"] == true;
    let mut groups: Vec<(Option<MenuGroup>, Vec<Value>)> =
        arranged(settings, visitor.resources, visitor.pages, visitor.items)
            .into_iter()
            .map(|(group, nodes)| {
                let items = nodes.into_iter().map(|node| {
                    let mut item = drawn(node.link);
                    let children: Vec<Value> = node.children.into_iter().map(drawn).collect();
                    item["open"] = Value::from(active(&item) || children.iter().any(active));
                    // The colour of a badge inside, for a place that hides the entries under it.
                    item["badge_inside"] = first_badge(&children);
                    item["children"] = Value::from(children);
                    item
                });
                (group, items.collect())
            })
            .collect();
    // The entries without a group are always first, and before them the dashboard.
    if let Some((_, top)) = groups.first_mut() {
        let label = settings.dashboard.map_or("Dashboard", |page| page.label);
        let icon = settings.dashboard.and_then(|page| page.icon);
        let mut home = entry(
            settings,
            visitor,
            current,
            "/",
            &settings.i18n.get(lang, label, &[]),
            icon.unwrap_or(Icon::LayoutDashboard),
        );
        home["open"] = Value::from(false);
        home["badge_inside"] = Value::Null;
        home["children"] = Value::Array(Vec::new());
        top.insert(0, home);
    }
    groups
        .into_iter()
        .map(|(group, items)| {
            let badge_inside = match first_badge(&items) {
                Value::Null => items
                    .iter()
                    .map(|item| item["badge_inside"].clone())
                    .find(|color| !color.is_null())
                    .unwrap_or(Value::Null),
                color => color,
            };
            json!({
                "key": group.map_or("", |group| group.label),
                "label": group.map(|group| crate::resource::group_label(group.label, &settings.i18n, lang)),
                "collapsible": group.is_some_and(|group| group.collapsible),
                "collapsed": group.is_some_and(|group| group.collapsed),
                "active": items.iter().any(|item| active(item) || item["open"] == true),
                "icon": group.and_then(|group| group.icon).map(|icon| icon.svg("nv-nav-icon")),
                "badge_inside": badge_inside,
                "items": items,
            })
        })
        .collect()
}

/// An entry of the menu that leads to `path` in the panel, with its badge.
fn entry<U>(
    settings: &Settings,
    visitor: &Visitor<'_, U>,
    current: &str,
    path: &str,
    label: &str,
    icon: Icon,
) -> Value {
    json!({
        "url": settings.url(path),
        "label": label,
        "new_tab": false,
        "active": current == path,
        "icon": icon.svg("nv-nav-icon"),
        "badge": visitor.badges.get(path),
    })
}

/// The colour of the first badge among `items`, or null when none has one.
fn first_badge(items: &[Value]) -> Value {
    items
        .iter()
        .map(|item| &item["badge"])
        .find(|badge| !badge.is_null())
        .map_or(Value::Null, |badge| badge["color"].clone())
}

/// SVG markup as the data part of a `data:` address. As a picture of its own the SVG needs its
/// namespace, which markup written for a page often leaves out.
fn data_url(svg: &str) -> String {
    let svg = if svg.contains("xmlns=") {
        svg.to_owned()
    } else {
        svg.replacen("<svg", "<svg xmlns='http://www.w3.org/2000/svg'", 1)
    };
    svg.replace('%', "%25")
        .replace('#', "%23")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace('"', "'")
}

/// A hue (0–359) that stays the same for the same text, for avatars. FNV-1a, so it is stable
/// across Rust versions and platforms.
pub(crate) fn hue_of(text: &str) -> u16 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    u16::try_from(hash % 360).unwrap_or(0)
}

/// Up to two initials, skipping punctuation that starts a word.
pub(crate) fn initials_of(text: &str) -> String {
    text.split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Notice, data_url, hue_of, initials_of};

    #[test]
    fn a_notice_kept_before_it_had_buttons_is_read() {
        let kept = r#"{"title":"Archived","body":null,"color":"Success"}"#;
        let notice: Notice = serde_json::from_str(kept).unwrap();
        assert!(notice.actions.is_empty());
        assert_eq!(notice.view(6000)["duration"], 6000);
    }

    #[test]
    fn initials_skip_punctuation() {
        assert_eq!(initials_of("[SYSTEM] admin"), "SA");
        assert_eq!(initials_of("dana morgan smith"), "DM");
        assert_eq!(initials_of(""), "");
    }

    #[test]
    fn a_mark_without_its_namespace_is_still_a_picture() {
        let named = "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'/%3E";
        assert_eq!(data_url(r#"<svg viewBox="0 0 9 9"/>"#), named);
        assert_eq!(
            data_url(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"/>"#),
            named
        );
    }

    #[test]
    fn hues_are_stable() {
        assert_eq!(hue_of("demo@example.com"), hue_of("demo@example.com"));
        assert!(hue_of("a") < 360);
    }
}
