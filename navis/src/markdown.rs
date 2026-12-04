//! Markdown as HTML, for a form's preview and anything else that shows what people wrote.
//!
//! CommonMark with tables, strikethrough and task lists, then cleaned: what someone typed can
//! never add a script, a style or an event handler to the page, whatever HTML they put in it.

use pulldown_cmark::{Options, Parser, html};

/// `text` as safe HTML.
#[must_use]
pub fn to_html(text: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut raw = String::new();
    html::push_html(&mut raw, Parser::new_ext(text, options));
    ammonia::Builder::default()
        // Links leave the panel without telling the page they came from it.
        .link_rel(Some("noopener noreferrer nofollow"))
        .add_tags(["input"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .clean(&raw)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::to_html;

    #[test]
    fn markdown_becomes_html() {
        assert_eq!(
            to_html("**Rope**, _10 m_"),
            "<p><strong>Rope</strong>, <em>10 m</em></p>\n"
        );
        assert!(to_html("| a | b |\n|---|---|\n| 1 | 2 |").contains("<table>"));
        let task = to_html("- [x] done");
        assert!(task.contains("type=\"checkbox\"") && task.contains("checked"), "{task}");
    }

    #[test]
    fn what_people_type_can_never_run() {
        let html = to_html("<script>alert(1)</script><img src=x onerror=alert(1)>");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("onerror"), "{html}");
        let link = to_html("Go [there](javascript:alert(1)) now");
        assert!(!link.contains("javascript:"), "{link}");
        assert!(to_html("[site](https://example.com)").contains("rel=\"noopener noreferrer nofollow\""));
    }
}
