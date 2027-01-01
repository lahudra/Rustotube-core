//! A forward-only scanner. All tokens borrow from one UTF-8 response.
use std::borrow::Cow;

pub enum Token<'a> {
    Text(&'a str),
    Raw(&'a str, &'a str, &'a str),
    Open(&'a str, &'a str),
    Close(&'a str),
}
pub struct Tokens<'a>(pub &'a str);
fn name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b':' | b'_')
}
fn end_tag(src: &str) -> Option<usize> {
    let mut quote = 0;
    for (i, b) in src.bytes().enumerate() {
        if quote != 0 {
            if b == quote {
                quote = 0
            }
        } else if matches!(b, b'"' | b'\'') {
            quote = b
        } else if b == b'>' {
            return Some(i);
        }
    }
    None
}
impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let src = self.0;
            if src.is_empty() {
                return None;
            }
            let Some(tail) = src.strip_prefix('<') else {
                let i = src.find('<').unwrap_or(src.len());
                self.0 = &src[i..];
                return Some(Token::Text(&src[..i]));
            };
            if let Some(rest) = tail.strip_prefix("!--") {
                self.0 = rest.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            if tail.starts_with(['!', '?']) {
                self.0 = tail.split_once('>').map_or("", |(_, s)| s);
                continue;
            }
            let closing = tail.starts_with('/');
            let body = tail.strip_prefix('/').unwrap_or(tail);
            if !body.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
                self.0 = tail;
                return Some(Token::Text("<"));
            }
            let n = body.bytes().take_while(|&b| name_char(b)).count();
            let Some(end) = end_tag(body) else {
                self.0 = "";
                return None;
            };
            self.0 = &body[end + 1..];
            if n > 64 {
                continue;
            }
            let name = &body[..n];
            if closing {
                return Some(Token::Close(name));
            }
            if let Some(raw) = [
                "script", "style", "title", "textarea", "iframe", "xmp", "svg",
            ]
            .into_iter()
            .find(|k| k.eq_ignore_ascii_case(name))
            {
                // Inline SVG is inert: don't treat embedded titles or scripts as HTML.
                if raw == "svg" && body[..end].trim_end().ends_with('/') {
                    continue;
                }
                let rest = self.0;
                for (pos, _) in rest.match_indices("</") {
                    let after = &rest[pos + 2..];
                    if after.get(..n).is_some_and(|s| s.eq_ignore_ascii_case(name))
                        && after
                            .as_bytes()
                            .get(n)
                            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/')
                    {
                        self.0 = after.split_once('>').map_or("", |(_, s)| s);
                        return Some(Token::Raw(raw, &body[n..end], &rest[..pos]));
                    }
                }
                self.0 = "";
                return Some(Token::Raw(raw, &body[n..end], rest));
            }
            return Some(Token::Open(name, &body[n..end]));
        }
    }
}
#[derive(Default)]
pub struct Attrs<'a> {
    pub id: &'a str,
    pub class: &'a str,
    pub style: &'a str,
    pub href: &'a str,
    pub src: &'a str,
    pub alt: &'a str,
    pub width: &'a str,
    pub align: &'a str,
    pub bgcolor: &'a str,
    pub colspan: &'a str,
    pub height: &'a str,
    pub lazy: &'a str,
    pub srcset: &'a str,
    pub dataset: [Option<(&'a str, &'a str)>; 8],
    pub hidden: bool,
    pub disabled: bool,
    pub readonly: bool,
    pub checked: bool,
    pub selected: bool,
    pub required: bool,
    pub sandbox: bool,
    pub multiple: bool,
    pub srcdoc: &'a str,
    pub label_for: &'a str,
    pub pattern: &'a str,
    pub min: &'a str,
    pub max: &'a str,
    pub step: &'a str,
    pub maxlength: &'a str,
    pub minlength: &'a str,
    pub oninput: &'a str,
    pub onchange: &'a str,
    pub onsubmit: &'a str,
    pub role: &'a str,
    pub title: &'a str,
    pub aria_label: &'a str,
    pub aria_labelledby: &'a str,
    pub aria_hidden: &'a str,
    pub label: &'a str,
    pub data: &'a str,
    pub tabindex: &'a str,

    pub kind: &'a str,
    pub property: &'a str,
    pub content: &'a str,
    pub http_equiv: &'a str,
    pub has_src: bool,
    pub asynchronous: bool,
    pub defer: bool,
    pub integrity: bool,
    pub rel: &'a str,
    pub media: &'a str,
    pub value: &'a str,
    pub action: &'a str,
    pub method: &'a str,
    pub name: &'a str,
    pub placeholder: &'a str,
    pub onload: &'a str,
    pub onclick: &'a str,
}
pub fn attrs(mut src: &str) -> Attrs<'_> {
    let mut a = Attrs::default();
    while !src.is_empty() {
        src = src.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
        if src.is_empty() {
            break;
        }
        let n = src.bytes().take_while(|&c| name_char(c)).count();
        let key = &src[..n];
        src = src[n..].trim_start();
        let mut value = "";
        if let Some(s) = src.strip_prefix('=') {
            src = s.trim_start();
            if src.starts_with(['\'', '"']) {
                (value, src) = src[1..]
                    .split_once(src.as_bytes()[0] as char)
                    .unwrap_or((&src[1..], ""));
            } else {
                (value, src) = src.split_at(src.find(char::is_whitespace).unwrap_or(src.len()));
            }
        }
        if key.len() <= 64
            && key
                .get(..5)
                .is_some_and(|s| s.eq_ignore_ascii_case("data-"))
            && let Some(slot) = a.dataset.iter_mut().find(|n| n.is_none())
        {
            *slot = Some((key, value))
        }
        if key.len() <= 15 {
            match key.to_ascii_lowercase().as_str() {
                "id" if value.len() <= 256 => a.id = value,
                "name" if value.len() <= 256 => {
                    a.name = value;
                    if a.id.is_empty() {
                        a.id = value
                    }
                }
                "rel" => a.rel = value,
                "method" => a.method = value,
                "value" => a.value = value,
                "action" => a.action = value,
                "placeholder" => a.placeholder = value,
                "media" => a.media = value,
                "class" => a.class = value,
                "style" => a.style = value,
                "src" => {
                    a.has_src = true;
                    if value.len() <= 8192
                        || (value.len() <= 262144 && value.starts_with("data:image/png;base64,"))
                    {
                        a.src = value;
                    }
                }
                "type" => a.kind = value,
                "property" | "itemprop" => a.property = value,
                "content" if value.len() <= 8192 => a.content = value,
                "http-equiv" => a.http_equiv = value,
                "onload" if value.len() <= 4096 => a.onload = value,
                "onclick" if value.len() <= 4096 => a.onclick = value,
                "async" => a.asynchronous = true,
                "defer" => a.defer = true,
                "integrity" => a.integrity = true,
                "href" if value.len() <= 8192 => a.href = value,
                "alt" => a.alt = value,
                "bgcolor" => a.bgcolor = value,
                "align" => a.align = value,
                "colspan" => a.colspan = value,
                "width" => a.width = value,
                "height" => a.height = value,
                "data-src" | "data-lazy" | "data-lazy-src" | "data-original"
                    if value.len() <= 8192 =>
                {
                    a.lazy = value
                }
                "srcset" | "data-srcset" if value.len() <= 16384 => a.srcset = value,
                "disabled" => a.disabled = true,
                "readonly" => a.readonly = true,
                "checked" => a.checked = true,
                "selected" => a.selected = true,
                "required" => a.required = true,
                "sandbox" => a.sandbox = true,
                "multiple" => a.multiple = true,
                "srcdoc" => a.srcdoc = value,
                "for" => a.label_for = value,
                "pattern" => a.pattern = value,
                "min" => a.min = value,
                "max" => a.max = value,
                "step" => a.step = value,
                "maxlength" => a.maxlength = value,
                "minlength" => a.minlength = value,
                "oninput" => a.oninput = value,
                "onchange" => a.onchange = value,
                "onsubmit" => a.onsubmit = value,
                "role" => a.role = value,
                "title" => a.title = value,
                "aria-label" => a.aria_label = value,
                "aria-labelledby" => a.aria_labelledby = value,
                "aria-hidden" => a.aria_hidden = value,
                "label" => a.label = value,
                "data" => a.data = value,
                "tabindex" => a.tabindex = value,
                "hidden" => a.hidden = true,
                _ => {}
            }
        }
    }
    a
}
fn entity(s: &str) -> Option<char> {
    if let Some(n) = s.strip_prefix('#') {
        let code = if n.starts_with(['x', 'X']) {
            u32::from_str_radix(&n[1..], 16)
        } else {
            n.parse()
        }
        .ok()?;
        return char::from_u32(code).filter(|c| *c != '\0');
    }
    Some(match s {
        "amp" | "AMP" => '&',
        "lt" | "LT" => '<',
        "gt" | "GT" => '>',
        "quot" | "QUOT" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "laquo" => '«',
        "raquo" => '»',
        "hellip" => '…',
        "bull" => '•',
        "middot" => '·',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "larr" => '←',
        "rarr" => '→',
        "equiv" => '≡',
        "minus" => '−',
        "thinsp" => '\u{2009}',
        "ensp" => '\u{2002}',
        "times" => '×',
        "plusmn" => '±',
        "deg" => '°',
        "emsp" => ' ',
        _ => return None,
    })
}
pub fn decode(mut src: &str) -> Cow<'_, str> {
    if !src.contains('&') {
        return Cow::Borrowed(src);
    }
    let mut out = String::with_capacity(src.len());
    while let Some((before, after)) = src.split_once('&') {
        out.push_str(before);
        src = after;
        if let Some(i) = after.bytes().take(16).position(|b| b == b';')
            && let Some(c) = entity(&after[..i])
        {
            out.push(c);
            src = &after[i + 1..];
        } else {
            out.push('&')
        }
    }
    out.push_str(src);
    Cow::Owned(out)
}

#[test]
fn accessibility_references_stay_distinct_from_literal_labels() {
    let a = attrs("aria-label='City' ARIA-LABELLEDBY='one two' aria-hidden=true");
    assert_eq!(a.aria_label, "City");
    assert_eq!(a.aria_labelledby, "one two");
    assert_eq!(a.aria_hidden, "true");
}
