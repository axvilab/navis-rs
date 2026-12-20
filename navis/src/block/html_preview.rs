//! HTML the panel didn't write, such as an email, shown in a closed box: HtmlPreview.

use super::*;

/// HTML from anywhere, an email or a page saved from a form, shown as a browser draws it but
/// shut in a frame of its own:
///
/// ```ignore
/// HtmlPreview::new(order_email_html).height(Height::Large)
/// ```
///
/// The frame runs no script and sends no form, and the HTML in it can't reach the panel's page,
/// its cookies or its storage. It loads nothing from other sites: pictures from them stay out
/// until [`load_images`](Self::load_images). A link in it opens in a new tab, with no referrer.
#[derive(Clone, Debug)]
#[must_use]
pub struct HtmlPreview(pub(super) Block);

impl HtmlPreview {
    /// A preview of `html`, a whole document or a part of one.
    pub fn new(html: impl Into<String>) -> Self {
        let mut block = Block::new("html-preview");
        block.set("html", html.into());
        Self(block)
    }

    /// Pictures from other sites over HTTPS load too. They tell the site that the HTML was
    /// opened, so they stay out by default. The panel's own policy must allow them as well:
    /// `Csp::new().img(Source::Https)` in
    /// [`Panel::content_security_policy`](crate::Panel::content_security_policy).
    pub fn load_images(mut self) -> Self {
        self.0.set("load_images", true);
        self
    }
}

/// `navis_html_preview(html, load_images)` in a template: the document the frame shows, with
/// `nonce`, the request's.
///
/// A document in `srcdoc` keeps the policy of the page around it, whose styles need the
/// request's nonce, so its own `<style>` elements are given it; with no script in the frame
/// nothing can read it. Its own policy, first in its head, lets in only styles and pictures
/// that are `data:`, or over HTTPS with `load_images`.
pub(crate) fn document(html: &str, load_images: bool, nonce: &str) -> String {
    let images = if load_images { "data: https:" } else { "data:" };
    let mut document = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src {images}; font-src data:\">\
         <meta name=\"referrer\" content=\"no-referrer\"><base target=\"_blank\"></head><body>"
    );
    document.push_str(&with_nonce(html, nonce));
    document
}

/// `html` with `nonce` on each of its `<style>` elements.
fn with_nonce(html: &str, nonce: &str) -> String {
    if nonce.is_empty() {
        return html.to_owned();
    }
    let lower = html.to_ascii_lowercase();
    let mut written = String::with_capacity(html.len());
    let mut from = 0;
    while let Some(found) = lower[from..].find("<style") {
        let end = from + found + "<style".len();
        written.push_str(&html[from..end]);
        if lower[end..].starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/') {
            written.push_str(&format!(" nonce=\"{nonce}\""));
        }
        from = end;
    }
    written.push_str(&html[from..]);
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_of_the_html_take_the_nonce() {
        assert_eq!(
            with_nonce("<STYLE>p{}</STYLE><style media=\"x\"></style><styles>", "n1"),
            "<STYLE nonce=\"n1\">p{}</STYLE><style nonce=\"n1\" media=\"x\"></style><styles>"
        );
        assert_eq!(with_nonce("<style>", ""), "<style>");
    }

    #[test]
    fn the_frame_keeps_out_what_isnt_asked_for() {
        let closed = document("<p>Hi</p>", false, "n1");
        assert!(closed.contains("img-src data:;"));
        assert!(closed.ends_with("<body><p>Hi</p>"));
        assert!(document("", true, "n1").contains("img-src data: https:;"));
    }
}
