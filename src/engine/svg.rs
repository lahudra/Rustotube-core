//! Static icon subset. Only accept simple geometry and solid fills; no URL
//! resolution, use trees, stylesheets, scripts, fonts, filters or animation.
use roxmltree::{Document, Node, ParsingOptions};
use svgtypes::{
    PathParser, PathSegment, SimplePathSegment as Segment, SimplifyingPathParser, ViewBox,
};
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Transform};

pub const LIMIT: usize = 96 * 1024;
fn length(node: Node, name: &str) -> Option<f32> {
    let v = node
        .attribute(name)?
        .trim()
        .trim_end_matches("px")
        .parse::<f32>()
        .ok()?;
    (v.abs() <= 32768.).then_some(v)
}
pub(crate) fn outline(d: &str, budget: &mut usize) -> Option<Path> {
    // Validate arc inputs before the simplifying iterator expands them to cubics.
    if d.contains(['a', 'A']) {
        for seg in PathParser::from(d) {
            use PathSegment::*;
            let (x, y) = match seg.ok()? {
                ClosePath { .. } => continue,
                HorizontalLineTo { x, .. } => (x, 0.),
                VerticalLineTo { y, .. } => (0., y),
                EllipticalArc {
                    rx,
                    ry,
                    x,
                    y,
                    x_axis_rotation,
                    ..
                } => {
                    if x_axis_rotation.abs() > 36000. || !x_axis_rotation.is_finite() {
                        return None;
                    }
                    if ![rx, ry].iter().all(|v| (0.001..=32768.).contains(&v.abs()))
                        || rx.abs().max(ry.abs()) > 1000. * rx.abs().min(ry.abs())
                    {
                        return None;
                    }
                    (x, y)
                }
                MoveTo { x, y, .. }
                | LineTo { x, y, .. }
                | CurveTo { x, y, .. }
                | SmoothCurveTo { x, y, .. }
                | Quadratic { x, y, .. }
                | SmoothQuadratic { x, y, .. } => (x, y),
            };
            if !(x.abs() <= 32768. && y.abs() <= 32768.) {
                return None;
            }
        }
    }
    let mut path = PathBuilder::new();
    for seg in SimplifyingPathParser::from(d) {
        *budget = budget.checked_sub(1)?;
        match seg.ok()? {
            Segment::MoveTo { x, y } => path.move_to(x as _, y as _),
            Segment::LineTo { x, y } => path.line_to(x as _, y as _),
            Segment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => path.cubic_to(x1 as _, y1 as _, x2 as _, y2 as _, x as _, y as _),
            Segment::Quadratic { x1, y1, x, y } => path.quad_to(x1 as _, y1 as _, x as _, y as _),
            Segment::ClosePath => path.close(),
        }
    }
    path.finish()
}
pub fn draw(bytes: &[u8], target: u32, bg: u32) -> Option<Pixmap> {
    if bytes.len() > LIMIT {
        return None;
    }
    let xml = std::str::from_utf8(bytes).ok()?;
    if xml.contains("<!DOCTYPE") {
        return None;
    }
    let doc = Document::parse_with_options(
        xml,
        ParsingOptions {
            nodes_limit: 512,
            ..Default::default()
        },
    )
    .ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }
    let view = if let Some(raw) = root.attribute("viewBox") {
        raw.parse::<ViewBox>().ok()?
    } else {
        ViewBox::new(
            0.,
            0.,
            length(root, "width")?.into(),
            length(root, "height")?.into(),
        )
    };
    if ![view.w, view.h].iter().all(|v| (0.1..=32768.).contains(v)) {
        return None;
    }
    let scale = (target.clamp(1, 640) as f64 / view.w).min(512. / view.h);
    let mut bitmap = Pixmap::new(
        (view.w * scale).round().max(1.) as u32,
        (view.h * scale).round().max(1.) as u32,
    )?;
    bitmap.fill(Color::from_rgba8(
        (bg >> 16) as u8,
        (bg >> 8) as u8,
        bg as u8,
        255,
    ));
    let base = Transform::from_row(
        scale as _,
        0.,
        0.,
        scale as _,
        (-view.x * scale) as _,
        (-view.y * scale) as _,
    );
    let mut budget = 4096usize;
    let mut painted = false;
    for node in doc.descendants().filter(Node::is_element) {
        let value = |name| length(node, name).unwrap_or(0.);
        let path = match node.tag_name().name() {
            "svg" if node == root => continue,
            "g" | "title" | "desc" => continue,
            "path" => outline(node.attribute("d")?, &mut budget)?,
            "rect" => PathBuilder::from_rect(Rect::from_xywh(
                value("x"),
                value("y"),
                value("width"),
                value("height"),
            )?),
            "circle" => PathBuilder::from_circle(value("cx"), value("cy"), value("r"))?,
            _ => return None,
        };
        let mut matrix = Transform::identity();
        let mut fill = None;
        for (depth, a) in node.ancestors().filter(Node::is_element).enumerate() {
            if depth >= 16 || a.attribute("style").is_some() {
                return None;
            }
            fill = fill.or_else(|| a.attribute("fill"));
            if let Some(t) = a.attribute("transform") {
                let v = t.parse::<svgtypes::Transform>().ok()?;
                matrix = matrix.post_concat(Transform::from_row(
                    v.a as _, v.b as _, v.c as _, v.d as _, v.e as _, v.f as _,
                ));
            }
        }
        let fill = match fill {
            Some("none") => continue,
            None | Some("currentColor") => "black",
            Some(v) => v,
        }
        .parse::<svgtypes::Color>()
        .ok()?;
        let mut paint = Paint::default();
        paint.set_color_rgba8(fill.red, fill.green, fill.blue, fill.alpha);
        let rule = if node.attribute("fill-rule") == Some("evenodd") {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        };
        let path = path.transform(matrix.post_concat(base))?;
        if path
            .points()
            .iter()
            .any(|p| !(p.x.abs() <= 8192. && p.y.abs() <= 8192.))
        {
            return None;
        }
        bitmap.fill_path(&path, &paint, rule, Transform::identity(), None);
        painted = true;
    }
    painted.then_some(bitmap)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_geometry() {
        let icon = draw(
            br#"<svg viewBox="0 0 12 6"><path d="M0 0H6V6H0Z" fill="red"/></svg>"#,
            24,
            0x0055aa,
        )
        .unwrap();
        assert_eq!((icon.width(), icon.height()), (24, 12));
        assert_eq!(&icon.data()[0..4], &[255, 0, 0, 255]);
        assert_eq!(&icon.data()[80..84], &[0, 85, 170, 255]);
    }
    #[test]
    fn rejects_active_and_oversize() {
        for content in [
            "<script/>",
            "<use href='file:///x'/>",
            "<image href='https://example.org'/>",
            "<path d='M0 0A1e80 3 0 0 1 5 2'/>",
        ] {
            assert!(
                draw(
                    format!("<svg viewBox='0 0 2 2'><circle r='1'/>{content}</svg>").as_bytes(),
                    32,
                    0
                )
                .is_none()
            );
        }
        assert!(draw(&vec![0; LIMIT + 1], 32, 0).is_none())
    }
}
