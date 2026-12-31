//! Page-scoped CSS. Index selectors by the last component, discard the index
//! after styling. Only computed text styles and compact block geometry survive.
use super::{Align, BOLD, Frame, ITALIC, MONO, SANS, SERIF, Style, UNDER};
use std::collections::HashMap;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Display {
    #[default]
    Inline,
    Block,
    Hidden,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Flow {
    #[default]
    Stack,
    Row,
    Grid,
    Table,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Geometry {
    pub wallpaper: u16,
    pub position: [i16; 2],
    pub flow: Flow,
    pub columns: u8,
    // A short explicit track list; px/percent as for width, fr encoded above 4096.
    pub tracks: [i16; 8],
    pub auto_min: u16,
    pub span: u8,
    pub gap: u16,
    pub row_gap: u16,
    pub grow: u16,
    pub reverse: bool,
    pub align: u8,
    pub align_self: u8,
    pub order: i16,
    pub shrink: Option<u16>,
    pub grid_span: u8,
    pub fit_tracks: bool,
    pub positioned: u8,
    // Zero means auto. Signed px use a bias of one, percentages of 10000.
    pub inset: [i16; 4],
    pub column: bool,
    pub clipped: bool,
    pub path_empty: bool,
    pub overflow_hidden: bool,
    pub invisible: bool,
    pub auto_basis: bool,
    pub wrap: bool,
    pub justify: u8,
    pub float: i8,
    pub clear: bool,
    pub pad: [u16; 4],
    pub margin: [u16; 4],
    pub border: [u8; 4],
    pub stroke: u32,
    pub radius: u8,
    pub fill: Option<u32>,
    // Positive values are CSS pixels, negative values are hundredths of a percent.
    pub width: i16,
    pub max: i16,
    pub min_height: u16,
    pub list_off: bool,
}
pub const AUTO: u16 = u16::MAX;
impl Geometry {
    pub fn element(tag: &str, parent: &Self) -> Self {
        let mut g = Self {
            stroke: 0xc8ccd1,
            list_off: parent.list_off,
            ..Default::default()
        };
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => g.margin = [18, 0, 12, 0],
            "p" | "pre" | "figure" | "blockquote" => g.margin = [10, 0, 10, 0],
            "body" => g.margin = [8; 4],
            "ul" | "ol" => {
                g.pad[3] = 24;
                g.margin = [8, 0, 8, 0]
            }
            "li" => g.margin[2] = 3,
            "tr" => g.flow = Flow::Table,
            "td" | "th" => g.pad = [2; 4],
            "dd" => g.pad[3] = 20,
            _ => {}
        }
        g
    }
}
fn color(s: &str) -> Option<u32> {
    let s = if let Some(raw) = s
        .strip_prefix("light-dark(")
        .and_then(|v| v.strip_suffix(')'))
    {
        raw.split_once(',')?.0.trim()
    } else {
        s
    };
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => Some(((v & 0xf00) << 8 | (v & 0xf0) << 4 | (v & 0xf)) * 17),
            6 => Some(v),
            _ => None,
        };
    }
    if let Some(triple) = s.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let mut it = triple
            .split(',')
            .map(|v| v.trim().parse::<u8>().ok().map(u32::from));
        let rgb = it.next()?? << 16 | it.next()?? << 8 | it.next()??;
        return it.next().is_none().then_some(rgb);
    }
    Some(match s {
        "red" => 0xff0000,
        "blue" => 0x0000ff,
        "black" => 0,
        "white" => 0xffffff,
        "green" => 0x008000,
        "gray" | "grey" => 0x808080,
        "yellow" => 0xffff00,
        "teal" => 0x008080,
        "purple" => 0x800080,
        "navy" => 0x000080,
        "orange" => 0xffa500,
        _ => return None,
    })
}
fn px(v: &str, em: u8) -> Option<u16> {
    let (num, f) = if let Some(n) = v.strip_suffix("rem") {
        (n, 16.)
    } else if let Some(n) = v.strip_suffix("em") {
        (n, em as f32)
    } else if let Some(n) = v.strip_suffix("pt") {
        (n, 4. / 3.)
    } else {
        (v.strip_suffix("px").unwrap_or(v), 1.)
    };
    Some((num.parse::<f32>().ok()? * f).round().clamp(0., 4096.) as u16)
}
fn dimension(v: &str, em: u8) -> Option<i16> {
    if let Some(n) = v.strip_suffix('%') {
        return Some(-(n.parse::<f32>().ok()? * 100.).clamp(0., 10000.) as i16);
    }
    match v {
        "none" | "auto" | "initial" => Some(0),
        _ => px(v, em).map(|n| n as i16),
    }
}
// Viewport-relative spacing is evaluated at layout, not when the CSS downloads.
pub const VH: u16 = 10000;
pub const PERCENT: u16 = 30000;
fn spacing(n: &str, em: u8) -> Option<u16> {
    if let Some(percent) = n.strip_suffix('%') {
        return Some(PERCENT + (percent.parse::<f32>().ok()? * 100.).clamp(0., 10000.) as u16);
    }
    if let Some(percent) = n.strip_suffix("vh") {
        return Some(VH + (percent.parse::<f32>().ok()? * 100.).clamp(0., 10000.) as u16);
    }
    px(n, em)
}
fn edges(a: &mut [u16; 4], side: &str, v: &str, em: u8, auto: bool) {
    let mut parts = [0; 4];
    let mut count = 0;
    for (i, n) in v.split_ascii_whitespace().take(4).enumerate() {
        parts[i] = if auto && n == "auto" {
            AUTO
        } else if let Some(k) = spacing(n, em) {
            k
        } else {
            return;
        };
        count += 1
    }
    let [t, r, b, l] = parts;
    match side {
        "" => {
            *a = match count {
                1 => [t; 4],
                2 => [t, r, t, r],
                3 => [t, r, b, r],
                _ => [t, r, b, l],
            }
        }
        "-left" | "-inline-start" => a[3] = t,
        "-right" | "-inline-end" => a[1] = t,
        "-bottom" | "-block-end" => a[2] = t,
        "-top" | "-block-start" => a[0] = t,
        "-inline" => {
            a[3] = t;
            a[1] = if count > 1 { r } else { t }
        }
        "-block" => {
            a[0] = t;
            a[2] = if count > 1 { r } else { t }
        }
        _ => {}
    }
}
fn inset_value(v: &str, em: u8) -> Option<i16> {
    if matches!(v, "auto" | "initial" | "unset") {
        return Some(0);
    }
    let sign = if v.starts_with('-') { -1 } else { 1 };
    let value = v.trim_start_matches('-');
    if let Some(n) = value.strip_suffix('%') {
        return Some(
            sign * (10000 + (n.parse::<f32>().ok()? * 100.).round().clamp(0., 20000.) as i16),
        );
    }
    Some(sign * (px(value, em)? as i16 + 1))
}
fn alignment(value: &str) -> u8 {
    match value {
        "center" => 1,
        "end" | "flex-end" | "self-end" => 2,
        "start" | "flex-start" | "self-start" => 3,
        "stretch" => 4,
        _ => 0,
    }
}
fn grid(g: &mut Geometry, v: &str, em: u8) {
    g.fit_tracks = false;
    // Expand a bounded explicit repeat once; never recursively expand nested CSS.
    if let Some((count, list)) = v
        .strip_prefix("repeat(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once(','))
    {
        if let Ok(n) = count.trim().parse::<usize>()
            && (1..=16).contains(&n)
            && list.len() <= 512
            && !list.contains("repeat(")
        {
            let expanded = (list.to_owned() + " ").repeat(n);
            tracks(g, &expanded, em);
            return;
        }
        g.fit_tracks = count.trim() == "auto-fit";
    }
    tracks(g, v, em)
}
fn tracks(g: &mut Geometry, v: &str, em: u8) {
    g.columns = 0;
    g.tracks.fill(0);
    g.auto_min = 0;
    if let Some(rest) = v.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
        if let Some((count, track)) = rest.split_once(',') {
            g.columns = count.trim().parse::<u8>().unwrap_or(0).min(16);
            if g.columns == 0
                && let Some((min, _)) = track
                    .trim()
                    .strip_prefix("minmax(")
                    .and_then(|v| v.split_once(','))
            {
                g.auto_min = px(min.trim(), em).unwrap_or(0);
            }
        }
        return;
    }
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in v.char_indices().chain(std::iter::once((v.len(), ' '))) {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if c.is_ascii_whitespace() && depth == 0 => {
                let track = &v[start..i];
                start = i + 1;
                if track.is_empty() {
                    continue;
                }
                if let Some(slot) = g.tracks.get_mut(g.columns as usize) {
                    let t = track
                        .strip_prefix("minmax(")
                        .and_then(|v| v.strip_suffix(')'))
                        .and_then(|v| v.rsplit_once(','))
                        .map_or(track, |(_, v)| v.trim());
                    *slot =
                        if let Some(n) = t.strip_suffix("fr").and_then(|s| s.parse::<f32>().ok()) {
                            4096 + (n * 100.).clamp(1., 20000.) as i16
                        } else {
                            dimension(t, em).unwrap_or(0)
                        };
                }
                g.columns += 1;
                if g.columns == 16 {
                    break;
                }
            }
            _ => {}
        }
    }
}
fn flag(s: &mut Style, b: u8, on: bool) {
    if on {
        s.font.flags |= b
    } else {
        s.font.flags &= !b
    }
}
// Positive values are percentages; signed pixel offsets have a 10000 bias.
fn position(g: &mut Geometry, value: &str) {
    let mut xy = [50, 50];
    let mut n = 0;
    for part in value.split_ascii_whitespace() {
        let (i, v) = match part {
            "bottom" => (1, 100),
            "top" => (1, 0),
            "left" => (0, 0),
            "right" => (0, 100),
            "center" => (n, 50),
            _ => {
                if let Some(percent) = part.strip_suffix('%').and_then(|v| v.parse::<i16>().ok()) {
                    (n, percent.clamp(0, 100))
                } else if let Ok(px) = part.trim_end_matches("px").parse::<i16>() {
                    (n, 10000 + px.clamp(-4096, 4096))
                } else {
                    continue;
                }
            }
        };
        if i < 2 {
            xy[i] = v;
        }
        n += 1;
    }
    if n > 0 {
        g.position = xy
    }
}
fn normalize(body: &str) -> String {
    let mut s = body.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = s[from..].find("url(") {
        let start = from + i + 4;
        let Some(end) = s[start..].find(')') else {
            break;
        };
        s.replace_range(start..start + end, &body[start..start + end]);
        from = start + end + 1;
    }
    s
}
struct Target<'a> {
    urls: &'a mut Vec<String>,
    s: &'a mut Style,
    d: &'a mut Display,
    g: &'a mut Geometry,
    parent: Style,
    rem: u8,
}
impl Target<'_> {
    fn set(&mut self, k: &str, v: &str) {
        let converted;
        let v = if self.rem != 16 && v.contains("rem") {
            converted = v
                .split_ascii_whitespace()
                .map(|word| {
                    if let Some(n) = word.strip_suffix("rem").and_then(|v| v.parse::<f32>().ok()) {
                        format!("{}px", n * f32::from(self.rem))
                    } else {
                        word.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            converted.as_str()
        } else {
            v
        };
        let s = &mut *self.s;
        let g = &mut *self.g;
        let em = s.font.px;
        if matches!(k, "background" | "background-image") {
            g.wallpaper = 0;
            if k == "background" {
                g.position = [0; 2]
            }
            if let Some((_, tail)) = v.split_once("url(")
                && let Some((path, rest)) = tail.split_once(')')
            {
                let src = path.trim().trim_matches(['\'', '"']);
                if !src.is_empty()
                    && !src.starts_with('#')
                    && !src.contains(['\\', '\r', '\n'])
                    && self.urls.len() < 2048
                {
                    self.urls.push(src.into());
                    g.wallpaper = self.urls.len() as u16;
                }
                if k == "background" {
                    position(g, rest)
                }
            }
        }
        match k {
            "background-position" => position(g, v),
            "color" => {
                if let Some(c) = color(v) {
                    s.fg = c
                } else if v == "inherit" {
                    s.fg = self.parent.fg
                }
            }
            "background-color" | "background" => {
                if let Some(c) = color(v).or_else(|| v.split_ascii_whitespace().find_map(color)) {
                    s.bg = c;
                    g.fill = Some(c)
                } else if matches!(v, "transparent" | "none" | "rgba(0,0,0,0)") {
                    s.bg = self.parent.bg;
                    g.fill = None
                }
            }
            "font-size" => {
                let p = self.parent.font.px;
                if let Some(n) = v.strip_suffix('%').and_then(|v| v.parse::<f32>().ok()) {
                    s.font.px = (n * f32::from(p) / 100.).round().clamp(9., 88.) as u8
                } else if let Some(n) = dimension(v, p) {
                    s.font.px = if n < 0 {
                        (-i32::from(n) * p as i32 / 10000).clamp(9, 88) as u8
                    } else {
                        n.clamp(9, 88) as u8
                    }
                } else if v == "inherit" {
                    s.font.px = p
                }
            }
            "font" if v == "inherit" => {
                s.font = self.parent.font;
                s.line = self.parent.line
            }
            "font" => {
                let mut tokens = v.split_ascii_whitespace();
                while let Some(word) = tokens.next() {
                    if matches!(word, "italic" | "oblique") {
                        self.set("font-style", word);
                        continue;
                    }
                    if matches!(
                        word,
                        "bold" | "bolder" | "400" | "500" | "600" | "700" | "800" | "900"
                    ) {
                        self.set("font-weight", word);
                        continue;
                    }
                    let (size, line) = word.split_once('/').unwrap_or((word, ""));
                    if dimension(size, em).is_none() {
                        continue;
                    }
                    self.set("font-size", size);
                    if !line.is_empty() {
                        self.set("line-height", line)
                    }
                    if let Some(family) = tokens.next() {
                        self.set("font-family", family)
                    }
                    break;
                }
            }
            "font-family" => {
                let family = if v.contains("monospace") || v.contains("consolas") {
                    MONO
                } else if v.contains("sans-serif")
                    || v.contains("arial")
                    || v.contains("helvetica")
                    || v.contains("verdana")
                    || v.contains("system-ui")
                {
                    SANS
                } else if v.contains("serif") || v.contains("georgia") || v.contains("times") {
                    SERIF
                } else {
                    return;
                };
                s.font.flags = s.font.flags & !(MONO | SERIF | SANS) | family;
            }
            "font-weight" => flag(
                s,
                BOLD,
                matches!(v, "bold" | "bolder" | "600" | "700" | "800" | "900"),
            ),
            "font-style" => flag(s, ITALIC, matches!(v, "italic" | "oblique")),
            "text-decoration" | "text-decoration-line" => flag(s, UNDER, v.contains("underline")),
            "white-space" => s.pre = matches!(v, "pre" | "pre-wrap"),
            "line-height" => {
                let f = if let Ok(n) = v.parse::<f32>() {
                    n
                } else if let Some(n) = v.strip_suffix('%').and_then(|q| q.parse::<f32>().ok()) {
                    n / 100.
                } else if let Some(n) = px(v, em) {
                    n as f32 / em as f32
                } else {
                    return;
                };
                s.line = (f * 100.).clamp(105., 250.) as u8
            }
            "text-align" => {
                s.align = match v {
                    "center" => Align::Center,
                    "right" | "end" => Align::Right,
                    _ => Align::Left,
                }
            }
            "clip" => {
                g.clipped = v.starts_with("rect(")
                    && v.chars().filter(|c| c.is_ascii_digit()).all(|c| c == '0')
            }
            // clip and clip-path intersect: resetting one never cancels the other.
            "clip-path" => {
                g.path_empty = v == "inset(50%)"
                    || (v.starts_with("polygon(")
                        && v.ends_with(')')
                        && v.matches(',').count() >= 2
                        && v[8..v.len() - 1]
                            .split([',', ' '])
                            .filter(|q| !q.is_empty())
                            .all(|q| matches!(q, "0" | "0px" | "0%")))
            }
            "overflow" => g.overflow_hidden = matches!(v, "hidden" | "clip"),
            "visibility" => g.invisible = matches!(v, "hidden" | "collapse"),
            "display" => {
                let (display, flow) = match v {
                    "none" => (Display::Hidden, Flow::Stack),
                    "inline-block" if g.width == -10000 => (Display::Block, Flow::Stack),
                    "inline" | "inline-block" | "contents" => (Display::Inline, Flow::Stack),
                    "flex" | "inline-flex" => (Display::Block, Flow::Row),
                    "grid" | "inline-grid" => (Display::Block, Flow::Grid),
                    "table-row" => (Display::Block, Flow::Table),
                    "block" | "list-item" | "table" | "table-cell" | "flow-root" => {
                        (Display::Block, Flow::Stack)
                    }
                    _ => return,
                };
                *self.d = display;
                g.flow = flow
            }
            "list-style" | "list-style-type" => g.list_off = v.starts_with("none"),
            "float" => {
                g.float = match v {
                    "left" | "inline-start" => -1,
                    "right" | "inline-end" => 1,
                    _ => 0,
                }
            }
            "clear" => g.clear = v != "none",
            "width" | "inline-size" | "flex-basis" => {
                if let Some(n) = dimension(v, em) {
                    g.width = n
                }
            }
            "max-width" => {
                if let Some(n) = dimension(v, em) {
                    g.max = n
                }
            }
            "min-height" | "height" => {
                if matches!(v, "auto" | "initial" | "unset") {
                    g.min_height = 0
                } else if v.ends_with("vh")
                    && let Some(n) = spacing(v, em)
                {
                    g.min_height = n
                } else if let Some(n) = px(v, em) {
                    g.min_height = n.min(1024)
                }
            }
            "position" => {
                g.positioned = match v {
                    "relative" => 1,
                    "absolute" => 2,
                    _ => 0,
                }
            }
            "top" | "right" | "bottom" | "left" | "inset-inline-start" | "inset-inline-end"
            | "inset-block-start" | "inset-block-end" => {
                let i = match k {
                    "top" | "inset-block-start" => 0,
                    "right" | "inset-inline-end" => 1,
                    "bottom" | "inset-block-end" => 2,
                    _ => 3,
                };
                if let Some(n) = inset_value(v, em) {
                    g.inset[i] = n
                }
            }
            "inset" => {
                let mut parts = v.split_ascii_whitespace().map(|p| inset_value(p, em));
                if let Some(Some(t)) = parts.next() {
                    let r = parts.next().flatten().unwrap_or(t);
                    let b = parts.next().flatten().unwrap_or(t);
                    let l = parts.next().flatten().unwrap_or(r);
                    g.inset = [t, r, b, l]
                }
            }
            "order" => {
                if let Ok(n) = v.parse() {
                    g.order = n
                }
            }
            "flex-shrink" => {
                g.shrink = v
                    .parse::<f32>()
                    .ok()
                    .map(|n| (n * 100.).clamp(0., 10000.) as u16)
            }
            "grid-column" | "grid-column-end" => {
                let (start, end) = v
                    .split_once('/')
                    .map_or((v, ""), |(a, b)| (a.trim(), b.trim()));
                g.grid_span = if start == "1" && end == "-1" {
                    16
                } else if let (Ok(a), Ok(b)) = (start.parse::<u8>(), end.parse::<u8>()) {
                    b.saturating_sub(a).min(16)
                } else {
                    [start, end]
                        .into_iter()
                        .find_map(|v| v.strip_prefix("span ")?.trim().parse::<u8>().ok())
                        .unwrap_or(1)
                        .clamp(1, 16)
                };
            }
            "flex" | "flex-grow" => {
                if k == "flex" {
                    g.auto_basis = v.ends_with("auto");
                    g.shrink = if v == "none" {
                        Some(0)
                    } else {
                        v.split_ascii_whitespace()
                            .nth(1)
                            .and_then(|v| v.parse::<f32>().ok())
                            .map(|n| (n * 100.).clamp(0., 10000.) as u16)
                    }
                }
                g.grow = v
                    .split_ascii_whitespace()
                    .next()
                    .and_then(|p| p.parse::<f32>().ok())
                    .map_or(0, |n| (n * 100.).clamp(0., 10000.) as u16);
                if v == "auto" {
                    g.grow = 100
                }
                if k == "flex"
                    && let Some(n) = v
                        .split_ascii_whitespace()
                        .nth(2)
                        .and_then(|n| dimension(n, em))
                {
                    g.width = n;
                    g.auto_basis = n != 0;
                }
            }
            "flex-direction" | "flex-flow" => {
                g.column = v.starts_with("column");
                g.reverse = v.contains("reverse");
                if k == "flex-flow" {
                    g.wrap = v.split_ascii_whitespace().any(|p| p == "wrap")
                }
            }
            "flex-wrap" => g.wrap = v.starts_with("wrap"),
            "grid-template-columns" => grid(g, v, em),
            "justify-content" => {
                g.justify = match v {
                    "center" => 1,
                    "end" | "right" | "flex-end" => 2,
                    "space-between" => 3,
                    "space-around" => 4,
                    "space-evenly" => 5,
                    _ => 0,
                }
            }
            "align-items" | "place-items" => {
                g.align = alignment(v.split_ascii_whitespace().next().unwrap_or_default())
            }
            "align-self" => g.align_self = alignment(v),
            "gap" | "grid-gap" | "column-gap" | "row-gap" => {
                let mut a = v.split_ascii_whitespace().filter_map(|n| px(n, em));
                if let Some(n) = a.next() {
                    if k != "column-gap" {
                        g.row_gap = n
                    }
                    if k != "row-gap" {
                        g.gap = a.next().unwrap_or(n)
                    }
                }
            }
            "border-radius" => {
                if let Some(n) = px(v, em) {
                    g.radius = n.min(64) as u8
                }
            }
            "border-width" => {
                let mut a = [0; 4];
                edges(&mut a, "", v, em, false);
                g.border = a.map(|n| n.min(16) as u8)
            }
            "border-color" => {
                if let Some(c) = color(v) {
                    g.stroke = c
                } else if v == "transparent" {
                    g.border = [0; 4]
                }
            }
            "border" | "border-left" | "border-top" | "border-right" | "border-bottom"
            | "border-style" => {
                let mut width = 1;
                let styled = v.split_ascii_whitespace().any(|t| {
                    matches!(
                        t,
                        "solid"
                            | "dashed"
                            | "dotted"
                            | "double"
                            | "inset"
                            | "outset"
                            | "ridge"
                            | "groove"
                    )
                });
                for token in v.split_ascii_whitespace() {
                    if matches!(token, "none" | "hidden" | "transparent") {
                        width = 0;
                        break;
                    }
                    if let Some(n) = px(token, em) {
                        width = n.min(16) as u8
                    } else if let Some(c) = color(token) {
                        g.stroke = c
                    }
                }
                if !styled {
                    width = 0
                }
                match k {
                    "border-top" => g.border[0] = width,
                    "border-right" => g.border[1] = width,
                    "border-bottom" => g.border[2] = width,
                    "border-left" => g.border[3] = width,
                    _ => g.border = [width; 4],
                }
            }
            _ => {
                if let Some(side) = k.strip_prefix("margin") {
                    edges(&mut g.margin, side, v, em, true)
                } else if let Some(side) = k.strip_prefix("padding") {
                    edges(&mut g.pad, side, v, em, false)
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Element<'a> {
    tag: &'a str,
    id: &'a str,
    class: &'a str,
    link: bool,
    position: u32,
}
fn compound(mut key: &str, e: Element) -> bool {
    if key == ":root" {
        return e.tag.eq_ignore_ascii_case("html");
    }
    if let Some(selector) = key
        .strip_suffix(":link")
        .or_else(|| key.strip_suffix(":any-link"))
    {
        if !e.link {
            return false;
        }
        key = selector;
    }
    if let Some((base, test)) = key.split_once(':') {
        let ok = match test {
            "first-child" => e.position == 1,
            "nth-child(odd)" => e.position % 2 == 1,
            "nth-child(even)" => e.position.is_multiple_of(2),
            _ => {
                test.strip_prefix("nth-child(")
                    .and_then(|v| v.strip_suffix(')'))
                    .and_then(|v| v.parse::<u32>().ok())
                    == Some(e.position)
            }
        };
        if !ok {
            return false;
        }
        key = base;
    }
    let n = key.find(['.', '#']).unwrap_or(key.len());
    let tag = &key[..n];
    if !tag.is_empty() && tag != "*" && !tag.eq_ignore_ascii_case(e.tag) {
        return false;
    }
    key = &key[n..];
    while !key.is_empty() {
        let id = key.starts_with('#');
        key = &key[1..];
        let n = key.find(['.', '#']).unwrap_or(key.len());
        let name = &key[..n];
        if name.is_empty()
            || if id {
                e.id != name
            } else {
                !e.class.split_ascii_whitespace().take(48).any(|v| v == name)
            }
        {
            return false;
        }
        key = &key[n..];
    }
    true
}
struct Rule {
    key: String,
    body: usize,
    weight: u32,
}
impl Rule {
    fn matches(&self, e: Element, stack: &[Frame]) -> bool {
        let mut keys = self.key.split_ascii_whitespace().rev();
        if !compound(keys.next().unwrap_or(""), e) {
            return false;
        }
        let mut ancestors = stack.iter().skip(1).rev();
        let mut direct = false;
        for key in keys {
            if key == ">" {
                direct = true;
                continue;
            }
            loop {
                let Some(f) = ancestors.next() else {
                    return false;
                };
                if compound(
                    key,
                    Element {
                        tag: f.name,
                        id: f.id,
                        class: f.class,
                        position: f.position,
                        link: f.name.eq_ignore_ascii_case("a") && f.style.link != 0,
                    },
                ) {
                    break;
                }
                if direct {
                    return false;
                }
            }
            direct = false;
        }
        !direct
    }
}
#[derive(Default)]
pub struct Sheet {
    pub urls: Vec<String>,
    rules: Vec<Rule>,
    bodies: Vec<String>,
    index: HashMap<String, Vec<usize>>,
    vars: HashMap<String, String>,
    hits: Vec<usize>,
    rem: u8,
    bytes: usize,
    work: usize,
}
pub fn media(query: &str, width: i32) -> bool {
    query.split(',').any(|q| {
        let q = q.trim();
        if q.starts_with("print")
            || q.starts_with("not screen")
            || q.contains("prefers-color-scheme:dark")
            || q.contains("prefers-color-scheme: dark")
        {
            return false;
        }
        for (key, min) in [("min-width", true), ("max-width", false)] {
            for (_, test) in q.match_indices(key).map(|(i, k)| (k, &q[i + k.len()..])) {
                let Some(v) = test.trim_start().strip_prefix(':') else {
                    continue;
                };
                let v = v.split(')').next().unwrap_or("").trim();
                let limit = if let Some(expr) = v.strip_prefix("calc(") {
                    let mut terms = expr.split_ascii_whitespace();
                    match (
                        terms.next().and_then(|t| px(t, 16)),
                        terms.next(),
                        terms.next().and_then(|t| px(t, 16)),
                        terms.next(),
                    ) {
                        (Some(l), Some("-"), Some(r), None) => Some(l.saturating_sub(r)),
                        (Some(l), Some("+"), Some(r), None) => Some(l.saturating_add(r)),
                        _ => None,
                    }
                } else {
                    px(v, 16)
                };
                let Some(limit) = limit else { return false };
                if min && width < i32::from(limit) || !min && width > i32::from(limit) {
                    return false;
                }
            }
        }
        true
    })
}
// Quotes, escapes and nested media groups must not terminate a rule early.
fn end(src: &str) -> Option<usize> {
    let (mut depth, mut quote, mut escape) = (1, 0, false);
    for (i, c) in src.bytes().enumerate() {
        if escape {
            escape = false;
            continue;
        }
        if c == b'\\' {
            escape = true;
            continue;
        }
        if quote != 0 {
            if c == quote {
                quote = 0
            }
            continue;
        }
        match c {
            b'"' | b'\'' => quote = c,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
impl Sheet {
    pub fn add(&mut self, s: &str, width: i32) {
        if self.bytes + s.len() > 1024 * 1024 {
            return;
        }
        self.bytes += s.len();
        let mut css = String::with_capacity(s.len());
        let mut rest = s;
        while let Some((a, b)) = rest.split_once("/*") {
            css.push_str(a);
            rest = b.split_once("*/").map_or("", |(_, r)| r)
        }
        css.push_str(rest);
        self.group(&css, width, 0, 0)
    }
    pub fn compatibility(&mut self, css: &str, width: i32) {
        self.group(css, width, 0, 1 << 28)
    }
    fn group(&mut self, mut src: &str, width: i32, depth: u8, boost: u32) {
        if depth > 8 {
            return;
        }
        while let Some((head, rest)) = src.split_once('{') {
            if self.rules.len() >= 8192 || self.bodies.len() >= 4096 {
                return;
            }
            let Some(i) = end(rest) else { break };
            let body = &rest[..i];
            src = &rest[i + 1..];
            let head = head.rsplit(';').next().unwrap_or_default().trim();
            if let Some(query) = head.strip_prefix("@media") {
                if media(&query.to_ascii_lowercase(), width) {
                    self.group(body, width, depth + 1, boost)
                }
                continue;
            }
            if head.starts_with("@layer") {
                self.group(body, width, depth + 1, boost);
                continue;
            }
            if head.starts_with('@') || body.contains('{') || body.len() > 65536 {
                continue;
            }
            let id = self.bodies.len();
            self.bodies.push(normalize(body));
            for key in head.split(',').map(str::trim) {
                if self.rules.len() >= 8192 {
                    break;
                }
                if key.is_empty()
                    || key.len() > 220
                    || key.contains(['~', '+', '[', ']', '\\'])
                    || (key.contains(':')
                        && key != ":root"
                        && key.split_ascii_whitespace().any(|part| {
                            part.split_once(':').is_some_and(|(_, suffix)| {
                                !matches!(suffix, "link" | "any-link" | "first-child")
                                    && !suffix.starts_with("nth-child(")
                            })
                        }))
                {
                    continue;
                }
                let key = key.replace('>', " > ");
                let Some(last) = key.split_ascii_whitespace().next_back() else {
                    continue;
                };
                let last = if last == ":root" {
                    last
                } else {
                    last.split_once(':').map_or(last, |(base, _)| base)
                };
                let bucket = if last.is_empty() {
                    "*".to_string()
                } else if last == ":root" {
                    "html".to_owned()
                } else if let Some(n) = last.rfind(['.', '#']) {
                    last[n..].to_string()
                } else {
                    last.to_ascii_lowercase()
                };
                let weight = boost
                    + key.matches('#').count() as u32 * 65536
                    + (key.matches('.').count() + key.matches(':').count()) as u32 * 256
                    + key
                        .split_ascii_whitespace()
                        .filter(|s| !s.starts_with(['#', '.', '*', '>']))
                        .count() as u32;
                self.index.entry(bucket).or_default().push(self.rules.len());
                self.rules.push(Rule {
                    key,
                    body: id,
                    weight,
                });
            }
        }
    }
    pub(super) fn hides(&self, tag: &str, a: &super::html::Attrs, stack: &[Frame]) -> bool {
        let e = Element {
            tag,
            id: a.id,
            class: a.class,
            position: stack.last().unwrap().children,
            link: tag == "a" && !a.href.is_empty(),
        };
        let hit = |k: &str| {
            self.index
                .get(k)
                .is_some_and(|ids| ids.iter().any(|&i| self.rules[i].matches(e, stack)))
        };
        hit(tag)
            || !a.id.is_empty() && hit(&format!("#{}", a.id))
            || a.class
                .split_ascii_whitespace()
                .take(48)
                .any(|c| hit(&format!(".{c}")))
    }
    pub(super) fn apply(
        &mut self,
        tag: &str,
        a: &super::html::Attrs,
        stack: &[Frame],
        s: &mut Style,
        d: &mut Display,
        g: &mut Geometry,
    ) {
        let e = Element {
            tag,
            id: a.id,
            class: a.class,
            position: stack.last().unwrap().children,
            link: tag == "a" && !a.href.is_empty(),
        };
        let mut target = Target {
            urls: &mut self.urls,
            s,
            d,
            g,
            rem: if self.rem == 0 { 16 } else { self.rem },
            parent: stack.last().unwrap().style,
        };
        // HTML presentation hints precede author CSS in the cascade.
        if !a.bgcolor.is_empty() {
            target.set("background-color", &a.bgcolor.to_ascii_lowercase())
        }
        if matches!(tag, "table" | "td" | "th" | "img" | "svg" | "hr") && !a.width.is_empty() {
            target.set("width", a.width)
        }
        if matches!(tag, "td" | "th") {
            target.g.span = a.colspan.parse::<u8>().unwrap_or(1).clamp(1, 32)
        }
        if tag == "table"
            && (a.align.eq_ignore_ascii_case("center")
                || stack
                    .last()
                    .is_some_and(|f| f.name.eq_ignore_ascii_case("center")))
        {
            target.g.margin = [0, AUTO, 0, AUTO];
            target.s.align = Align::Left
        } else if tag == "center" {
            target.s.align = Align::Center
        } else if !a.align.is_empty() {
            target.set(
                if tag == "img" { "float" } else { "text-align" },
                &a.align.to_ascii_lowercase(),
            )
        }
        self.hits.clear();
        let mut lookup = |bucket: &str| {
            if let Some(ids) = self.index.get(bucket) {
                for &i in ids {
                    if self.work >= 64 * 1024 * 1024 || self.hits.len() >= 192 {
                        break;
                    }
                    let r = &self.rules[i];
                    self.work += 32 + r.key.len();
                    if r.matches(e, stack) {
                        self.hits.push(i)
                    }
                }
            }
        };
        lookup("*");
        lookup(tag);
        if !a.id.is_empty() {
            lookup(&format!("#{}", a.id))
        }
        for name in a.class.split_ascii_whitespace().take(48) {
            lookup(&format!(".{name}"))
        }
        self.hits
            .sort_unstable_by_key(|i| (self.rules[*i].weight, *i));
        self.hits.dedup();
        let inline = normalize(a.style);
        let mut em_width = None;
        for important in [false, true] {
            for body in self
                .hits
                .iter()
                .map(|&id| self.bodies[self.rules[id].body].as_str())
                .chain(std::iter::once(inline.as_str()))
            {
                if self.work > 64 * 1024 * 1024 {
                    break;
                }
                self.work += body.len();
                if important && !body.contains('!') {
                    continue;
                }
                for decl in body.split(';') {
                    let Some((k, v)) = decl.split_once(':') else {
                        continue;
                    };
                    let k = k.trim();
                    let v = v.trim();
                    let normal = v.strip_suffix("!important");
                    if normal.is_some() != important {
                        continue;
                    }
                    let v = normal.unwrap_or(v).trim();
                    if v.len() > 512 || v.is_empty() {
                        continue;
                    }
                    if matches!(k, "width" | "inline-size" | "flex-basis") {
                        em_width = v
                            .strip_suffix("em")
                            .and_then(|q| q.parse::<f32>().ok())
                            .filter(|q| q.is_finite());
                    }
                    if k.starts_with("--") {
                        if matches!(tag, "body" | "html") && self.vars.len() < 512 && k.len() < 96 {
                            self.vars.insert(k.into(), v.into());
                        }
                        continue;
                    }
                    if let Some((before, rest)) = v.split_once("var(")
                        && let Some((args, after)) = rest.split_once(')')
                    {
                        let (name, fallback) = args.split_once(',').unwrap_or((args, ""));
                        let value = self
                            .vars
                            .get(name.trim())
                            .map_or(fallback.trim(), String::as_str);
                        if !value.is_empty() {
                            target.set(k, &format!("{before}{value}{after}"))
                        }
                    } else {
                        target.set(k, v)
                    }
                }
            }
        }
        if let Some(n) = em_width {
            target.g.width = (n * target.s.font.px as f32).round().clamp(0., 4096.) as i16;
        }

        if target.g.clipped
            || target.g.path_empty
            || target.g.invisible
            || (target.g.overflow_hidden && target.g.width == 1 && target.g.min_height == 1)
        {
            *target.d = Display::Hidden
        }
        if tag == "html" {
            self.rem = target.s.font.px
        }
    }
}
