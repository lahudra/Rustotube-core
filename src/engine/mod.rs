#![forbid(unsafe_code)]
pub mod css;
mod flow;
pub mod lite;
mod picture;
pub mod showcase;
pub mod svg;
pub mod youtube;
pub use picture::Picture;
pub mod html;
pub mod layout;
use css::{Display, Flow, Geometry, Sheet};
const BUTTON: &str = "rustotube:button/";
pub const SERIF: u8 = 64;
pub const SANS: u8 = 128;
use html::{Token, Tokens, attrs, decode};

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const MONO: u8 = 4;
pub const UNDER: u8 = 8;
pub const INK: u32 = 0x1a3039;
pub const LINK: u32 = 0x007669;
const LIMIT: usize = 32768;
const TEXT_LIMIT: usize = 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Font {
    pub px: u8,
    pub flags: u8,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style {
    pub fg: u32,
    pub bg: u32,
    pub font: Font,
    pub link: u16,
    pub indent: u8,
    pub align: Align,
    pub pre: bool,
    pub line: u8,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            fg: INK,
            bg: 0xffffff,
            font: Font { px: 17, flags: 0 },
            link: 0,
            indent: 0,
            align: Align::Left,
            pre: false,
            line: 150,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Item {
    Span { start: u32, end: u32, style: Style },
    Break(u8),
    Rule,
    Image { id: u16, pos: u32, style: Style },
    Search { pos: u32, style: Style },
    Topic { pos: u32, topic: u8, style: Style },
}

// Preorder intervals into the flat item arena. `next` skips an entire subtree.
struct Block {
    start: usize,
    end: usize,
    next: usize,
    geo: Geometry,
}
pub struct SearchForm {
    pub action: String,
    pub name: String,
    pub hint: String,
    pub link: u16,
}
#[derive(Default)]
pub struct PageStyles {
    pub cosmetic: Option<Box<Sheet>>,
    pub width: i32,
    pub sheets: Vec<String>,
    pub vector: bool,
}
// Flat text arena, no DOM and no per-word strings. Offsets are UTF-16 code units.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Offer,
    Answer,
    Retry,
}
pub struct Document {
    pub check: Option<Check>,
    pub widget: Option<String>,
    /// No renderable body before the engine inserted its empty-page notice.
    pub empty_body: bool,
    pub title: String,
    pub text: Vec<u16>,
    pub items: Vec<Item>,
    pub links: Vec<String>,
    pub pictures: Vec<Picture>,
    pub filters: Option<Box<lite::Filters>>,
    pub showcase: Option<Box<showcase::Gallery>>,
    pub collapsed: bool,
    pub channel: Option<(String, String)>,
    pub discussion: Option<Box<youtube::comments::Thread>>,
    pub youtube_en: bool,
    pub video_search: Option<String>,
    pub anchors: Vec<(String, usize)>,
    pub background: u32,
    pub limited: bool,
    space: bool,
    blocks: Vec<Block>,
    pub form: Option<SearchForm>,
}
struct Frame<'a> {
    name: &'a str,
    id: &'a str,
    class: &'a str,
    geo: Geometry,
    block: Option<usize>,
    form: Option<&'a str>,
    style: Style,
    display: Display,
    gap: u8,
    counter: usize,
    children: u32,
    position: u32,
}
impl Frame<'_> {
    fn hidden(&self) -> bool {
        self.display == Display::Hidden
    }
}
impl Document {
    fn new() -> Self {
        Self {
            title: String::new(),
            check: None,
            widget: None,
            empty_body: false,
            text: Vec::new(),
            items: Vec::new(),
            links: Vec::new(),
            pictures: Vec::new(),
            filters: None,
            showcase: None,
            collapsed: false,
            channel: None,
            discussion: None,
            youtube_en: false,
            video_search: None,
            anchors: Vec::new(),
            background: 0xffffff,
            limited: false,
            space: false,
            blocks: Vec::new(),
            form: None,
        }
    }
    fn span(&mut self, text: &str, style: Style) {
        let start = self.text.len() as u32;
        for c in text.chars() {
            if self.text.len() >= TEXT_LIMIT {
                self.limited = true;
                break;
            }
            if c.is_ascii_whitespace() {
                if !style.pre {
                    self.space = matches!(self.items.last(), Some(Item::Span { .. }))
                        || self.text.len() > start as usize;
                    continue;
                }
                if c == '\r' {
                    continue;
                }
                if c == '\t' {
                    self.text.extend([32; 4]);
                    continue;
                }
            } else if c.is_control() {
                continue;
            }
            if self.space {
                self.space = false;
                self.text.push(32)
            }
            self.text.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        }
        let end = self.text.len() as u32;
        if start == end {
            return;
        }
        if let Some(Item::Span {
            end: e, style: s, ..
        }) = self.items.last_mut()
            && *s == style
        {
            *e = end;
            return;
        }
        self.items.push(Item::Span { start, end, style });
    }
    fn line(&mut self, gap: u8) {
        self.space = false;
        match self.items.last_mut() {
            None => {}
            Some(Item::Break(g)) => *g = (*g).max(gap),
            _ => {
                self.items.push(Item::Break(gap));
                self.text.push(10)
            }
        }
    }
    fn pop(&mut self, stack: &mut Vec<Frame<'_>>, index: usize) {
        for frame in stack.drain(index..).rev() {
            if let Some(i) = frame.block {
                self.blocks[i].end = self.items.len();
                self.blocks[i].next = self.blocks.len();
            }
            if frame.display == Display::Block {
                self.line(frame.gap)
            }
        }
    }
    // Import rendered text and local buttons, never child HTML, CSS, links,
    // media or form destinations into the embedding page.
    pub fn frame(&mut self, url: &url::Url, html: &str, slot: usize) {
        let frame = Self::html(html);
        let origin = url.origin().ascii_serialization();
        self.line(12);
        self.items.push(Item::Rule);
        self.line(8);
        self.span(
            &format!("Фрейм · {origin}"),
            Style {
                fg: 0x52677a,
                ..Default::default()
            },
        );
        self.line(6);
        for item in frame.items.into_iter().take(512) {
            match item {
                Item::Span { start, end, style } => {
                    let mut local = Style::default();
                    if style.link != 0
                        && self.links.len() < 4096
                        && let Some(id) = frame
                            .links
                            .get(style.link as usize - 1)
                            .and_then(|s| s.strip_prefix(BUTTON))
                            .and_then(|s| s.parse::<usize>().ok())
                            .filter(|i| *i < 64)
                    {
                        self.links.push(format!("{}{}", BUTTON, slot * 64 + id));
                        local.link = self.links.len() as u16;
                        local.fg = LINK;
                        local.font.flags = BOLD | UNDER;
                    }
                    self.span(
                        &String::from_utf16_lossy(&frame.text[start as usize..end as usize]),
                        local,
                    );
                }
                Item::Break(_) => self.line(4),
                _ => (),
            }
        }
        self.line(10);
        if let Some(root) = self.blocks.first_mut() {
            root.end = self.items.len()
        }
    }
    pub fn plain(s: &str) -> Self {
        let mut d = Self::new();
        d.span(
            s,
            Style {
                font: Font {
                    px: 15,
                    flags: MONO,
                },
                pre: true,
                ..Style::default()
            },
        );
        d
    }
    pub fn message(title: &str, detail: &str) -> Self {
        let mut d = Self::new();
        d.title = title.to_owned();
        d.span(
            title,
            Style {
                font: Font {
                    px: 30,
                    flags: BOLD,
                },
                ..Style::default()
            },
        );
        d.line(14);
        d.span(detail, Style::default());
        d
    }
    fn check_link(&mut self, label: &str) {
        self.line(25);
        self.links.push(String::new());
        self.span(
            label,
            Style {
                link: 1,
                fg: 0x225dcc,
                font: Font {
                    px: 18,
                    flags: BOLD | UNDER,
                },
                ..Default::default()
            },
        );
    }
    pub fn retry(&mut self) {
        self.check = Some(Check::Retry);
        self.check_link("Повторить загрузку   ↻");
    }
    pub fn verification(host: &str) -> Self {
        let mut d = Self::message(
            "Ручная проверка",
            &format!(
                "{host} предлагает пройти проверку. Если продолжить, Rustotube заново запросит форму и временно разрешит cookies только для этой проверки на этом сайте. Ответ не попадёт в историю."
            ),
        );
        d.check = Some(Check::Offer);
        d.check_link("Загрузить проверку   →");
        d
    }
    pub fn challenge(host: &str, image: Option<Vec<u8>>, prompt: &str, choice: bool) -> Self {
        let hint = if choice {
            "Номер варианта"
        } else if image.is_some() {
            "Код с картинки"
        } else {
            "Ответ"
        };
        let mut d = Self::message(
            if choice {
                "Введите номер варианта"
            } else if image.is_some() {
                "Введите код с картинки"
            } else {
                "Введите ответ на вопрос"
            },
            &format!(
                "Ответ получит {host}. Сеанс действует 3 минуты. Не вводите пароли или коды из СМС."
            ),
        );
        d.check = Some(Check::Answer);
        if !prompt.trim().is_empty() {
            d.line(12);
            d.span(prompt.trim(), Style::default());
        }
        if let Some(bytes) = image {
            d.line(22);
            d.push_image(
                Picture {
                    key: 0,
                    src: String::new(),
                    encoded: Some(bytes),
                    alt: "Код проверки".into(),
                    width: 320,
                    height: 112,
                    card: None,
                },
                Style::default(),
            );
        }
        d.line(18);
        d.links.push(String::new());
        d.form = Some(SearchForm {
            action: String::new(),
            name: String::new(),
            hint: hint.into(),
            link: 1,
        });
        d.items.push(Item::Search {
            pos: d.text.len() as u32,
            style: Style {
                link: 1,
                ..Default::default()
            },
        });
        d.line(12);
        d.span(
            "Enter — отправить     ·     F5 — начать заново",
            Style {
                fg: 0x576471,
                ..Default::default()
            },
        );
        d
    }
    pub fn html(source: &str) -> Self {
        Self::parse(source, &[], None, None)
    }
    pub fn web(source: &str, sources: &[(String, String)], styles: &PageStyles) -> Self {
        Self::parse(source, sources, Some(styles), styles.cosmetic.as_deref())
    }
    fn parse(
        source: &str,
        sources: &[(String, String)],
        styles: Option<&PageStyles>,
        cosmetic: Option<&Sheet>,
    ) -> Self {
        let mut d = Self::new();
        let web = styles.is_some();
        let width = styles.map_or(1024, |v| v.width);
        if web {
            d.blocks.push(Block {
                start: 0,
                end: 0,
                next: 0,
                geo: Geometry::default(),
            });
        }
        for (label, target) in sources.iter().take(12) {
            let mut style = Style::default();
            if !target.is_empty() {
                d.links.push(target.clone());
                style.link = d.links.len() as u16;
                style.fg = LINK;
                style.font.flags = BOLD;
            } else {
                style.fg = 0x535d68;
                style.font.px = 15;
            }
            d.span(label, style);
            d.line(10);
        }
        if !sources.is_empty() {
            d.items.push(Item::Rule);
            d.line(14);
        }
        let mut sheet = Sheet::default();
        if let Some(styles) = styles {
            for text in &styles.sheets {
                sheet.add(text, width)
            }
        }
        for token in Tokens(source) {
            match token {
                Token::Raw("style", _, s) if !web => sheet.add(s, width),
                Token::Raw("title", _, s) if d.title.is_empty() => {
                    d.title = decode(s.trim())
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(160)
                        .collect()
                }
                _ => {}
            }
        }
        if styles.is_some_and(|s| s.vector) {
            sheet.compatibility(include_str!("vector.css"), width)
        }
        let initial = if web {
            Style {
                font: Font { px: 16, flags: 0 },
                fg: 0x202122,
                line: 135,
                ..Style::default()
            }
        } else {
            Style::default()
        };
        let mut stack = vec![Frame {
            name: "",
            id: "",
            class: "",
            block: None,
            form: None,
            geo: Geometry::default(),
            style: initial,
            display: Display::Inline,
            gap: 0,
            counter: 0,
            children: 0,
            position: 0,
        }];
        let mut icon_bytes = 192 * 1024;
        for (index, token) in Tokens(source).enumerate() {
            if index > 100_000 || d.items.len() >= LIMIT || d.blocks.len() >= 16384 || d.limited {
                d.limited = true;
                break;
            }
            let mut icon = "";
            let (name, raw) = match token {
                Token::Text(t) => {
                    let top = stack.last().unwrap();
                    if !top.hidden() {
                        let decoded = decode(t);
                        if !top.style.pre && decoded.bytes().all(|b| b.is_ascii_whitespace()) {
                            d.span(" ", top.style)
                        } else {
                            d.span(&decoded, top.style)
                        }
                    }
                    continue;
                }
                Token::Raw("svg", raw, content) if web => {
                    let bytes = raw.len() + content.len() + 11;
                    if bytes > icon_bytes
                        || bytes > svg::LIMIT
                        || d.pictures.len() >= 512
                        || content.contains("<use")
                        || content.contains("<symbol")
                        || content.trim().is_empty()
                    {
                        continue;
                    }
                    icon_bytes -= bytes;
                    icon = content;
                    ("svg", raw)
                }
                Token::Raw(..) => continue,
                Token::Close(k) => {
                    if let Some(i) = stack.iter().rposition(|f| f.name.eq_ignore_ascii_case(k)) {
                        d.pop(&mut stack, i)
                    }
                    continue;
                }
                Token::Open(name, raw) => (name, raw),
            };
            let tag = name.to_ascii_lowercase();
            let t = tag.as_str();
            if matches!(
                t,
                "base" | "meta" | "link" | "embed" | "param" | "col" | "area" | "track" | "wbr"
            ) {
                continue;
            }
            // Common optional end tags in articles, lists and tables.
            if matches!(t, "p" | "li" | "tr" | "td" | "th" | "body" | "option") {
                let mut close = None;
                for (i, f) in stack.iter().enumerate().rev() {
                    if (t == "body" && f.name.eq_ignore_ascii_case("head"))
                        || f.name.eq_ignore_ascii_case(t)
                        || (matches!(t, "th" | "td")
                            && (f.name.eq_ignore_ascii_case("th")
                                || f.name.eq_ignore_ascii_case("td")))
                    {
                        close = Some(i);
                        break;
                    }
                    if ["ul", "ol", "table", "tr", "select"]
                        .iter()
                        .any(|n| f.name.eq_ignore_ascii_case(n))
                    {
                        break;
                    }
                }
                if let Some(i) = close {
                    d.pop(&mut stack, i)
                }
            }
            stack.last_mut().unwrap().children += 1;
            let parent = stack.last().unwrap();
            let position = parent.children;
            let mut s = parent.style;
            let a = attrs(raw);
            let hidden = parent.hidden()
                || cosmetic.is_some_and(|rules| rules.hides(t, &a, &stack))
                || matches!(
                    t,
                    "head" | "select" | "datalist" | "button" | "template" | "canvas" | "object"
                );
            if t == "input" {
                if web
                    && !hidden
                    && !a.hidden
                    && d.form.is_none()
                    && d.links.len() < 4096
                    && !a.name.is_empty()
                    && (a.kind.eq_ignore_ascii_case("search")
                        || (matches!(a.kind, "" | "text")
                            && matches!(a.name, "q" | "search" | "query")))
                    && let Some(action) = stack
                        .iter()
                        .rev()
                        .find(|f| f.name.eq_ignore_ascii_case("form"))
                        .and_then(|f| f.form)
                {
                    let mut display = Display::Inline;
                    let mut geometry = Geometry::element(t, &parent.geo);
                    sheet.apply(t, &a, &stack, &mut s, &mut display, &mut geometry);
                    if display == Display::Hidden {
                        continue;
                    }
                    d.links.push(String::new());
                    s.link = d.links.len() as u16;
                    d.form = Some(SearchForm {
                        action: decode(action).into_owned(),
                        name: a.name.into(),
                        hint: decode(a.placeholder).chars().take(80).collect(),
                        link: s.link,
                    });
                    d.items.push(Item::Search {
                        pos: d.text.len() as u32,
                        style: s,
                    });
                }
                continue;
            }
            // Surface media as explicit links. Never autoplay a page's resources.
            if matches!(t, "video" | "audio" | "source") {
                let kind = if t == "source" {
                    stack
                        .iter()
                        .rev()
                        .find_map(|frame| {
                            if frame.name.eq_ignore_ascii_case("picture") {
                                Some("")
                            } else if frame.name.eq_ignore_ascii_case("video") {
                                Some("video")
                            } else if frame.name.eq_ignore_ascii_case("audio") {
                                Some("audio")
                            } else {
                                None
                            }
                        })
                        .unwrap_or("")
                } else {
                    t
                };
                if !kind.is_empty()
                    && !hidden
                    && !a.hidden
                    && !a.src.is_empty()
                    && d.links.len() < 4096
                    && !sources.iter().any(|(_, src)| *src == decode(a.src))
                {
                    let mut media = s;
                    d.links.push(decode(a.src).into_owned());
                    media.link = d.links.len() as u16;
                    media.fg = LINK;
                    media.font.flags |= BOLD;
                    d.line(8);
                    d.span(
                        if kind == "video" {
                            "▶  Смотреть видео"
                        } else {
                            "▶  Слушать аудио"
                        },
                        media,
                    );
                    d.line(8);
                }
                if t == "source" {
                    continue;
                }
            }
            let mut gap = match t {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => 18,
                "p" | "ul" | "ol" | "figure" | "blockquote" | "pre" | "section" | "article" => 12,
                "li" | "tr" | "dt" | "dd" | "div" | "header" | "footer" | "nav" | "main"
                | "address" | "aside" | "form" | "details" | "summary" | "option" | "table"
                | "body" | "dl" => 4,
                _ => 0,
            };
            let mut geo = Geometry::element(t, &parent.geo);
            let mut display = if gap > 0
                || (web
                    && matches!(
                        t,
                        "html"
                            | "thead"
                            | "tbody"
                            | "tfoot"
                            | "td"
                            | "th"
                            | "figcaption"
                            | "caption"
                            | "center"
                            | "fieldset"
                    )) {
                Display::Block
            } else {
                Display::Inline
            };
            match t {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    s.font.px = [34, 28, 23, 20, 18, 16][(t.as_bytes()[1] - b'1') as usize];
                    s.font.flags |= BOLD
                }
                "b" | "strong" | "th" | "dt" | "summary" => s.font.flags |= BOLD,
                "i" | "em" | "cite" => s.font.flags |= ITALIC,
                "u" => s.font.flags |= UNDER,
                "mark" => s.bg = 0xffecae,
                "small" | "sub" | "sup" => s.font.px = 13,
                "code" | "kbd" | "samp" | "pre" => {
                    s.font.flags |= MONO;
                    s.font.px = 15;
                    if t == "pre" {
                        s.pre = true
                    }
                }
                "blockquote" | "dd" | "ul" | "ol" => {
                    s.indent = (s.indent + 1).min(6);
                    if t == "blockquote" {
                        s.font.flags |= ITALIC
                    }
                }
                "a" if !hidden
                    && !a.href.is_empty()
                    && d.links.len() < 4096
                    && !decode(a.href)
                        .strip_prefix(BUTTON)
                        .is_some_and(|id| id.parse::<u8>().is_ok_and(|v| v >= 64)) =>
                {
                    d.links.push(decode(a.href).into_owned());
                    s.link = d.links.len() as u16;
                    s.fg = if web { 0x0000ee } else { LINK };
                    s.font.flags |= UNDER
                }
                _ => {}
            }
            if !hidden && !a.hidden {
                sheet.apply(t, &a, &stack, &mut s, &mut display, &mut geo)
            }
            if web
                && display != Display::Hidden
                && (geo.float != 0
                    || geo.positioned != 0
                    || (parent.geo.flow != Flow::Stack && !matches!(t, "br" | "hr")))
            {
                display = Display::Block
            }
            let mut block = None;
            if hidden || a.hidden {
                display = Display::Hidden
            }
            if display != Display::Hidden {
                if matches!(t, "body" | "html") {
                    d.background = s.bg
                }
                if display == Display::Block {
                    gap = gap.max(3);
                    d.line(gap);
                    if web {
                        if geo.wallpaper != 0 {
                            let path = &sheet.urls[geo.wallpaper as usize - 1];
                            geo.wallpaper = 0;
                            if d.pictures.len() < 512 {
                                let id = d.pictures.len() as u16;
                                d.pictures.push(Picture {
                                    key: id,
                                    src: path.clone(),
                                    encoded: None,
                                    alt: String::new(),
                                    width: 960,
                                    height: 720,
                                    card: None,
                                });
                                geo.wallpaper = id + 1;
                            }
                        }
                        block = Some(d.blocks.len());
                        d.blocks.push(Block {
                            start: d.items.len(),
                            end: 0,
                            next: 0,
                            geo,
                        });
                    }
                }
                if !a.id.is_empty() && d.anchors.len() < 4096 {
                    d.anchors.push((a.id.into(), d.items.len()))
                }
                match t {
                    "br" => {
                        if let Some(Item::Break(g)) = d.items.last_mut() {
                            *g = g.saturating_add(18).min(26)
                        } else {
                            d.line(0)
                        }
                    }
                    "hr" => {
                        d.line(14);
                        d.items.push(Item::Rule);
                        d.line(14)
                    }
                    "li" if !geo.list_off => {
                        let list = stack.iter_mut().rev().find(|p| {
                            p.name.eq_ignore_ascii_case("ol") || p.name.eq_ignore_ascii_case("ul")
                        });
                        if let Some(l) = list
                            && l.name.eq_ignore_ascii_case("ol")
                        {
                            l.counter += 1;
                            d.span(&format!("{}. ", l.counter), s)
                        } else {
                            d.span("•  ", s)
                        }
                    }
                    "td" | "th" => d.span(" ", s),
                    "img" => d.image(&a, s, web.then_some(geo)),
                    "svg" => d.inline_svg(raw, icon, &a, s, geo),
                    _ => {}
                }
            }
            if !matches!(t, "img" | "svg" | "hr" | "br") {
                if stack.len() >= 128 {
                    d.limited = true;
                    break;
                }
                stack.push(Frame {
                    name,
                    id: a.id,
                    class: a.class,
                    geo,
                    block,
                    form: (t == "form"
                        && (a.method.is_empty() || a.method.eq_ignore_ascii_case("get"))
                        && a.action.len() <= 8192)
                        .then_some(a.action),
                    style: s,
                    display,
                    gap,
                    counter: 0,
                    children: 0,
                    position,
                })
            } else if let Some(i) = block {
                d.blocks[i].end = d.items.len();
                d.blocks[i].next = d.blocks.len();
                d.line(0)
            }
        }
        if web {
            d.pop(&mut stack, 1);
            d.blocks[0].end = d.items.len();
            d.blocks[0].next = d.blocks.len()
        }
        if d.text.is_empty() && d.pictures.is_empty() && d.form.is_none() {
            d.empty_body = true;
            d.span(
                "Нет доступного текста. Возможно, сайту нужны дополнительные веб-API.",
                Style::default(),
            )
        }
        if web {
            d.blocks[0].end = d.items.len();
        }
        d
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn text(d: &Document) -> String {
        String::from_utf16_lossy(&d.text)
    }
    #[test]
    fn article() {
        let d = Document::html(
            "<!doctype html><HEAD><title> A &amp; Б </title><script>abc<fake></ScRiPt></HEAD><!-- xxx --><body><h1>Привет &#x1f30d;!</h1><p> a <b> b </b> c <a data-x='>' HREF='x?a=1&amp;b=2'>go</a></p><ol><li>a<li>b</ol>",
        );
        assert_eq!(d.title, "A & Б");
        assert_eq!(d.links, ["x?a=1&b=2"]);
        assert_eq!(text(&d), "Привет 🌍!\na b c go\n1. a\n2. b\n");
    }
    #[test]
    fn cascade() {
        let d = Document::html(
            "<p class='x y' id=test style='font-size:99px'>hi</p><i hidden>no</i><div class=x>ok</div><style>#test{color:#abc} .y{color:red} p {font-weight:bold} .x{background:rgb(0,2,8)}</style>",
        );
        assert_eq!(text(&d), "hi\nok\n");
        let Item::Span { style: s, .. } = d.items[0] else {
            panic!()
        };
        assert_eq!(
            (s.fg, s.bg, s.font.px, s.font.flags),
            (0xaabbcc, 520, 88, BOLD)
        );
    }
    #[test]
    fn skip_controls() {
        let d = Document::html(
            "<form><select><option>country<option>city</select><button>send</button></form><p>result</p>",
        );
        assert_eq!(text(&d), "result\n");
    }
    #[test]
    fn embedded_media() {
        let d = Document::html(
            "<audio src='music.mp3'></audio><video><source src='clip?x=1&amp;t=2'></video><picture><source src='not-video.webp'></picture><div hidden><audio src='hidden.wav'></audio></div>",
        );
        assert_eq!(d.links, ["music.mp3", "clip?x=1&t=2"]);
        assert!(text(&d).contains("Смотреть видео"));
    }
    #[test]
    fn hostile() {
        assert!(Document::html(&"<a>".repeat(999)).limited);
        assert_eq!(
            text(&Document::html("2 < 3 &bad; <pre>a  b\n  c</pre><script>")),
            "2 < 3 &bad;\na  b\n  c\n"
        );
        assert_eq!(
            text(&Document::html("<b>hello</xyz><p>1 <i é='ю'>2</i></p>")),
            "hello\n1 2\n"
        );
    }
}

#[test]
fn positioned_background_and_em() {
    let d=Document::web("<div>Test</div>",&[],&PageStyles{sheets:vec!["div{background:url('/Cat.PNG') no-repeat 100% -8px;width:5em;border:1px blue}div{font-size:40px}".into()],..Default::default()});
    let g = &d.blocks[1].geo;
    assert_eq!(g.position, [100, 9992]);
    assert_eq!(g.width, 200);
    assert_eq!(g.border, [0; 4]);
    assert_eq!(d.pictures[g.wallpaper as usize - 1].src, "/Cat.PNG");
}
