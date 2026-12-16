//! The form of a page as a browser sends it: the boxes of one `<form>` with what they hold.

/// A form of a page, ready to send.
pub(super) struct PageForm {
    /// Where it is sent.
    pub(super) action: String,
    /// What its boxes send, in the page's order.
    pub(super) fields: Vec<(String, String)>,
}

/// The form with the id `id` in `page`, as the browser sends it untouched: hidden fields too, a
/// box that isn't ticked left out, and nothing of a switched off fieldset, of a row's template or
/// of what only a page without the script shows. Buttons and files aren't sent.
pub(super) fn form(page: &str, id: &str) -> Option<PageForm> {
    let mut tags = Tags { rest: page };
    let opening = tags.find(|tag| tag.name == "form" && tag.attribute("id").as_deref() == Some(id))?;
    let mut fields = Vec::new();
    // Whether each fieldset around is switched off.
    let mut fieldsets: Vec<bool> = Vec::new();
    while let Some(tag) = tags.next() {
        match tag.name {
            "/form" => break,
            "template" | "noscript" => tags.leave(tag.name),
            "fieldset" => fieldsets.push(tag.has("disabled")),
            "/fieldset" => {
                fieldsets.pop();
            }
            "input" | "textarea" | "select" => {
                let values = match tag.name {
                    "input" => input_value(&tag).into_iter().collect(),
                    "textarea" => vec![tags.text("textarea")],
                    _ => chosen(tags.until("select"), tag.has("multiple")),
                };
                let off = tag.has("disabled") || fieldsets.contains(&true);
                let name = tag.attribute("name").filter(|name| !name.is_empty() && !off);
                if let Some(name) = name {
                    fields.extend(values.into_iter().map(|value| (name.clone(), value)));
                }
            }
            _ => {}
        }
    }
    Some(PageForm {
        action: opening.attribute("action").unwrap_or_default(),
        fields,
    })
}

/// What an `<input>` sends: nothing for a button, a file and a box that isn't ticked.
fn input_value(tag: &Tag<'_>) -> Option<String> {
    let value = tag.attribute("value");
    match tag.attribute("type").as_deref() {
        Some("button" | "submit" | "reset" | "image" | "file") => None,
        Some("checkbox" | "radio") if !tag.has("checked") => None,
        Some("checkbox" | "radio") => Some(value.unwrap_or_else(|| "on".to_owned())),
        _ => Some(value.unwrap_or_default()),
    }
}

/// The options picked in a select whose content is `content`: in a list of one, the first that
/// may be picked when none is marked, as the browser shows it.
fn chosen(content: &str, several: bool) -> Vec<String> {
    let mut tags = Tags { rest: content };
    let mut first = None;
    let mut marked = Vec::new();
    while let Some(tag) = tags.find(|tag| tag.name == "option") {
        let value = match tag.attribute("value") {
            Some(value) => value,
            None => decoded(tags.rest.split('<').next().unwrap_or_default().trim()),
        };
        let picked = tag.has("selected");
        // An option that is off may still be the one shown, such as "Select an option".
        let sent = (!tag.has("disabled")).then_some(value);
        if picked {
            marked.push(sent.clone());
        }
        first = first.or(sent);
    }
    if several {
        return marked.into_iter().flatten().collect();
    }
    marked.pop().unwrap_or(first).into_iter().collect()
}

/// The tags of a page, one by one.
struct Tags<'a> {
    rest: &'a str,
}

impl<'a> Tags<'a> {
    /// What comes before the tag that closes `name`, which is passed.
    fn until(&mut self, name: &str) -> &'a str {
        let closing = format!("</{name}");
        let end = self.rest.find(&closing).unwrap_or(self.rest.len());
        let (content, rest) = self.rest.split_at(end);
        self.rest = rest;
        self.next();
        content
    }

    /// The text of the element `name`, up to its closing tag.
    fn text(&mut self, name: &str) -> String {
        let text = self.until(name);
        // The browser drops a line break right after the opening tag.
        decoded(text.strip_prefix('\n').unwrap_or(text))
    }

    /// Passes the rest of the element `name`, with those of the same name inside it.
    fn leave(&mut self, name: &str) {
        let closing = format!("/{name}");
        let mut depth = 1;
        while depth > 0 {
            match self.next() {
                Some(tag) if tag.name == name => depth += 1,
                Some(tag) if tag.name == closing => depth -= 1,
                Some(_) => {}
                None => return,
            }
        }
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let start = self.rest.find('<')? + 1;
            self.rest = &self.rest[start..];
            if let Some(comment) = self.rest.strip_prefix("!--") {
                self.rest = comment.split_once("-->").map_or("", |(_, rest)| rest);
                continue;
            }
            if !self.rest.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '/') {
                continue;
            }
            let end = tag_end(self.rest);
            let (tag, rest) = self.rest.split_at(end);
            self.rest = rest.strip_prefix('>').unwrap_or(rest);
            // `<input checked/>` closes itself.
            let tag = match tag.starts_with('/') {
                true => tag,
                false => tag.trim_end_matches('/'),
            };
            let name_end = tag.find(|ch: char| ch.is_ascii_whitespace()).unwrap_or(tag.len());
            let (name, attributes) = tag.split_at(name_end);
            let tag = Tag { name, attributes };
            // Their content is no markup.
            if matches!(tag.name, "script" | "style") {
                self.until(tag.name);
                continue;
            }
            return Some(tag);
        }
    }
}

