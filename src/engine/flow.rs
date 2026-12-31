//! Reflow of the compact block tree. No cloning subtrees or retaining CSS/HTML.
use super::{
    Align, Document, Item, Style,
    css::{AUTO, Flow, Geometry, PERCENT, VH},
    layout::{Fragment, Layout, Metrics, cut, high},
};

pub struct Panel {
    pub wallpaper: u16,
    pub position: [i16; 2],
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub fill: Option<u32>,
    pub ink: u32,
    pub edges: [i32; 4],
    pub radius: i32,
}
#[derive(Clone, Copy)]
struct Slot {
    x: i32,
    w: i32,
}
impl Slot {
    fn inset(self, l: i32, r: i32) -> Self {
        let l = l.min(self.w / 2);
        Self {
            x: self.x + l,
            w: (self.w - l - r.min(self.w / 2)).max(1),
        }
    }
}
#[derive(Default)]
struct Floats {
    left: i32,
    right: i32,
    until: i32,
}
impl Floats {
    fn region(&self, s: Slot, y: i32) -> Slot {
        if y >= self.until {
            return s;
        }
        let x = s.x.max(self.left);
        let end = if self.right == 0 {
            s.x + s.w
        } else {
            (s.x + s.w).min(self.right)
        };
        Slot {
            x,
            w: (end - x).max(1),
        }
    }
}
struct Builder<'a, M> {
    doc: &'a Document,
    m: &'a mut M,
    out: Layout,
    scale: i32,
    pos: Vec<i32>,
    height: i32,
    cell: Vec<i32>,
    containing: (Slot, i32, i32),
}
impl Document {
    pub(super) fn flow(
        &self,
        viewport: i32,
        height: i32,
        scale: i32,
        m: &mut impl Metrics,
    ) -> Layout {
        let mut b = Builder {
            doc: self,
            m,
            out: Layout::default(),
            scale: scale.clamp(20, 800),
            height: height.clamp(1, 32768),
            cell: vec![0; self.blocks.len()],
            containing: (
                Slot {
                    x: 0,
                    w: (viewport - 12).max(40),
                },
                0,
                height.clamp(1, 32768),
            ),
            pos: vec![-1; self.items.len() + 1],
        };
        let bottom = b.block(
            0,
            Slot {
                x: 0,
                w: (viewport - 12).max(40),
            },
            0,
            &mut Floats::default(),
            0,
        );
        let mut y = bottom;
        for value in b.pos.iter_mut().rev() {
            if *value < 0 { *value = y } else { y = *value }
        }
        b.out.anchors = self.anchors.iter().map(|(_, idx)| b.pos[*idx]).collect();
        b.out.height = b
            .out
            .boxes
            .iter()
            .map(|f| f.y + f.height)
            .max()
            .unwrap_or(0)
            .max(bottom)
            + b.px(24);
        b.out.boxes.sort_by_key(|f| (f.y, f.x));
        b.out.tallest = b.out.boxes.iter().map(|f| f.height).max().unwrap_or(1);
        b.out
    }
}
impl<M: Metrics> Builder<'_, M> {
    fn px(&self, n: i32) -> i32 {
        (n * self.scale + 50) / 100
    }
    fn dim(&self, n: i16, w: i32) -> i32 {
        if n < 0 {
            (-i64::from(n) * i64::from(w) / 10000) as i32
        } else {
            self.px(n.into())
        }
    }
    fn margin(&self, n: u16, w: i32) -> i32 {
        if n == AUTO {
            0
        } else if n >= PERCENT {
            (i64::from(n - PERCENT) * i64::from(w) / 10000) as i32
        } else if n >= VH {
            i32::from(n - VH) * self.height / 10000
        } else {
            self.px(n.into())
        }
    }
    fn frame(&self, g: Geometry, w: i32) -> [i32; 4] {
        std::array::from_fn(|i| self.margin(g.pad[i], w) + self.px(i32::from(g.border[i])))
    }
    fn intrinsic(&mut self, i: usize, limit: i32) -> i32 {
        let block = &self.doc.blocks[i];
        let g = block.geo;
        if g.width != 0 {
            return self.dim(g.width, limit).min(limit);
        }
        let f = self.frame(g, limit);
        if g.flow == Flow::Row && block.next > i + 1 {
            let mut width = f[1] + f[3];
            let mut child = i + 1;
            for _ in 0..32 {
                if child >= block.next {
                    break;
                }
                let node = &self.doc.blocks[child];
                if node.end > node.start {
                    let [_, r, _, l] = self.frame(node.geo, limit);
                    if child > i + 1 {
                        width += self.px(g.gap.into())
                    }
                    width += l + r + self.px(2);
                    for item in self.doc.items[node.start..node.end].iter().take(12) {
                        match *item {
                            Item::Span { start, end, style } => {
                                width += self.m.width(
                                    style.font,
                                    &self.doc.text[start as usize..end.min(start + 128) as usize],
                                )
                            }
                            Item::Image { id, .. } => {
                                width += self.px(i32::from(self.doc.pictures[id as usize].width))
                            }
                            _ => break,
                        }
                        if width >= limit {
                            return limit;
                        }
                    }
                }
                child = node.next;
            }
            return width.min(limit);
        }
        let mut row = 0;
        let mut longest = 0;
        for item in self.doc.items[block.start..block.end].iter().take(48) {
            match *item {
                Item::Span { start, end, style } => {
                    row += self.m.width(
                        style.font,
                        &self.doc.text[start as usize..end.min(start + 128) as usize],
                    )
                }
                Item::Image { id, .. } => {
                    row += self.px(i32::from(self.doc.pictures[id as usize].width))
                }
                Item::Search { .. } => row += self.px(440),
                _ => {
                    longest = longest.max(row);
                    row = 0
                }
            }
            if row >= limit || longest >= limit {
                return limit;
            }
        }
        (row.max(longest) + f[1] + f[3] + self.px(2)).min(limit)
    }
    // Bound the width pass to direct rows. Colspans consume the same tracks
    // as the equivalent sequence of ordinary cells in another row.
    fn table(&mut self, parent: usize, available: i32) {
        let mut widths = [0; 32];
        let mut count = 0;
        let end = self.doc.blocks[parent].next;
        let mut row = parent + 1;
        while row < end {
            let r = &self.doc.blocks[row];
            if r.geo.flow == Flow::Table {
                let mut col = 0;
                let mut id = row + 1;
                while id < r.next && col < 32 {
                    let block = &self.doc.blocks[id];
                    let span = usize::from(block.geo.span.max(1)).min(32 - col);
                    if span == 1 {
                        let natural = self.intrinsic(id, available).max(self.px(8));
                        widths[col] = widths[col].max(natural);
                    }
                    col += span;
                    id = block.next;
                }
                count = count.max(col);
            }
            row = r.next;
        }
        if count == 0 {
            return;
        }
        let widths = &mut widths[..count];
        let total = widths.iter().sum::<i32>();
        if total > available {
            let small = self.px(60).min(available / count as i32);
            let reserved = widths.iter().map(|&w| w.min(small)).sum::<i32>();
            for w in widths.iter_mut() {
                if *w > small {
                    *w = small
                        + ((i64::from(*w - small) * i64::from(available - reserved))
                            / i64::from(total - reserved)) as i32;
                }
            }
        } else if let Some(w) = widths.iter_mut().max() {
            *w += available - total
        }
        row = parent + 1;
        while row < end {
            let r = &self.doc.blocks[row];
            if r.geo.flow == Flow::Table {
                let mut col = 0;
                let mut id = row + 1;
                while id < r.next && col < count {
                    let block = &self.doc.blocks[id];
                    let span = usize::from(block.geo.span.max(1)).min(count - col);
                    self.cell[id] = widths[col..col + span].iter().sum::<i32>().max(1);
                    col += span;
                    id = block.next;
                }
            }
            row = r.next;
        }
    }
    fn offset(&self, code: i16, base: i32) -> Option<i32> {
        let n = i32::from(code).abs();
        if n == 0 {
            return None;
        }
        let amount = if n >= 10000 {
            (i64::from(n - 10000) * i64::from(base) / 10000) as i32
        } else {
            self.px(n - 1)
        };
        Some(i32::from(code.signum()) * amount)
    }
    fn absolute(&mut self, id: usize, static_y: i32, depth: u8) {
        let (parent, y, h) = self.containing;
        let g = self.doc.blocks[id].geo;
        let [top, right, bottom, left] = g.inset;
        let l = self.offset(left, parent.w);
        let r = self.offset(right, parent.w);
        let t = self.offset(top, h);
        let b = self.offset(bottom, h);
        let w = if g.width != 0 {
            self.dim(g.width, parent.w)
        } else if let (Some(l), Some(r)) = (l, r) {
            parent.w - l - r
        } else {
            self.intrinsic(id, parent.w)
        }
        .clamp(1, parent.w);
        let x = parent.x + l.unwrap_or_else(|| r.map_or(0, |r| parent.w - w - r));
        let start = t.map_or(if b.is_some() { y } else { static_y }, |t| y + t);
        let first = self.out.boxes.len();
        let panel = self.out.panels.len();
        self.cell[id] = w;
        let end = self.block(id, Slot { x, w }, start, &mut Floats::default(), depth);
        if t.is_none()
            && let Some(b) = b
        {
            let dy = y + h - b - end;
            for f in &mut self.out.boxes[first..] {
                f.y += dy;
                self.pos[f.item as usize] = f.y
            }
            for p in &mut self.out.panels[panel..] {
                p.y += dy
            }
        }
    }
    // Each block is visited once. Children of a flex/grid row get independent float contexts.
    fn block(&mut self, i: usize, outer: Slot, y: i32, floats: &mut Floats, depth: u8) -> i32 {
        if y > 100_000_000 || depth >= 60 || self.out.boxes.len() >= 49152 {
            self.out.limited = true;
            return y;
        }
        let b = &self.doc.blocks[i];
        let g = b.geo;
        let [mt, mr, mb, ml] = g.margin.map(|n| self.margin(n, outer.w));
        let y = if g.clear { y.max(floats.until) } else { y } + mt;
        let mut area = outer.inset(ml, mr);
        let (dx, dy) = if g.positioned == 1 {
            let [t, r, b, l] = g.inset;
            (
                self.offset(l, outer.w)
                    .unwrap_or_else(|| -self.offset(r, outer.w).unwrap_or(0)),
                self.offset(t, self.containing.2)
                    .unwrap_or_else(|| -self.offset(b, self.containing.2).unwrap_or(0)),
            )
        } else {
            (0, 0)
        };
        area.x += dx;
        let y = y + dy;
        for n in [
            if self.cell[i] > 0 && (g.width < 0 || g.grow > 0) {
                0
            } else {
                g.width
            },
            g.max,
        ] {
            if n != 0 {
                let w = self.dim(n, outer.w).clamp(1, area.w);
                if g.margin[3] == AUTO {
                    area.x += (area.w - w) / if g.margin[1] == AUTO { 2 } else { 1 }
                }
                area.w = w
            }
        }
        let [t, r, bt, l] = self.frame(g, outer.w);
        let inner = area.inset(l, r);
        if b.next > i + 1 && g.flow == Flow::Stack {
            self.table(i, inner.w)
        }
        let panel = self.out.panels.len();
        let decorated = g.wallpaper != 0 || g.fill.is_some() || g.border != [0; 4];
        if decorated {
            self.out.panels.push(Panel {
                wallpaper: g.wallpaper,
                position: g.position,
                x: area.x,
                y,
                width: area.w,
                height: 0,
                fill: g.fill,
                ink: g.stroke,
                edges: g.border.map(|v| self.px(v.into())),
                radius: self.px(g.radius.into()),
            })
        }
        let saved = self.containing;
        if g.positioned != 0 {
            self.containing = (area, y, self.margin(g.min_height, outer.w));
        }
        let mut absolute = Vec::new();
        let mut bottom = y + t;
        let mut cursor = b.start;
        let mut child = i + 1;
        while child < b.next {
            let node = &self.doc.blocks[child];

            bottom = self.inline(cursor, node.start, inner, bottom, floats);
            if node.geo.positioned == 2 {
                absolute.push((child, bottom));
                cursor = node.end;
                child = node.next;
                continue;
            }
            let adjacent_floats =
                g.flow == Flow::Stack && node.geo.float != 0 && node.next < b.next && {
                    let next = self.doc.blocks[node.next].geo;
                    next.float != 0
                        && ((next.width < 0 && node.geo.width < 0) || next.float != node.geo.float)
                };
            if g.flow != Flow::Stack || adjacent_floats {
                let g = if adjacent_floats {
                    Geometry {
                        flow: Flow::Row,
                        wrap: true,
                        justify: if self.doc.blocks[node.next].geo.float != node.geo.float {
                            3
                        } else {
                            0
                        },
                        ..Default::default()
                    }
                } else {
                    g
                };
                let mut children = Vec::new();
                while child < b.next {
                    let n = &self.doc.blocks[child];
                    if adjacent_floats && n.geo.float == 0 {
                        break;
                    }
                    if !children.is_empty()
                        && self.doc.items[cursor..n.start]
                            .iter()
                            .any(|it| !matches!(it, Item::Break(_)))
                    {
                        break;
                    }
                    if n.geo.positioned == 2 {
                        absolute.push((child, bottom));
                    } else if n.start < n.end || n.geo.min_height > 0 || g.flow == Flow::Table {
                        children.push(child)
                    }
                    cursor = n.end;
                    child = n.next;
                }
                if !children.is_empty() {
                    bottom = self.rows(
                        g,
                        &mut children,
                        floats.region(inner, bottom),
                        bottom,
                        depth + 1,
                    )
                }
                continue;
            }
            let f = node.geo.float;
            if f != 0 && inner.w >= self.px(220) {
                bottom = bottom.max(floats.until);
                let w = self.intrinsic(child, inner.w).clamp(1, inner.w * 3 / 5);
                let x = if f < 0 {
                    inner.x
                } else {
                    inner.x + inner.w - w
                };
                self.cell[child] = w;
                let end = self.block(
                    child,
                    Slot { x, w },
                    bottom,
                    &mut Floats::default(),
                    depth + 1,
                );
                *floats = Floats {
                    left: if f < 0 { x + w + self.px(14) } else { 0 },
                    right: if f > 0 { x - self.px(14) } else { 0 },
                    until: end,
                };
            } else {
                bottom = self.block(child, inner, bottom, floats, depth + 1);
            }
            cursor = node.end;
            child = node.next;
        }
        bottom = self.inline(cursor, b.end, inner, bottom, floats);
        if depth == 0 || decorated || g.flow != Flow::Stack {
            bottom = bottom.max(floats.until)
        }
        bottom = (bottom + bt).max(y + self.margin(g.min_height, outer.w));
        if decorated {
            self.out.panels[panel].height = bottom - y
        }
        if g.positioned != 0 {
            self.containing.2 = bottom - y;
        }
        for (id, static_y) in absolute {
            self.absolute(id, static_y, depth + 1)
        }
        self.containing = saved;
        bottom + mb - dy
    }
    fn rows(
        &mut self,
        g: Geometry,
        children: &mut [usize],
        area: Slot,
        mut top: i32,
        depth: u8,
    ) -> i32 {
        if children
            .iter()
            .any(|&id| self.doc.blocks[id].geo.order != 0)
        {
            children.sort_by_key(|&id| self.doc.blocks[id].geo.order)
        }
        if g.reverse {
            children.reverse()
        }
        if g.flow == Flow::Row && g.column {
            for (index, &id) in children.iter().enumerate() {
                if index > 0 {
                    top += self.px(g.row_gap.into())
                }
                let child = self.doc.blocks[id].geo;
                let align = if child.align_self != 0 {
                    child.align_self
                } else {
                    g.align
                };
                let w = if matches!(align, 1..=3) {
                    self.intrinsic(id, area.w).clamp(1, area.w)
                } else {
                    area.w
                };
                let x = area.x
                    + match align {
                        1 => (area.w - w) / 2,
                        2 => area.w - w,
                        _ => 0,
                    };
                self.cell[id] = w;
                top = self.block(id, Slot { x, w }, top, &mut Floats::default(), depth);
            }
            return top;
        }
        let gap = self.px(g.gap.into()).min(area.w / 3);
        let mut cols = children.len().min(32);
        if g.flow == Flow::Grid {
            cols = if g.columns > 0 {
                usize::from(g.columns)
            } else {
                let min = self.px(if g.auto_min == 0 {
                    260
                } else {
                    i32::from(g.auto_min)
                });
                ((area.w + gap) / (min + gap).max(1)).clamp(1, 12) as usize
            }
        }
        if g.flow == Flow::Grid && g.fit_tracks {
            cols = cols.min(
                children
                    .iter()
                    .map(|&id| usize::from(self.doc.blocks[id].geo.grid_span.max(1)))
                    .sum::<usize>()
                    .max(1),
            )
        }
        let mut start = 0;
        while start < children.len() {
            let mut n = 0;
            let mut used = 0;
            let mut grow = 0;
            let mut widths = [0i32; 32];
            let mut weights = [0i32; 32];
            let mut spans = [1usize; 32];
            let mut occupied = 0;
            for &id in children[start..].iter().take(cols) {
                let item = self.doc.blocks[id].geo;
                if g.flow == Flow::Grid {
                    let span = usize::from(item.grid_span.max(1)).min(cols);
                    if occupied + span > cols {
                        break;
                    }
                    spans[n] = span;
                    occupied += span;
                }
                let k = if g.flow == Flow::Grid {
                    1
                } else {
                    i32::from(item.grow)
                };
                let base = if g.flow == Flow::Table && self.cell[id] > 0 {
                    self.cell[id]
                } else if g.flow == Flow::Grid {
                    0
                } else if k != 0 && !item.auto_basis {
                    if g.wrap { self.px(240).min(area.w) } else { 0 }
                } else {
                    self.intrinsic(id, area.w)
                };
                let next = used + base + if n > 0 { gap } else { 0 };
                if n > 0 && g.wrap && next > area.w {
                    break;
                }
                used = next;
                weights[n] = k;
                grow += k;
                widths[n] = base;
                n += 1;
            }
            let mut spacing = gap.min(area.w / n.max(occupied) as i32);
            let mut x = area.x;
            let free = (area.w - used).max(0);
            if g.flow == Flow::Grid {
                let room = (area.w - spacing * (cols as i32 - 1)).max(cols as i32);
                let mut fixed = 0;
                let mut fraction = 0;
                for j in 0..cols {
                    let track = g.tracks.get(j).copied().unwrap_or(0);
                    if track == 0 || track > 4096 {
                        weights[j] = if track == 0 {
                            100
                        } else {
                            i32::from(track) - 4096
                        };
                        fraction += weights[j];
                    } else {
                        weights[j] = 0;
                        widths[j] = self.dim(track, area.w);
                        fixed += widths[j];
                    }
                }
                for j in 0..cols {
                    if fixed > room || (fixed == room && fraction > 0) {
                        widths[j] = (room / cols as i32).max(1)
                    } else if weights[j] > 0 {
                        widths[j] = ((i64::from(room - fixed) * i64::from(weights[j])
                            / i64::from(fraction)) as i32)
                            .max(1)
                    }
                }
                let mut col = 0;
                for j in 0..n {
                    let end = col + spans[j];
                    widths[j] =
                        widths[col..end].iter().sum::<i32>() + (spans[j] as i32 - 1) * spacing;
                    col = end;
                }
            } else if used > area.w {
                let room = (area.w - spacing * (n as i32 - 1)).max(n as i32);
                let deficit = (widths[..n].iter().sum::<i32>() - room).max(0);
                let weight = |j: usize, w: i32| {
                    i64::from(w)
                        * i64::from(
                            self.doc.blocks[children[start + j]]
                                .geo
                                .shrink
                                .unwrap_or(100),
                        )
                };
                let total = (0..n).map(|j| weight(j, widths[j])).sum::<i64>().max(1);
                for (j, w) in widths[..n].iter_mut().enumerate() {
                    *w = (*w - (i64::from(deficit) * weight(j, *w) / total) as i32).max(1)
                }
            } else if grow > 0 {
                for j in 0..n {
                    widths[j] += (free as i64 * weights[j] as i64 / grow as i64) as i32
                }
            } else if g.flow == Flow::Table {
                if let Some(w) = widths[..n].iter_mut().max() {
                    *w += free
                }
            } else {
                match g.justify {
                    1 => x += free / 2,
                    2 => x += free,
                    3 if n > 1 => spacing += free / (n as i32 - 1),
                    4 => {
                        let space = free / n as i32;
                        x += space / 2;
                        spacing += space
                    }
                    5 => {
                        let space = free / (n as i32 + 1);
                        x += space;
                        spacing += space
                    }
                    _ => {}
                }
            }
            let mut bottom = top;
            let mut ranges = Vec::new();
            for (&id, &w) in children[start..start + n].iter().zip(&widths) {
                if self.doc.blocks[id].geo.float > 0
                    && id == children[start + n - 1]
                    && g.flow == Flow::Row
                {
                    x = x.max(area.x + area.w - w);
                }
                let first = self.out.boxes.len();
                let p = self.out.panels.len();
                let mut floats = Floats::default();
                if g.flow == Flow::Row {
                    self.cell[id] = w.max(1)
                }
                let h = self
                    .block(id, Slot { x, w: w.max(1) }, top, &mut floats, depth)
                    .max(floats.until);
                let own = self.doc.blocks[id].geo.align_self;
                let align = if own != 0 { own } else { g.align };
                if matches!(align, 1 | 2) {
                    ranges.push((
                        first..self.out.boxes.len(),
                        p..self.out.panels.len(),
                        h,
                        align,
                    ))
                }
                bottom = bottom.max(h);
                x += w + spacing;
            }
            if start == 0 && n == children.len() {
                bottom = bottom.max(
                    top + (self.margin(g.min_height, area.w)
                        - self.margin(g.pad[0], area.w)
                        - self.margin(g.pad[2], area.w))
                    .max(0),
                )
            }
            for (text, panels, h, align) in ranges {
                let dy = (bottom - h) / if align == 1 { 2 } else { 1 };
                for f in &mut self.out.boxes[text] {
                    f.y += dy;
                    self.pos[f.item as usize] = f.y
                }
                for p in &mut self.out.panels[panels] {
                    p.y += dy
                }
            }
            start += n;
            top = bottom;
            if start < children.len() {
                top += self.px(g.row_gap.into())
            }
        }
        top
    }
    fn finish(&mut self, line: &mut Line, area: Slot, floats: &Floats) {
        let shift = match line.align {
            Align::Left => 0,
            Align::Center => (line.slot.w - line.used) / 2,
            Align::Right => line.slot.w - line.used,
        }
        .max(0);
        for f in &mut self.out.boxes[line.first..] {
            f.x += shift;
            f.height = line.h
        }
        *line = Line::new(self.out.boxes.len(), line.y + line.h, area, floats);
    }
    fn inline(&mut self, start: usize, end: usize, area: Slot, y: i32, floats: &Floats) -> i32 {
        if start >= end {
            return y;
        }
        let mut line = Line::new(self.out.boxes.len(), y, area, floats);
        for id in start..end {
            if self.out.boxes.len() >= 49152 {
                self.out.limited = true;
                break;
            }
            let item = self.doc.items[id];
            match item {
                Item::Break(_) => self.finish(&mut line, area, floats),
                Item::Image {
                    id: pic,
                    pos,
                    style,
                } => {
                    let (w, h) = self.doc.pictures[pic as usize].size(line.slot.w, self.scale);
                    if line.used + w > line.slot.w {
                        self.finish(&mut line, area, floats)
                    }
                    self.push(&mut line, id, style, pos..pos, (w, h));
                }
                Item::Rule | Item::Search { .. } => {
                    self.finish(&mut line, area, floats);
                    let (pos, h) = if let Item::Search { pos, .. } = item {
                        (
                            pos,
                            self.px(self
                                .doc
                                .filters
                                .as_ref()
                                .map_or(34, |f| if f.next.is_some() { 142 } else { 94 })),
                        )
                    } else {
                        (0, 1)
                    };
                    let w = line.slot.w;
                    self.push(&mut line, id, Style::default(), pos..pos, (w, h));
                    self.finish(&mut line, area, floats);
                }
                Item::Topic { .. } => (),
                Item::Span {
                    start,
                    end,
                    style: s,
                } => {
                    let h = self
                        .px((i32::from(s.font.px) * i32::from(s.line) + 50) / 100)
                        .max(1);
                    let mut i = start as usize;
                    while i < end as usize {
                        if self.out.boxes.len() >= 49152 {
                            self.out.limited = true;
                            break;
                        }
                        let fresh = line.used == 0;
                        if fresh && !s.pre && self.doc.text[i] == 32 {
                            i += 1;
                            continue;
                        }
                        if self.doc.text[i] == 10 {
                            line.h = line.h.max(h);
                            self.finish(&mut line, area, floats);
                            i += 1;
                            continue;
                        }
                        let text = &self.doc.text[i..(end as usize).min(i + 512)];
                        let stop = text.iter().position(|c| *c == 10).unwrap_or(text.len());
                        let chunk = &text[..cut(text, stop)];
                        if chunk.is_empty() {
                            break;
                        }
                        let fit = self.m.fit(s.font, chunk, (line.slot.w - line.used).max(0));
                        let mut n = cut(chunk, fit.min(chunk.len()));
                        let wrap = n < chunk.len();
                        if wrap && !s.pre && chunk[n] != 32 {
                            if let Some(j) = chunk[..n].iter().rposition(|c| *c == 32) {
                                n = j + 1
                            } else if !fresh {
                                self.finish(&mut line, area, floats);
                                continue;
                            }
                        }
                        if n == 0 {
                            if !fresh {
                                self.finish(&mut line, area, floats);
                                continue;
                            }
                            n = if high(chunk[0]) { 2 } else { 1 }
                        }
                        let w = self.m.width(s.font, &chunk[..n]);
                        self.push(&mut line, id, s, i as u32..(i + n) as u32, (w, h));
                        i += n;
                        if wrap {
                            self.finish(&mut line, area, floats)
                        }
                    }
                }
            }
        }
        self.finish(&mut line, area, floats);
        line.y
    }
    fn push(
        &mut self,
        line: &mut Line,
        id: usize,
        s: Style,
        range: std::ops::Range<u32>,
        (w, h): (i32, i32),
    ) {
        if line.used == 0 {
            line.align = s.align
        }
        if self.pos[id] < 0 {
            self.pos[id] = line.y
        }
        self.out.boxes.push(Fragment {
            x: line.slot.x + line.used,
            y: line.y,
            width: w,
            height: h,
            item: id as u32,
            start: range.start,
            end: range.end,
        });
        line.used += w;
        line.h = line.h.max(h);
    }
}
struct Line {
    first: usize,
    slot: Slot,
    y: i32,
    used: i32,
    h: i32,
    align: Align,
}
impl Line {
    fn new(first: usize, y: i32, area: Slot, floats: &Floats) -> Self {
        Self {
            first,
            slot: floats.region(area, y),
            y,
            used: 0,
            h: 0,
            align: Align::Left,
        }
    }
}
