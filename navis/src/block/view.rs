//! A block drawn by a template of a plugin's or an application's own: View.

use laravel::view::minijinja::value::ViaDeserialize;
use laravel::view::minijinja::{Error, ErrorKind, Value as TemplateValue};
use serde::Deserialize;

use super::*;

/// A block drawn by a template of your own, with the files it needs: what a component of a
/// plugin is made of. Rust outside, one template inside:
///
/// ```
/// use laravel::view::data;
/// use navis::block::{Block, View};
///
/// /// What happened, the latest first.
/// pub struct Timeline(View);
///
/// impl Timeline {
///     pub fn new(changes: Vec<String>) -> Self {
///         Self(
///             View::new("navis-activity::timeline", data! { changes })
///                 .stylesheet("navis-activity", "timeline.css")
///                 .script("navis-activity", "timeline.js"),
///         )
///     }
/// }
///
/// impl From<Timeline> for Block {
///     fn from(timeline: Timeline) -> Self {
///         timeline.0.into()
///     }
/// }
/// ```
///
/// A plugin's templates and files come from [`Extension::views`](crate::Extension::views) and
/// [`Extension::assets`](crate::Extension::assets). An application changes the look of one with a
/// template of its own in `resources/views/vendor/navis-activity/timeline.html`.
///
/// The template translates its own words, `{{ __("Nothing yet") }}`; the data shows as it is.
///
/// The files load only where the block shows, on a page, in a dialog or in what a
/// [`Live`] block brings. A script loads once, however many blocks need it, so it sets up what is
/// on the page, then what comes after, told by the `navis:ready` event:
///
/// ```js
/// function setUp(root) {
///   root.querySelectorAll("[data-timeline]").forEach(function (timeline) { /* .. */ });
/// }
/// setUp(document);
/// document.addEventListener("navis:ready", function (event) { setUp(event.detail.root); });
/// ```
///
/// The same element may come twice, so setting it up again must do no harm. Without JavaScript
/// the page shows what the template wrote. The panel's Content-Security-Policy runs no script
/// and no `<style>` written in the template.
#[derive(Clone, Debug)]
#[must_use]
pub struct View(pub(super) Block);

impl View {
    /// What the template `name` draws of `data`, a struct or `laravel::view::data! { .. }`.
    ///
    /// Drawing it fails, and the page with it, when there is no such template or the data isn't
    /// a struct or a map.
    pub fn new(name: impl Into<String>, data: impl Serialize) -> Self {
        let mut block = Block::new("view");
        block.set("template", name.into());
        match serde_json::to_value(data) {
            Ok(data) => block.set("data", data),
            Err(error) => block.set("wrong", error.to_string()),
        }
        Self(block)
    }

    /// A stylesheet it needs: `file` of those registered as `namespace`, a plugin's name.
    pub fn stylesheet(self, namespace: &str, file: &str) -> Self {
        self.needs("stylesheets", namespace, file)
    }

    /// A script it needs: `file` of those registered as `namespace`, a plugin's name. Several
    /// load in the order they are named.
    pub fn script(self, namespace: &str, file: &str) -> Self {
        self.needs("scripts", namespace, file)
    }

    fn needs(mut self, files: &str, namespace: &str, file: &str) -> Self {
        let named = serde_json::json!([namespace, file]);
        match self.0.props.get_mut(files) {
            Some(Value::Array(files)) => files.push(named),
            _ => self.0.set(files, vec![named]),
        }
        self
    }

    /// What its template is drawn from, for a form's field.
    pub(crate) fn into_props(self) -> Map<String, Value> {
        self.0.props
    }
}

/// What the block keeps.
#[derive(Deserialize)]
pub(crate) struct Drawing {
    template: String,
    #[serde(default)]
    data: Value,
    wrong: Option<String>,
}

/// `navis_view(props, field)` in a template: the HTML the block's template draws. `field` is the
/// form's field it edits, when it is one's control.
pub(crate) fn view_function(
    ViaDeserialize(view): ViaDeserialize<Drawing>,
    field: Option<ViaDeserialize<Value>>,
) -> Result<TemplateValue, Error> {
    let name = view.template;
    let failed = |error: String| {
        Error::new(
            ErrorKind::InvalidOperation,
            format!("Navis: the view `{name}` can't be drawn: {error}"),
        )
    };
    if let Some(wrong) = view.wrong {
        return Err(failed(wrong));
    }
    let mut data = match view.data {
        Value::Null => Map::new(),
        Value::Object(data) => data,
        other => return Err(failed(format!("its data must be a struct or a map, not `{other}`"))),
    };
    if let Some(ViaDeserialize(field)) = field {
        data.insert("field".to_owned(), field);
    }
    let html = laravel::view::view(name.as_str(), data)
        .render()
        .map_err(|error| failed(error.to_string()))?;
    Ok(TemplateValue::from_safe_string(html.into_string()))
}

/// `navis_files(files)` in a template: the addresses of the files a view needs. One that nobody
/// registered stops the page in a debug build; a release build leaves it out and logs it.
pub(crate) fn files_function(files: Option<ViaDeserialize<Vec<(String, String)>>>) -> Result<Vec<String>, Error> {
    let mut urls = Vec::new();
    for (namespace, file) in files.map(|files| files.0).unwrap_or_default() {
        let url = laravel::url::vendor_asset(&namespace, &file);
        // The address of a file that is there ends with its hash.
        if url.contains("?id=") {
            urls.push(url);
            continue;
        }
        let wrong = format!(
            "Navis: a view needs `{file}` of `{namespace}`, which has no such file; a plugin gives its files with `.assets(laravel::embed!(\"public\"))` in `fn extend`"
        );
        if cfg!(debug_assertions) {
            return Err(Error::new(ErrorKind::InvalidOperation, wrong));
        }
        tracing::error!("{wrong}; the file is left out");
    }
    Ok(urls)
}
