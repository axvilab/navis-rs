//! A field's control of the plugin's own.

use laravel::view::data;
use navis::Textual;
use navis::block::Template;
use navis::kind::{Control, FieldContext, FieldKind};

/// A line of text that says how many characters are left of `most`.
pub struct Counted {
    pub most: u32,
}

impl<T: Textual> FieldKind<T> for Counted {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        let most = self.most;
        Control::template(
            Template::new("navis-activity::counted", data! { most })
                .stylesheet("navis-activity", "counted.css")
                .script("navis-activity", "counted.js"),
        )
    }
}