/// Where the tag `text` starts with ends: its `>` outside quotes.
fn tag_end(text: &str) -> usize {
    let mut quote = None;
    for (at, ch) in text.char_indices() {
        match (quote, ch) {
            (None, '>') => return at,
            (None, '"' | '\'') => quote = Some(ch),
            (Some(open), _) if ch == open => quote = None,
            _ => {}
        }
    }
    text.len()
}

/// A tag: its name, with `/` first when it closes one, and its attributes as written.
struct Tag<'a> {
    name: &'a str,
    attributes: &'a str,
}

impl Tag<'_> {
    fn has(&self, name: &str) -> bool {
        self.attribute(name).is_some()
    }

    /// The value of the attribute `name`, empty when it has none.
    fn attribute(&self, name: &str) -> Option<String> {
        let mut rest = self.attributes.trim_start();
        while !rest.is_empty() {
            let end = rest
                .find(|ch: char| ch == '=' || ch.is_ascii_whitespace())
                .unwrap_or(rest.len());
            let (found, after) = rest.split_at(end);
            let (value, after) = match after.trim_start().strip_prefix('=') {
                Some(value) => attribute_value(value.trim_start()),
                None => ("", after),
            };
            if found == name {
                return Some(decoded(value));
            }
            // A stray `=` alone must not stop the walk.
            rest = after.trim_start();
        }
        None
    }
}

/// The value `text` starts with, in quotes or not, and what follows it.
fn attribute_value(text: &str) -> (&str, &str) {
    for quote in ['"', '\''] {
        if let Some(quoted) = text.strip_prefix(quote) {
            return quoted.split_once(quote).unwrap_or((quoted, ""));
        }
    }
    text.split_at(text.find(|ch: char| ch.is_ascii_whitespace()).unwrap_or(text.len()))
}

/// `text` with its character references read: those the page's templates write.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest[1..]
            .split_once(';')
            .and_then(|(name, after)| Some((character(name)?, after)));
        match reference {
            Some((ch, after)) => {
                out.push(ch);
                rest = after;
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character `&name;` stands for.
fn character(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::form;

    /// What the form `it` of a page holding `boxes` sends.
    fn sent(boxes: &str) -> Vec<(String, String)> {
        let page = format!(
            "<form id=\"other\"><input name=no></form><form id=\"it\" action=\"/a?b=1&amp;c=2\">{boxes}</form><input name=after>"
        );
        let form = form(&page, "it").expect("the form is in the page");
        assert_eq!(form.action, "/a?b=1&c=2");
        form.fields
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect()
    }

    #[test]
    fn boxes_send_what_a_browser_sends() {
        let boxes = r#"
            <input type="hidden" name="on" value="0"><input type="checkbox" name="on" value="1" checked>
            <input type="hidden" name="off" value="0"><input type="checkbox" name="off" value="1">
            <input type="radio" name="size" value="s"><input type='radio' name='size' value='m' checked/>
            <input name="title" value="a &quot;b&quot; &#x27;c&#39; &lt;d> &co" data-note="x > y">
            <textarea name="notes">
two
lines &amp; more</textarea>
            <input type="file" name="photo"><button name="another" value="1">Go</button>
            <input type="submit" name="go" value="Go"><input value="no name">"#;
        let expected = [
            ("on", "0"),
            ("on", "1"),
            ("off", "0"),
            ("size", "m"),
            ("title", "a \"b\" 'c' <d> &co"),
            ("notes", "two\nlines & more"),
        ];
        assert_eq!(sent(boxes), pairs(&expected));
    }

    #[test]
    fn selects_send_the_options_picked() {
        let boxes = r#"
            <select name="marked"><option value="a">A</option><option value="b" selected>B</option></select>
            <select name="first"><option value="" disabled>Pick</option><option> A one </option></select>
            <select name="none"><option value="" selected disabled>Pick</option><option value="a">A</option></select>
            <select name="many[]" multiple><option value="a" selected>A</option><option value="b">B</option><option value="c" selected>C</option></select>"#;
        let expected = [("marked", "b"), ("first", "A one"), ("many[]", "a"), ("many[]", "c")];
        assert_eq!(sent(boxes), pairs(&expected));
    }

    #[test]
    fn what_is_off_or_only_a_pattern_is_not_sent() {
        let boxes = r#"
            <fieldset disabled><fieldset><input name="off"></fieldset><input name="off too"></fieldset>
            <fieldset><input name="on" value="1"></fieldset>
            <input name="own" disabled>
            <template><template><input name="inner"></template><input name="pattern"></template>
            <noscript><input name="plain"></noscript>
            <script>"<input name='script'>"</script><!-- <input name="comment"> -->
            <input name="last">"#;
        assert_eq!(sent(boxes), pairs(&[("on", "1"), ("last", "")]));
    }

    #[test]
    fn a_page_without_the_form_has_none() {
        assert!(form("<form id=\"other\"></form>", "it").is_none());
    }
}
