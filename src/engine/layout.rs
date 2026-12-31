use super::{Align, Document, Font, Item, Style};

pub trait Metrics {
    // How many UTF-16 units fit in the available pixels?
    fn fit(&mut self, font: Font, text: &[u16], pixels: i32) -> usize;
    fn width(&mut self, font: Font, text: &[u16]) -> i32;
}
#[derive(Default)]
pub struct Layout {
    pub panels: Vec<super::flow::Panel>,
    pub(super) tallest: i32,
    pub boxes: Vec<Fragment>,
    pub anchors: Vec<i32>,
    pub height: i32,
    pub limited: bool,
}
pub struct Fragment {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub start: u32,
    pub end: u32,
    pub item: u32,
}
impl Layout {
    pub fn visible(&self, top: i32, bottom: i32) -> impl Iterator<Item = &Fragment> {
        let i = if self.tallest > 0 {
            self.boxes.partition_point(|b| b.y <= top - self.tallest)
        } else {
            self.boxes.partition_point(|b| b.y + b.height <= top)
        };
        self.boxes[i..]
            .iter()
            .take_while(move |b| b.y < bottom)
            .filter(move |b| b.y + b.height > top)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<&Fragment> {
        self.visible(y, y + 1)
            .filter(|b| x >= b.x && x < b.x + b.width)
            .last()
    }
}
struct Line {
    first: usize,
    x: i32,
    height: i32,
    align: Align,
}
impl Line {
    fn finish(&mut self, out: &mut Layout, right: i32) {
        let shift = match self.align {
            Align::Center => (right - self.x) / 2,
            Align::Right => right - self.x,
            Align::Left => 0,
        };
        for b in &mut out.boxes[self.first..] {
            b.x += shift.max(0);
            b.height = self.height
        }
        out.height += self.height;
        self.height = 0;
        self.first = out.boxes.len();
    }
}
pub(super) fn high(c: u16) -> bool {
    (0xd800..=0xdbff).contains(&c)
}
pub(super) fn cut(text: &[u16], mut n: usize) -> usize {
    if n > 0 && high(text[n - 1]) {
        n -= 1
    }
    n
}
impl Document {
    pub fn layout(&self, viewport: i32, height: i32, scale: i32, m: &mut impl Metrics) -> Layout {
        if !self.blocks.is_empty() {
            return self.flow(viewport, height, scale, m);
        }
        let px = |v: i32| (v * scale + 50) / 100;
        let yt = self.video_search.is_some();
        let watch = yt && self.pictures.first().is_some_and(|pic| pic.card.is_none());
        let rail = yt && !self.collapsed && viewport >= px(900);
        let aside =
            if watch && viewport >= px(if rail { 1160 } else { 960 }) && self.pictures.len() > 1 {
                (viewport * 27 / 100).clamp(px(352), px(510))
            } else {
                0
            };
        let margin = if rail { px(238) } else { 0 };
        let total = (viewport - margin - px(56)).clamp(
            80,
            px(if watch {
                1880
            } else if yt {
                1680
            } else {
                880
            })
            .max(80),
        );
        let width = (total - aside).max(60);
        let left = margin + (viewport - margin - total) / 2;
        let right = left + width;
        let mut out = Layout {
            height: if yt { px(8) } else { px(32) },
            ..Layout::default()
        };
        let mut line = Line {
            first: 0,
            x: left,
            height: 0,
            align: Align::Left,
        };
        let mut anchor = 0;
        let mut col = 0;
        let mut gallery_end = 0;
        let gutter = px(18);
        let columns = ((width + gutter) / px(if yt { 318 } else { 268 }).max(1)).clamp(1, 3);
        let tile = (width - gutter * (columns - 1)) / columns;
        let mut side_y = px(80);
        let mut welcome = false;
        'items: for (index, &item) in self.items.iter().enumerate() {
            while anchor < self.anchors.len() && self.anchors[anchor].1 <= index {
                out.anchors.push(out.height);
                anchor += 1
            }
            if index < gallery_end {
                continue;
            }
            let (mut i, end, s) = match item {
                Item::Break(gap) => {
                    line.finish(&mut out, right);
                    out.height += px(gap as i32);
                    continue;
                }
                Item::Search { pos, .. } => {
                    line.finish(&mut out, right);
                    out.boxes.push(Fragment {
                        x: if self.check.is_some() { left } else { px(16) },
                        y: out.height,
                        width: if self.check.is_some() {
                            width.min(px(448))
                        } else {
                            (viewport - px(36)).max(40)
                        },
                        height: px(48),
                        item: index as u32,
                        start: pos,
                        end: pos,
                    });
                    out.height += px(48);
                    line.first = out.boxes.len();
                    continue;
                }
                Item::Topic { pos, topic, .. } => {
                    let row = if width >= px(846) {
                        6
                    } else if width >= px(426) {
                        3
                    } else {
                        2
                    };
                    if !welcome {
                        line.finish(&mut out, right);
                        welcome = true;
                        if self.pictures.is_empty() {
                            out.height += px(132);
                        }
                        out.height += px(48 * (6 / row) + 10);
                    }
                    let w = (width - px(10) * (row - 1)) / row;
                    let i = i32::from(topic);
                    out.boxes.push(Fragment {
                        x: left + (i % row) * (w + px(10)),
                        y: out.height - px(48 * (6 / row) + 10) + (i / row) * px(48),
                        width: w,
                        height: px(37),
                        start: pos,
                        end: pos
                            + super::youtube::TOPICS[topic as usize]
                                .encode_utf16()
                                .count() as u32,
                        item: index as u32,
                    });
                    line.first = out.boxes.len();
                    continue;
                }
                Item::Image { id, pos, style } => {
                    let image = &self.pictures[id as usize];
                    if watch && image.card.is_none() {
                        line.finish(&mut out, right);
                        let h = (width * 9 / 16).min((height - px(190)).max(px(270)));
                        out.boxes.push(Fragment {
                            x: left,
                            y: out.height,
                            width,
                            height: h,
                            item: index as u32,
                            start: pos,
                            end: pos,
                        });
                        out.height += h;
                        line.first = out.boxes.len();
                        continue;
                    }
                    if image.card.is_some() && aside > 0 {
                        let w = aside - px(28);
                        let h = px(108);
                        out.boxes.push(Fragment {
                            x: right + px(28),
                            y: side_y,
                            width: w,
                            height: h,
                            item: index as u32,
                            start: pos,
                            end: pos + image.alt.encode_utf16().count() as u32,
                        });
                        side_y += h;
                        line.first = out.boxes.len();
                        continue;
                    }
                    if image.card.is_some() {
                        if col == 0 {
                            line.finish(&mut out, right);
                        }
                        let h = tile * 9 / 16 + px(86);
                        out.boxes.push(Fragment {
                            x: left + col * (tile + gutter),
                            y: out.height,
                            width: tile,
                            height: h,
                            start: pos,
                            end: pos + image.alt.encode_utf16().count() as u32,
                            item: index as u32,
                        });
                        col = (col + 1) % columns;
                        line.height = h;
                        line.align = Align::Left;
                        if col == 0 {
                            line.finish(&mut out, right);
                        }
                        continue;
                    }
                    let (w, h) = image.size(width, scale);
                    let inline = h <= px(36) && w <= px(140);
                    if !inline && columns > 1 {
                        // Adjacent photos (including small table-cell gaps) share one row.
                        // Keep the line's bottom identical for every box for binary hit testing.
                        let mut group = [(0usize, 0u32, 0f64); 3];
                        let mut count = 0;
                        let mut next = index;
                        let mut ratios = 0.0;
                        let mut max_h = 0;
                        while count < columns as usize {
                            let Some(&Item::Image { id, pos, .. }) = self.items.get(next) else {
                                break;
                            };
                            let pic = &self.pictures[id as usize];
                            if pic.card.is_some() || pic.height < 50 || pic.width < 70 {
                                break;
                            }
                            let ratio = f64::from(pic.width) / f64::from(pic.height);
                            if !(0.4..=3.0).contains(&ratio) {
                                break;
                            }
                            group[count] = (next, pos, ratio);
                            ratios += ratio;
                            max_h = max_h.max(px(i32::from(pic.height)));
                            count += 1;
                            next += 1;
                            if matches!(self.items.get(next), Some(Item::Break(0..=8))) {
                                next += 1;
                            }
                        }
                        if count >= 2 {
                            line.finish(&mut out, right);
                            out.height += px(6);
                            let gap = px(10);
                            let spacing = gap * (count as i32 - 1);
                            let height = (((width - spacing) as f64 / ratios) as i32)
                                .min(max_h)
                                .min(px(320))
                                .max(1);
                            let mut x =
                                left + (width - spacing - (height as f64 * ratios) as i32) / 2;
                            for &(idx, start, ratio) in &group[..count] {
                                let width = (height as f64 * ratio) as i32;
                                out.boxes.push(Fragment {
                                    x,
                                    y: out.height,
                                    width,
                                    height,
                                    start,
                                    end: start,
                                    item: idx as u32,
                                });
                                x += width + gap;
                                gallery_end = idx + 1;
                            }
                            out.height += height + px(6);
                            line.first = out.boxes.len();
                            continue;
                        }
                    }
                    if !inline || line.x + w > right {
                        line.finish(&mut out, right);
                    }
                    if line.height == 0 {
                        line.x = left;
                        line.align = if inline { style.align } else { Align::Center };
                    }
                    if !inline {
                        out.height += px(6);
                    }
                    out.boxes.push(Fragment {
                        x: line.x,
                        y: out.height,
                        width: w,
                        height: h,
                        start: pos,
                        end: pos,
                        item: index as u32,
                    });
                    line.x += w;
                    line.height = line.height.max(h);
                    if !inline {
                        line.finish(&mut out, right);
                        out.height += px(6);
                    }
                    continue;
                }
                Item::Rule => {
                    out.boxes.push(Fragment {
                        x: left,
                        y: out.height,
                        width,
                        height: 1,
                        start: 0,
                        end: 0,
                        item: index as u32,
                    });
                    line.height = 1;
                    line.finish(&mut out, right);
                    continue;
                }
                Item::Span { start, end, style } => (start as usize, end as usize, style),
            };
            let h = px(s.font.px as i32 * 3 / 2 + 1);
            while i < end {
                if out.boxes.len() >= 49_152 {
                    out.limited = true;
                    break 'items;
                }
                let fresh = line.height == 0;
                if fresh {
                    line.x = left + px(22 * i32::from(s.indent)).min(width / 3);
                    line.align = s.align;
                    if !s.pre && self.text[i] == 32 {
                        i += 1;
                        continue;
                    }
                }
                if self.text[i] == 10 {
                    line.height = line.height.max(h);
                    line.finish(&mut out, right);
                    i += 1;
                    continue;
                }
                // Limit the work of a single measurement, even for megabyte-long words.
                let tail = &self.text[i..end.min(i + 512)];
                let stop = tail.iter().position(|c| *c == 10).unwrap_or(tail.len());
                let chunk = &tail[..cut(tail, stop)];
                let mut n = cut(chunk, m.fit(s.font, chunk, right - line.x).min(chunk.len()));
                let overflow = n < chunk.len();
                if overflow && !s.pre && chunk[n] != 32 {
                    if let Some(pos) = chunk[..n].iter().rposition(|c| *c == 32) {
                        n = pos + 1
                    } else if !fresh {
                        line.finish(&mut out, right);
                        continue;
                    }
                }
                if n == 0 {
                    if !fresh {
                        line.finish(&mut out, right);
                        continue;
                    }
                    n = if high(chunk[0]) { 2 } else { 1 };
                }
                let w = m.width(s.font, &chunk[..n]);
                out.boxes.push(Fragment {
                    x: line.x,
                    y: out.height,
                    width: w,
                    height: h,
                    start: i as u32,
                    end: (i + n) as u32,
                    item: index as u32,
                });
                line.x += w;
                line.height = line.height.max(h);
                i += n;
                if overflow {
                    line.finish(&mut out, right)
                }
            }
        }
        line.finish(&mut out, right);
        if yt {
            out.boxes.sort_by_key(|b| b.y);
            out.tallest = out.boxes.iter().map(|b| b.height).max().unwrap_or(1);
            out.height = out
                .boxes
                .iter()
                .map(|b| b.y + b.height)
                .max()
                .unwrap_or(0)
                .max(out.height);
        }
        out.height += px(56);
        out
    }
    // Resolve a mouse position to a character boundary, not a byte or half a surrogate.
    pub fn caret(&self, l: &Layout, x: i32, y: i32, m: &mut impl Metrics) -> u32 {
        if l.tallest > 0
            && let Some(b) = l
                .visible(y, y + 1)
                .min_by_key(|b| (b.x - x).max(x - b.x - b.width).max(0))
        {
            if x <= b.x {
                return b.start;
            }
            if x >= b.x + b.width {
                return b.end;
            }
            let Some(s) = self.style(b) else {
                return b.start;
            };
            let t = self.slice(b);
            return b.start + cut(t, m.fit(s.font, t, x - b.x).min(t.len())) as u32;
        }
        let index = l.boxes.partition_point(|b| b.y + b.height <= y);
        let Some(first) = l.boxes.get(index) else {
            return self.text.len() as u32;
        };
        let mut end = first.start;
        for b in l.boxes[index..].iter().take_while(|b| b.y == first.y) {
            let Some(style) = self.style(b) else { continue };
            if x <= b.x {
                return b.start;
            }
            if x < b.x + b.width {
                let text = self.slice(b);
                return b.start
                    + cut(text, m.fit(style.font, text, x - b.x).min(text.len())) as u32;
            }
            end = b.end;
        }
        end
    }
    pub fn style(&self, b: &Fragment) -> Option<Style> {
        match self.items[b.item as usize] {
            Item::Span { style, .. }
            | Item::Image { style, .. }
            | Item::Topic { style, .. }
            | Item::Search { style, .. } => Some(style),
            _ => None,
        }
    }
    pub fn slice(&self, b: &Fragment) -> &[u16] {
        &self.text[b.start as usize..b.end as usize]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Fixed;
    impl Metrics for Fixed {
        fn fit(&mut self, _: Font, t: &[u16], w: i32) -> usize {
            t.len().min(w.max(0) as usize / 10)
        }
        fn width(&mut self, _: Font, t: &[u16]) -> i32 {
            t.len() as i32 * 10
        }
    }
    #[test]
    fn gallery_links_and_hit_testing() {
        let doc = Document::html(
            "<a href='/a'><img width=300 height=180 src=a></a><div><a href='/b'><img width=200 height=150 src=b></a></div><p>caption</p>",
        );
        let l = doc.layout(1024, 720, 100, &mut Fixed);
        let second = &l.boxes[1];
        assert_eq!(second.y, l.boxes[0].y);
        assert_eq!(l.boxes[0].height, second.height);
        assert_eq!(
            doc.style(l.hit(second.x + 1, second.y + 1).unwrap())
                .unwrap()
                .link,
            2
        );
        assert!(l.boxes[2].y >= second.y + second.height);
        let small = doc.layout(350, 720, 100, &mut Fixed);
        assert!(small.boxes[1].y > small.boxes[0].y);
    }
    #[test]
    fn pick_surrogate() {
        let doc = Document::plain("x🌍y");
        let l = doc.layout(300, 720, 100, &mut Fixed);
        let b = &l.boxes[0];
        assert_eq!(doc.caret(&l, b.x + 20, b.y, &mut Fixed), 1);
        assert_eq!(doc.caret(&l, b.x + 30, b.y, &mut Fixed), 3);
    }
    #[test]
    fn wrap() {
        let doc = Document::html(
            "<p>one two three four</p><div id='b'><a href='/'>abcdefghijkl🌍🌍🌍</a></div>",
        );
        let l = doc.layout(146, 720, 100, &mut Fixed);
        assert_eq!(String::from_utf16_lossy(doc.slice(&l.boxes[0])), "one two ");
        assert!(
            l.boxes
                .iter()
                .all(|b| String::from_utf16(doc.slice(b)).is_ok() && b.width <= 90)
        );
        let b = l.hit(30, l.anchors[0]).unwrap();
        assert_eq!(doc.style(b).unwrap().link, 1);
        assert!(l.hit(0, 0).is_none());
    }
    fn web(markup: &str, css: &str, width: i32) -> (Document, Layout) {
        let doc = Document::web(
            markup,
            &[],
            &super::super::PageStyles {
                width,
                sheets: vec![css.into()],
                vector: false,
                cosmetic: None,
            },
        );
        let layout = doc.layout(width + 12, 720, 100, &mut Fixed);
        (doc, layout)
    }
    #[test]
    fn hidden_labels_and_nested_links() {
        for css in [
            "clip:rect(0,0,0,0);clip-path:none",
            "clip-path:polygon(0px 0px,0px 0px,0px 0px)",
            "overflow:hidden;height:1px",
        ] {
            let (d, l) = web(
                "<section><h2 class=aux><span>Последние избранные списки</span></h2><a href='/a'><span>Каталог</span><div>Издательство <b>Academia</b></div></a> — <a href='/b'>вторая ссылка</a></section>",
                &format!(".aux{{width:1px;{css}}}"),
                260,
            );
            let text = String::from_utf16_lossy(&d.text);
            assert!(!text.contains("Последние") && text.contains("Издательство Academia"));
            for (term, link) in [("Каталог", 1), ("Academia", 1), ("вторая", 2)] {
                let b = l
                    .boxes
                    .iter()
                    .find(|b| String::from_utf16_lossy(d.slice(b)).contains(term))
                    .unwrap();
                assert_eq!(
                    d.style(l.hit(b.x + 1, b.y + 1).unwrap()).unwrap().link,
                    link
                );
            }
        }
        let (d, _) = web(
            "<a href='/'>Visible</a>",
            "a{clip:rect(0,0,0,0);clip:auto;clip-path:inset(50%);clip-path:none}",
            320,
        );
        assert!(String::from_utf16_lossy(&d.text).contains("Visible"));
    }
    #[test]
    fn nested_flex_and_media_queries() {
        let markup = "<main><section><a href='/1'>left</a><div>below</div></section><section id=jump><a href='/2'>right</a></section></main>";
        let css = "main{display:flex;gap:20px} main > section{flex:1; padding:10px;border:1px solid #336699} @media(max-width:calc(40em - 1px)){main{display:block}}";
        let (d, l) = web(markup, css, 820);
        assert_eq!(l.panels.len(), 2);
        assert_eq!(l.panels[0].width, 400);
        assert_eq!(l.panels[1].x, 420);
        assert_eq!(l.anchors[0], l.boxes[0].y);
        assert_eq!(d.style(l.hit(435, 12).unwrap()).unwrap().link, 2);
        assert_eq!(l.visible(12, 13).count(), 2);
        let (_, l) = web(markup, css, 400);
        assert!(l.panels[1].y >= l.panels[0].height);
        assert_eq!(l.panels[1].x, 0);
    }
    #[test]
    fn grid_tracks_and_wrapping() {
        let markup = "<main><div>A</div><div>B</div><div>C</div><div>D</div></main>";
        let (_, l) = web(
            markup,
            "main{display:grid;gap:10px;grid-template-columns:100px minmax(0,2fr) 1fr}",
            720,
        );
        assert_eq!((l.boxes[1].x, l.boxes[2].x), (110, 520));
        assert!(l.boxes[3].y >= l.boxes[0].height + 10);
        let (d, l) = web(
            markup,
            "main{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:10px}",
            630,
        );
        assert_eq!(l.boxes[2].y, 0);
        let narrow = d.layout(320, 720, 100, &mut Fixed);
        assert!(narrow.boxes[1].y > 0);
    }
    #[test]
    fn positioned_items_leave_flow_and_keep_link_hits() {
        let (d, l) = web(
            "<main><div>A</div><a href='/b'>B</a><div>C</div></main>",
            "main{position:relative;width:300px;height:120px}a{position:absolute;right:10px;bottom:8px;width:60px;background:red}div{position:relative;left:8px;top:3px}",
            640,
        );
        let p = &l.panels[0];
        assert_eq!((p.x, p.y + p.height), (230, 112));
        assert_eq!(l.boxes[0].x, 8);
        assert_eq!(d.style(l.hit(p.x + 1, p.y + 1).unwrap()).unwrap().link, 1);
    }
    #[test]
    fn hit_follows_paint_order() {
        let (d, l) = web(
            "<main><div>Base</div><a href='/top'>Front</a></main>",
            "main{position:relative}a{position:absolute;inset:0 auto auto 0}",
            400,
        );
        assert_eq!(d.style(l.hit(1, 1).unwrap()).unwrap().link, 1);
    }
    #[test]
    fn repeated_track_spans_and_order() {
        let markup = "<main><div>A</div><div>B</div><div>C</div></main>";
        let (_, l) = web(
            markup,
            "main{display:grid;grid-template-columns:repeat(2, 70px 1fr);gap:10px}div:first-child{grid-column:span 2}",
            430,
        );
        assert_eq!(l.boxes[1].x, 220);
        assert_eq!(l.boxes[2].x, 300);
        let (d, l) = web(
            markup,
            "main{display:flex;justify-content:space-evenly;height:100px;align-items:flex-end}div{width:60px}div:first-child{order:2;align-self:center}",
            420,
        );
        assert_eq!(l.boxes[0].x, 300);
        assert_eq!(String::from_utf16_lossy(d.slice(&l.boxes[0])), "A");
        assert_eq!(l.boxes[1].x, 60);
        assert!(l.boxes[1].y > l.boxes[0].y);
    }
    #[test]
    fn column_reverse_and_gap() {
        let (d, l) = web(
            "<main><div>A</div><div>B</div></main>",
            "main{display:flex;flex-direction:column-reverse;gap:12px;align-items:center}div{width:80px}",
            400,
        );
        assert_eq!(l.boxes[0].x, 160);
        assert_eq!(String::from_utf16_lossy(d.slice(&l.boxes[0])), "B");
        assert!(l.boxes[1].y >= l.boxes[0].height + 12);
    }
    #[test]
    fn table_tracks_and_colspan() {
        let (_, l) = web(
            "<table><tr><td>A</td><td>long</td></tr><tr><td>label</td><td>Z</td></tr><tr><td colspan=2>both</td></tr></table>",
            "td{background:#eee}",
            640,
        );
        assert_eq!(l.panels[1].x, l.panels[3].x);
        assert_eq!(l.panels[4].width, 640);
        assert!(l.panels[4].y > l.panels[3].y);
    }
    #[test]
    fn float_returns_space_after_image() {
        let (d, l) = web(
            "<main><img width=100 height=50 src='x'>one two three four five six seven eight nine ten eleven twelve thirteen fourteen</main>",
            "img{float:right}",
            300,
        );
        let pic = l.hit(210, 1).unwrap();
        assert!(matches!(d.items[pic.item as usize], Item::Image { .. }));
        assert!(l.boxes.iter().any(|f| f.y >= 50 && f.width > 190));
        assert!(
            l.boxes
                .iter()
                .filter(|f| f.y < 50 && f.x < 200)
                .all(|f| f.width <= 186)
        );
    }
    #[test]
    fn static_inline_svg_not_html() {
        let (d, l) = web(
            "<svg width='36' height='18' viewBox='0 0 36 18'><title>icon</title><circle cx='8' cy='8' r='6'/></svg><title>page</title><a href='/'>text</a>",
            "",
            500,
        );
        assert_eq!(d.title, "page");
        assert_eq!(l.boxes[0].width, 36);
        assert!(d.pictures[0].src.is_empty());
        assert!(
            super::super::svg::draw(d.pictures[0].encoded.as_ref().unwrap(), 36, 0xffffff)
                .is_some()
        );
        assert_eq!(d.style(&l.boxes[1]).unwrap().link, 1);
    }
    #[test]
    fn cap_deep_layout() {
        let (_, l) = web(
            &format!("{}tail", "<div>".repeat(120)),
            "div{display:flex}",
            500,
        );
        assert!(l.limited);
    }

    #[test]
    fn child_selectors_follow_parent_and_cascade() {
        let (doc, l) = web(
            "<main><div><a href='/'>one</a></div><div>two</div><div>three</div></main>",
            "main > div:first-child a:link {color:#123456} main > div:nth-child(even){background:#abc}",
            600,
        );
        assert_eq!(doc.style(&l.boxes[0]).unwrap().fg, 0x123456);
        assert_eq!(l.panels.len(), 1);
        assert_eq!(l.panels[0].fill, Some(0xaabbcc));
        assert_eq!(l.panels[0].y, l.boxes[1].y);
    }
}
