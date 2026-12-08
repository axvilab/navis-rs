//! The Content-Security-Policy every response of the panel is sent with, and what an application
//! adds to it.

use std::sync::Arc;

use laravel::http::{Next, Request, Response, middleware};

/// The panel's own policy. Scripts and styles come from the application's origin; a `<style>` or
/// `<script>` written in a page runs only with the request's nonce, which the panel adds to
/// `script-src` and `style-src`. A `style` attribute is allowed: the panel writes one only for a
/// value worked out per row (a width, a colour from data), and morphing a page copies them.
/// Pictures may also be `data:` (the brand's mark) and `blob:` (a chosen file's preview).
const DEFAULT: [(&str, &str); 9] = [
    ("default-src", "'self'"),
    ("script-src", "'self'"),
    ("style-src", "'self'"),
    ("style-src-attr", "'unsafe-inline'"),
    ("img-src", "'self' data: blob:"),
    ("object-src", "'none'"),
    ("base-uri", "'self'"),
    ("frame-ancestors", "'self'"),
    ("form-action", "'self'"),
];

/// Where else a kind of content may come from, besides the application's own origin.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// `data:` addresses.
    Data,
    /// `blob:` addresses, made by the page's script.
    Blob,
    /// Any address over HTTPS.
    Https,
    /// One host, such as `cdn.example.com`, `*.example.com` or `https://cdn.example.com`.
    Host(String),
}

impl Source {
    /// One host, such as `cdn.example.com`, `*.example.com` or `https://cdn.example.com`.
    pub fn host(host: impl Into<String>) -> Self {
        Self::Host(host.into())
    }

    fn written(&self) -> &str {
        match self {
            Self::Data => "data:",
            Self::Blob => "blob:",
            Self::Https => "https:",
            Self::Host(host) => host,
        }
    }
}

/// What an application adds to the panel's Content-Security-Policy, for
/// [`Panel::content_security_policy`](crate::Panel::content_security_policy):
///
/// ```
/// use navis::csp::{Csp, Source};
///
/// let csp = Csp::new()
///     .img(Source::host("images.example.com"))
///     .connect(Source::host("api.example.com"));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Csp {
    added: Vec<(&'static str, Source)>,
    report_uri: Option<String>,
}

impl Csp {
    /// Nothing added: the panel's own policy.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pictures may also come from `source`.
    #[must_use]
    pub fn img(self, source: Source) -> Self {
        self.add("img-src", source)
    }

    /// Script files may also come from `source`.
    #[must_use]
    pub fn script(self, source: Source) -> Self {
        self.add("script-src", source)
    }

    /// Stylesheets may also come from `source`.
    #[must_use]
    pub fn style(self, source: Source) -> Self {
        self.add("style-src", source)
    }

    /// Fonts may also come from `source`.
    #[must_use]
    pub fn font(self, source: Source) -> Self {
        self.add("font-src", source)
    }

    /// The page's script may also send requests to `source`.
    #[must_use]
    pub fn connect(self, source: Source) -> Self {
        self.add("connect-src", source)
    }

    /// The page may also show `source` in a frame.
    #[must_use]
    pub fn frame(self, source: Source) -> Self {
        self.add("frame-src", source)
    }

    /// Where the browser reports what the policy blocked, such as `/csp-reports`.
    #[must_use]
    pub fn report_uri(mut self, uri: impl Into<String>) -> Self {
        self.report_uri = Some(uri.into());
        self
    }

    fn add(mut self, directive: &'static str, source: Source) -> Self {
        self.added.push((directive, source));
        self
    }
}

/// The policy's directives, each a name and what follows it, in order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Policy(Vec<(String, String)>);

impl Policy {
    /// The panel's policy with what the application adds.
    ///
    /// # Errors
    ///
    /// When a host or the report address holds a space, a `;`, a `,` or a quote, which would
    /// change the policy rather than add to it.
    pub(crate) fn new(csp: &Csp) -> Result<Self, String> {
        let mut policy = Self(
            DEFAULT
                .iter()
                .map(|(name, sources)| ((*name).to_owned(), (*sources).to_owned()))
                .collect(),
        );
        for (name, source) in &csp.added {
            let written = checked(source.written())?;
            match policy.0.iter_mut().find(|(known, _)| known == name) {
                Some((_, sources)) => {
                    sources.push(' ');
                    sources.push_str(written);
                }
                // Without its own directive a kind falls back to `default-src 'self'`; keep that.
                None => policy.0.push(((*name).to_owned(), format!("'self' {written}"))),
            }
        }
        if let Some(uri) = &csp.report_uri {
            policy.0.push(("report-uri".to_owned(), checked(uri)?.to_owned()));
        }
        Ok(policy)
    }

    /// The header's value for a request whose nonce is `nonce`. An error's answer is held to it
    /// too: the panel draws its own error pages, with the nonce (`error_page.rs`).
    pub(crate) fn header(&self, nonce: &str) -> String {
        self.0
            .iter()
            .map(|(name, sources)| match name.as_str() {
                "script-src" | "style-src" => format!("{name} {sources} 'nonce-{nonce}'"),
                _ => format!("{name} {sources}"),
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// `text` when it can only add to the policy, not change it.
fn checked(text: &str) -> Result<&str, String> {
    if text.is_empty() || text.contains(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | '\'' | '"')) {
        return Err(format!("`{text}` can't be added to the Content-Security-Policy"));
    }
    Ok(text)
}

/// Gives the request a nonce, which templates read with `csp_nonce()`, and sends the policy that
/// allows it. The framework's debug page of a failure (only drawn when `APP_DEBUG` is on) goes
/// without it, since its style and script carry no nonce.
#[middleware]
pub(crate) async fn content_security_policy(request: Request, next: Next, policy: Arc<Policy>) -> Response {
    let nonce = laravel::str::random(32);
    laravel::view::use_csp_nonce(&nonce);
    let response = next.run(request).await;
    if response.extensions().get::<crate::error_page::DebugPage>().is_some() {
        return response;
    }
    response.with_header("content-security-policy", policy.header(&nonce))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_join_their_directive_or_start_one_after_self() {
        let csp = Csp::new()
            .img(Source::host("images.example.com"))
            .connect(Source::host("api.example.com"))
            .connect(Source::Https)
            .report_uri("/csp-reports");
        let header = Policy::new(&csp).map(|policy| policy.header("abc")).unwrap_or_default();
        assert!(
            header.contains("; img-src 'self' data: blob: images.example.com;"),
            "{header}"
        );
        assert!(
            header.contains("; connect-src 'self' api.example.com https:;"),
            "{header}"
        );
        assert!(header.ends_with("; report-uri /csp-reports"), "{header}");
        assert!(header.contains("script-src 'self' 'nonce-abc';"), "{header}");
        assert!(header.contains("style-src 'self' 'nonce-abc';"), "{header}");
    }

    #[test]
    fn a_host_that_would_change_the_policy_is_refused() {
        for host in ["a.example.com; script-src *", "'unsafe-inline'", ""] {
            assert!(Policy::new(&Csp::new().script(Source::host(host))).is_err(), "{host}");
        }
    }
}
