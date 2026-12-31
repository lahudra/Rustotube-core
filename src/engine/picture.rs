use super::{
    Document, Item, Style,
    html::{Attrs, decode},
};

pub struct Picture {
    pub src: String,
    pub key: u16,
    pub encoded: Option<Vec<u8>>,
    pub alt: String,
    pub width: u16,
    pub height: u16,
    pub card: Option<Card>,
}
pub struct Card {
    pub byline: String,
    pub duration: String,
}
impl Picture {
    pub fn size(&self, available: i32, scale: i32) -> (i32, i32) {
        let px = |v: i32| (v * scale + 50) / 100;
        let (w, h) = (px(self.width.into()).max(1), px(self.height.into()).max(1));
        let factor = (available as f64 / w as f64)
            .min(px(560) as f64 / h as f64)
            .min(1.0);
        (
            ((w as f64 * factor).round() as i32).max(1),
            ((h as f64 * factor).round() as i32).max(1),
        )
    }
}
fn dimension(raw: &str, style: &str, key: &str) -> Option<u16> {
    let value = style
        .split(';')
        .filter_map(|s| s.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
        .unwrap_or(raw)
        .trim()
        .trim_end_matches("px");
    value.parse::<u16>().ok().map(|n| n.min(8192))
}
// Pick one small candidate rather than requesting all pixel densities.
fn candidate(set: &str, target: u16) -> Option<&str> {
    if set.contains("data:") {
        return None;
    }
    set.split(',')
        .take(32)
        .filter_map(|entry| {
            let mut parts = entry.split_ascii_whitespace();
            let src = parts.next()?;
            let d = parts.next().unwrap_or("1x");
            let size = if let Some(w) = d.strip_suffix('w') {
                w.parse::<u32>().ok()?
            } else {
                (d.strip_suffix('x')?.parse::<f32>().ok()? * target as f32) as u32
            };
            (size > 0 && src.len() <= 8192).then_some((src, size))
        })
        .min_by_key(|(_, size)| (*size < target.into(), size.abs_diff(target.into())))
        .map(|p| p.0)
}
impl Document {
    pub fn photo(url: &str) -> Self {
        let mut doc = Self::new();
        doc.push_image(
            Picture {
                key: 0,
                src: url.into(),
                encoded: None,
                alt: String::new(),
                width: 880,
                height: 550,
                card: None,
            },
            Style::default(),
        );
        doc
    }
    pub(crate) fn photo_source<'a>(a: &Attrs<'a>) -> Option<(&'a str, Option<u16>, Option<u16>)> {
        let w = dimension(a.width, a.style, "width");
        let h = dimension(a.height, a.style, "height");
        if matches!(w, Some(0..=2)) || matches!(h, Some(0..=2)) {
            return None;
        }
        let src = if !a.lazy.is_empty() {
            a.lazy
        } else if a.src.starts_with("data:image/png;base64,") && a.src.len() <= 262144 {
            a.src
        } else if a.src.is_empty() || a.src.starts_with("data:") {
            candidate(a.srcset, w.unwrap_or(480)).unwrap_or("")
        } else if a.srcset.split(',').any(|e| e.trim_end().ends_with('w')) {
            candidate(a.srcset, w.unwrap_or(480).min(880)).unwrap_or(a.src)
        } else {
            a.src
        }
        .trim();
        Some((src, w, h))
    }
    pub(super) fn inline_svg(
        &mut self,
        raw: &str,
        content: &str,
        a: &Attrs,
        style: Style,
        geo: super::Geometry,
    ) {
        let default = u16::from(style.font.px);
        let width = if geo.width > 0 {
            geo.width as u16
        } else {
            dimension(a.width, a.style, "width").unwrap_or(default)
        };
        let height = if geo.min_height > 0 {
            geo.min_height
        } else {
            dimension(a.height, a.style, "height").unwrap_or(width)
        };
        if width < 2 || height < 2 {
            return;
        }
        self.push_image(
            Picture {
                key: self.pictures.len() as u16,
                src: String::new(),
                encoded: Some(format!("<svg{raw}>{content}</svg>").into_bytes()),
                alt: String::new(),
                width,
                height,
                card: None,
            },
            style,
        );
    }
    pub(super) fn image(&mut self, a: &Attrs, style: Style, geo: Option<super::Geometry>) {
        let Some((src, w, h)) = Self::photo_source(a) else {
            return;
        };
        let alt = decode(a.alt);
        let vector = src
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .ends_with(".svg");
        if src.is_empty()
            || src.starts_with('#')
            || (vector && geo.is_none())
            || self.pictures.len() >= 512
        {
            if !alt.is_empty() {
                self.span(&alt, style);
            }
            return;
        }
        let mut w = w;
        let mut h = h;
        if let Some(g) = geo {
            if g.width > 0 {
                w = Some(g.width as u16)
            }
            if g.min_height > 0 {
                h = Some(g.min_height)
            }
            if g.max > 0 {
                w = Some(w.unwrap_or(g.max as u16).min(g.max as u16))
            }
            if vector && h.is_none() {
                h = Some(w.unwrap_or(96))
            }
        }
        let width = w.unwrap_or_else(|| h.map_or(480, |v| if v < 40 { v } else { v * 3 / 2 }));
        let height = h.unwrap_or(if width < 40 { width } else { width * 2 / 3 });
        let (src, encoded) = if let Some(payload) = src.strip_prefix("data:image/png;base64,") {
            use base64::prelude::*;
            if payload.len() > 262144 {
                return;
            }
            let Ok(bytes) = BASE64_STANDARD.decode(payload) else {
                return;
            };
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return;
            }
            (String::new(), Some(bytes))
        } else {
            (decode(src).into_owned(), None)
        };
        self.push_image(
            Picture {
                key: self.pictures.len() as u16,
                encoded,
                src,
                alt: alt.chars().take(200).collect(),
                width,
                height,
                card: None,
            },
            style,
        );
    }
    pub(super) fn push_image(&mut self, picture: Picture, style: Style) {
        let id = self.pictures.len() as u16;
        self.items.push(Item::Image {
            id,
            pos: self.text.len() as u32,
            style,
        });
        if picture.card.is_some() {
            self.text.extend(picture.alt.encode_utf16());
            self.text.push(10);
        }
        self.pictures.push(picture);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_attributes() {
        let d = Document::html(
            r#"<img hidden src=x><img width=1 src=y><img src='p.svg' alt='logo'><a href='/a'><img data-src='a?x=1&amp;y=2' width='230' height=120></a><img srcset='small 200w, normal 512w, large 1200w'>"#,
        );
        assert_eq!(d.pictures.len(), 2);
        assert_eq!(d.pictures[0].src, "a?x=1&y=2");
        assert_eq!(d.pictures[0].size(115, 100), (115, 60));
        assert_eq!(d.pictures[1].src, "normal");
        assert_eq!(String::from_utf16_lossy(&d.text), "logo");
    }
}
