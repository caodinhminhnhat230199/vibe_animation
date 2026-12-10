//! SVG import paints (Call 13): fill and stroke (with dash), solid colors and gradients
//! mapped into shape-local space. Focal points and spread methods are ignored.

use crate::command::NewObject;
use crate::svg::{Import, MAX_DASHES, num, obj};
use crate::svg_bake::{Baked, finite, map, scale};
use serde_json::{Map, Value as Json, json};
use usvg::{
    Color, Fill, FillRule, LineCap, LineJoin, Paint, PaintOrder, Path, Stop, Stroke, Transform,
};

impl Import {
    /// Fill then Stroke, or the reverse for `paint-order: stroke`.
    pub(crate) fn paints(&mut self, p: &Path, b: &Baked) -> Vec<NewObject> {
        let fill_first = p.paint_order() == PaintOrder::FillAndStroke;
        let mut out = Vec::new();
        for fill in [fill_first, !fill_first] {
            let o = match fill {
                true => p.fill().map(|f| self.fill(f, b)),
                false => p.stroke().map(|s| self.stroke(s, b)),
            };
            out.extend(o);
        }
        out
    }

    fn fill(&mut self, f: &Fill, b: &Baked) -> NewObject {
        let id = self.id();
        let mut props = Map::new();
        if f.rule() == FillRule::EvenOdd {
            props.insert("fillRule".into(), json!("evenodd"));
        }
        let paint = self.paint(f.paint(), f.opacity().get(), b);
        obj("Fill", id, props, paint.into_iter().collect())
    }

    /// Widths and dash lengths scale with the baked transform.
    fn stroke(&mut self, s: &Stroke, b: &Baked) -> NewObject {
        let id = self.id();
        let k = scale(b.ts);
        let mut props = Map::new();
        props.insert("thickness".into(), num(f64::from(s.width().get()) * k));
        let cap = match s.linecap() {
            LineCap::Butt => None,
            LineCap::Round => Some("round"),
            LineCap::Square => Some("square"),
        };
        let join = match s.linejoin() {
            LineJoin::Miter | LineJoin::MiterClip => None,
            LineJoin::Round => Some("round"),
            LineJoin::Bevel => Some("bevel"),
        };
        props.extend(cap.map(|c| ("cap".to_owned(), json!(c))));
        props.extend(join.map(|j| ("join".to_owned(), json!(j))));
        let miter = s.miterlimit().get();
        if miter != 4.0 {
            props.insert("miterLimit".into(), num(f64::from(miter)));
        }
        let mut children: Vec<NewObject> = self
            .paint(s.paint(), s.opacity().get(), b)
            .into_iter()
            .collect();
        let dashes = s.dasharray().unwrap_or_default();
        if dashes.len() > MAX_DASHES {
            self.skip("dash");
        } else if !dashes.is_empty() && self.fits(dashes.len() + 1) {
            let dash_id = self.id();
            let mut dash = Map::new();
            if s.dashoffset() != 0.0 {
                dash.insert("offset".into(), num(f64::from(s.dashoffset()) * k));
            }
            let segs = dashes
                .iter()
                .map(|&len| {
                    let mut p = Map::new();
                    p.insert("length".into(), num(f64::from(len) * k));
                    obj("DashSegment", self.id(), p, Vec::new())
                })
                .collect();
            children.push(obj("Dash", dash_id, dash, segs));
        }
        obj("Stroke", id, props, children)
    }

    /// `None` for a pattern (counted as skipped). Gradient points go through the baked
    /// transform and the gradient's own, then relative to the shape center.
    fn paint(&mut self, paint: &Paint, opacity: f32, b: &Baked) -> Option<NewObject> {
        // A point that does not fit f32 drops the paint silently, as `bake` drops paths.
        let local = |m: Transform, x: f32, y: f32| {
            let [px, py] = map(m, x, y);
            finite([px, py], b.center).then(|| (num(px - b.center[0]), num(py - b.center[1])))
        };
        let mut props = Map::new();
        let (kind, stops) = match paint {
            Paint::Color(c) => {
                let id = self.id();
                props.insert("color".into(), argb(*c, opacity));
                return Some(obj("SolidColor", id, props, Vec::new()));
            }
            Paint::LinearGradient(g) => {
                let m = b.ts.pre_concat(g.transform());
                let (sx, sy) = local(m, g.x1(), g.y1())?;
                let (ex, ey) = local(m, g.x2(), g.y2())?;
                props.extend([("startX", sx), ("startY", sy), ("endX", ex), ("endY", ey)].map(own));
                ("LinearGradient", g.stops())
            }
            Paint::RadialGradient(g) => {
                let m = b.ts.pre_concat(g.transform());
                let (cx, cy) = local(m, g.cx(), g.cy())?;
                let r = f64::from(g.r().get()) * scale(m);
                let r = finite([r, 0.0], [0.0, 0.0]).then(|| num(r))?;
                props.extend([("centerX", cx), ("centerY", cy), ("radius", r)].map(own));
                ("RadialGradient", g.stops())
            }
            Paint::Pattern(_) => {
                self.skip("pattern");
                return None;
            }
        };
        if !self.fits(stops.len() + 1) {
            return None;
        }
        let id = self.id();
        let stops = stops.iter().map(|s| self.stop(s, opacity)).collect();
        Some(obj(kind, id, props, stops))
    }

    fn stop(&mut self, s: &Stop, opacity: f32) -> NewObject {
        let mut props = Map::new();
        props.insert("position".into(), num(f64::from(s.offset().get())));
        props.insert("color".into(), argb(s.color(), s.opacity().get() * opacity));
        obj("GradientStop", self.id(), props, Vec::new())
    }
}

fn own((k, v): (&str, Json)) -> (String, Json) {
    (k.to_owned(), v)
}

/// `#AARRGGBB` with `opacity` (0–1) as alpha.
fn argb(c: Color, opacity: f32) -> Json {
    let a = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    json!(format!(
        "#{a:02X}{:02X}{:02X}{:02X}",
        c.red, c.green, c.blue
    ))
}
