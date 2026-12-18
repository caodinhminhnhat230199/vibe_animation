//! Pure-Rust Figma REST/Plugin JSON importer mapping frames (with Auto Layout),
//! native shapes, vector paths, text, gradients, and v1.6 effects into one `Command::Create`.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use vbie_format::MAX_OBJECTS;

use crate::EditError;
use crate::command::{Command, NewObject};
use crate::svg::{num, obj};

pub const MAX_FIGMA_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FIGMA_NODES: usize = 4096;
pub const MAX_FIGMA_DEPTH: usize = 64;
const MAX_FIGMA_STOPS: usize = 256;
const MAX_FIGMA_VERTICES: usize = 4096;

/// Summary of what a Figma JSON import created and skipped.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FigmaImportReport {
    pub width: f32,
    pub height: f32,
    pub nodes: u32,
    pub effects: u32,
    pub layouts: u32,
    pub skipped: BTreeMap<&'static str, u32>,
}

/// Converts Figma JSON into one atomic `Command::Create` rooted at `parent` positioned at `at`.
pub fn figma_commands(
    input: &str,
    name: &str,
    first_id: u32,
    parent: u32,
    at: [f32; 2],
    default_font_id: Option<u32>,
) -> Result<(Vec<Command>, FigmaImportReport), EditError> {
    if input.len() > MAX_FIGMA_BYTES {
        return Err(EditError::BadFigma("Figma JSON exceeds 8 MiB".into()));
    }
    let root: Json = serde_json::from_str(input).map_err(|e| EditError::BadFigma(e.to_string()))?;
    let targets = extract_roots(&root)?;
    if targets.is_empty() {
        return Err(EditError::BadFigma(
            "no importable Figma nodes found".into(),
        ));
    }

    let (origin_x, origin_y, width, height) = root_bounds(&targets);
    let mut im = Importer {
        next: first_id,
        made: 0,
        figma_nodes: 0,
        default_font_id,
        report: FigmaImportReport {
            width: width as f32,
            height: height as f32,
            nodes: 0,
            effects: 0,
            layouts: 0,
            skipped: BTreeMap::new(),
        },
    };

    let root_id = im.alloc_id()?;
    let mut children = Vec::new();
    for node in &targets {
        if let Some(child) = im.node(node, origin_x, origin_y, 0, false)? {
            children.push(child);
        }
    }
    let mut props = Map::new();
    props.insert(
        "name".into(),
        json!(if name.is_empty() { "Figma" } else { name }),
    );
    for (k, v) in [("x", at[0]), ("y", at[1])] {
        if v.is_finite() && v != 0.0 {
            props.insert(k.into(), num(f64::from(v)));
        }
    }
    let mut group = obj("Group", root_id, props, children);
    group.parent_id = Some(parent);
    Ok((
        vec![Command::Create {
            object: group,
            index: None,
        }],
        im.report,
    ))
}

fn extract_roots(root: &Json) -> Result<Vec<&Json>, EditError> {
    if let Some(doc) = root.get("document") {
        let kids = doc.get("children").and_then(Json::as_array);
        if doc.get("type").and_then(Json::as_str) == Some("DOCUMENT") {
            let Some(pages) = kids else {
                return Ok(Vec::new());
            };
            if let Some(canvas) = pages
                .iter()
                .find(|p| p.get("type").and_then(Json::as_str) == Some("CANVAS"))
                .and_then(|p| p.get("children"))
                .and_then(Json::as_array)
            {
                return Ok(canvas.iter().collect());
            }
            return Ok(pages.iter().collect());
        }
        return Ok(vec![doc]);
    }
    if let Some(nodes) = root.get("nodes") {
        if let Some(map) = nodes.as_object() {
            return Ok(map
                .values()
                .filter_map(|v| v.get("document").or(Some(v)))
                .collect());
        }
        if let Some(arr) = nodes.as_array() {
            return Ok(arr.iter().collect());
        }
    }
    if root.get("type").and_then(Json::as_str).is_some() {
        return Ok(vec![root]);
    }
    if let Some(arr) = root.as_array() {
        return Ok(arr.iter().collect());
    }
    Err(EditError::BadFigma(
        "unrecognized Figma JSON structure".into(),
    ))
}

fn fnum(v: Option<&Json>, default: f64) -> f64 {
    v.and_then(Json::as_f64)
        .filter(|n| n.is_finite())
        .unwrap_or(default)
}

fn bbox(node: &Json) -> (f64, f64, f64, f64) {
    if let Some(b) = node.get("absoluteBoundingBox").and_then(Json::as_object) {
        return (
            fnum(b.get("x"), 0.0),
            fnum(b.get("y"), 0.0),
            fnum(b.get("width"), 0.0).max(0.0),
            fnum(b.get("height"), 0.0).max(0.0),
        );
    }
    let x = fnum(node.get("x"), 0.0);
    let y = fnum(node.get("y"), 0.0);
    let w = fnum(node.get("width"), 0.0).max(0.0);
    let h = fnum(node.get("height"), 0.0).max(0.0);
    (x, y, w, h)
}

fn root_bounds(nodes: &[&Json]) -> (f64, f64, f64, f64) {
    let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
    let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for n in nodes {
        let (x, y, w, h) = bbox(n);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    if !min_x.is_finite() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    (
        min_x,
        min_y,
        (max_x - min_x).max(0.0),
        (max_y - min_y).max(0.0),
    )
}

fn hex_color(c: &Json, opacity: f64) -> String {
    let ch = |k: &str, d: f64| -> u8 { (fnum(c.get(k), d).clamp(0.0, 1.0) * 255.0).round() as u8 };
    let a = (fnum(c.get("a"), 1.0) * opacity).clamp(0.0, 1.0);
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        (a * 255.0).round() as u8,
        ch("r", 0.0),
        ch("g", 0.0),
        ch("b", 0.0)
    )
}

fn is_visible(item: &Json) -> bool {
    item.get("visible").and_then(Json::as_bool).unwrap_or(true)
}

struct Importer {
    next: u32,
    made: usize,
    figma_nodes: usize,
    default_font_id: Option<u32>,
    report: FigmaImportReport,
}

impl Importer {
    fn alloc_id(&mut self) -> Result<u32, EditError> {
        self.made += 1;
        if self.made > MAX_OBJECTS {
            return Err(EditError::BadFigma("document object limit exceeded".into()));
        }
        let id = self.next;
        self.next = self.next.saturating_add(1);
        Ok(id)
    }

    fn skip(&mut self, key: &'static str) {
        *self.report.skipped.entry(key).or_insert(0) += 1;
    }

    fn common_props(&self, node: &Json, x: f64, y: f64) -> Map<String, Json> {
        let mut props = Map::new();
        if let Some(name) = node
            .get("name")
            .and_then(Json::as_str)
            .filter(|s| !s.is_empty())
        {
            props.insert("name".into(), json!(name));
        }
        if x != 0.0 {
            props.insert("x".into(), num(x));
        }
        if y != 0.0 {
            props.insert("y".into(), num(y));
        }
        let op = if is_visible(node) {
            fnum(node.get("opacity"), 1.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (op - 1.0).abs() > 1e-4 {
            props.insert("opacity".into(), num(op));
        }
        let rot = fnum(node.get("rotation"), 0.0);
        if rot.abs() > 1e-6 {
            props.insert("rotation".into(), num(rot));
        }
        props
    }

    fn node(
        &mut self,
        n: &Json,
        parent_ox: f64,
        parent_oy: f64,
        depth: usize,
        in_flex: bool,
    ) -> Result<Option<NewObject>, EditError> {
        if depth > MAX_FIGMA_DEPTH {
            return Err(EditError::BadFigma("Figma nesting depth exceeds 64".into()));
        }
        self.figma_nodes += 1;
        if self.figma_nodes > MAX_FIGMA_NODES {
            return Err(EditError::BadFigma("Figma node count exceeds 4096".into()));
        }
        let Some(kind) = n.get("type").and_then(Json::as_str) else {
            return Ok(None);
        };
        self.report.nodes += 1;
        let (ax, ay, w, h) = bbox(n);
        let (rx, ry) = (ax - parent_ox, ay - parent_oy);
        match kind {
            "FRAME" | "COMPONENT" | "INSTANCE" | "GROUP" | "SECTION" | "CANVAS" => {
                self.container(n, ax, ay, rx, ry, w, h, depth, in_flex)
            }
            "RECTANGLE" => self.rect_shape(n, rx, ry, w, h, in_flex).map(Some),
            "ELLIPSE" => self.ellipse_shape(n, rx, ry, w, h, in_flex).map(Some),
            "TEXT" => self.text_node(n, rx, ry, w, h, in_flex).map(Some),
            "VECTOR" | "LINE" | "REGULAR_POLYGON" | "STAR" | "BOOLEAN_OPERATION" => {
                self.vector_shape(n, kind, rx, ry, w, h, in_flex).map(Some)
            }
            _ => {
                self.skip("node");
                Ok(None)
            }
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn container(
        &mut self,
        n: &Json,
        ax: f64,
        ay: f64,
        rx: f64,
        ry: f64,
        w: f64,
        h: f64,
        depth: usize,
        in_flex: bool,
    ) -> Result<Option<NewObject>, EditError> {
        let layout_dir = match n.get("layoutMode").and_then(Json::as_str) {
            Some("HORIZONTAL") => Some("row"),
            Some("VERTICAL") => Some("column"),
            _ => None,
        };
        let is_flex = layout_dir.is_some();
        let mut bg_paints = self.paints(n, "fills", w, h, true)?;
        bg_paints.extend(self.paints(n, "strokes", w, h, false)?);
        let has_bg = !bg_paints.is_empty() && w > 0.0 && h > 0.0;

        let mut layout_children = Vec::new();
        if let Some(dir) = layout_dir {
            self.report.layouts += 1;
            let mut lp = Map::new();
            lp.insert("direction".into(), json!(dir));
            lp.insert("gap".into(), num(fnum(n.get("itemSpacing"), 0.0).max(0.0)));
            lp.insert(
                "padTop".into(),
                num(fnum(n.get("paddingTop"), 0.0).max(0.0)),
            );
            lp.insert(
                "padRight".into(),
                num(fnum(n.get("paddingRight"), 0.0).max(0.0)),
            );
            lp.insert(
                "padBottom".into(),
                num(fnum(n.get("paddingBottom"), 0.0).max(0.0)),
            );
            lp.insert(
                "padLeft".into(),
                num(fnum(n.get("paddingLeft"), 0.0).max(0.0)),
            );
            let align = match n.get("counterAxisAlignItems").and_then(Json::as_str) {
                Some("CENTER") => "center",
                Some("MAX") => "end",
                Some("STRETCH") => "stretch",
                _ => "start",
            };
            let justify = match n.get("primaryAxisAlignItems").and_then(Json::as_str) {
                Some("CENTER") => "center",
                Some("MAX") => "end",
                Some("SPACE_BETWEEN") => "spaceBetween",
                _ => "start",
            };
            lp.insert("alignItems".into(), json!(align));
            lp.insert("justifyContent".into(), json!(justify));
            if n.get("layoutWrap").and_then(Json::as_str) == Some("WRAP") {
                lp.insert("layoutWrap".into(), json!(true));
            }
            layout_children.push(obj("LayoutContainer", self.alloc_id()?, lp, Vec::new()));
        }

        if let Some(arr) = n.get("children").and_then(Json::as_array) {
            for c in arr {
                if let Some(child) = self.node(c, ax, ay, depth + 1, is_flex)? {
                    layout_children.push(child);
                }
            }
        }

        let effects = self.effects(n)?;
        let sizing = self.layout_sizing(n, in_flex)?;
        let outer_props = self.common_props(n, rx, ry);
        if is_flex && has_bg {
            // Wrap background Rect outside the flex Group so it never shifts flex children.
            let mut bg_props = Map::new();
            bg_props.insert("name".into(), json!("Background"));
            bg_props.insert("x".into(), num(w / 2.0));
            bg_props.insert("y".into(), num(h / 2.0));
            let mut bg_children = vec![self.rect_geom(w, h, n)?];
            bg_children.extend(bg_paints);
            let bg = obj("Shape", self.alloc_id()?, bg_props, bg_children);
            let flex = obj("Group", self.alloc_id()?, Map::new(), layout_children);
            let mut outer_children = vec![bg, flex];
            outer_children.extend(effects);
            outer_children.extend(sizing);
            return Ok(Some(obj(
                "Group",
                self.alloc_id()?,
                outer_props,
                outer_children,
            )));
        }

        let mut children = Vec::new();
        if has_bg {
            let mut bg_props = Map::new();
            bg_props.insert("name".into(), json!("Background"));
            bg_props.insert("x".into(), num(w / 2.0));
            bg_props.insert("y".into(), num(h / 2.0));
            let mut bg_children = vec![self.rect_geom(w, h, n)?];
            bg_children.extend(bg_paints);
            children.push(obj("Shape", self.alloc_id()?, bg_props, bg_children));
        }
        children.extend(layout_children);
        children.extend(effects);
        children.extend(sizing);
        Ok(Some(obj("Group", self.alloc_id()?, outer_props, children)))
    }

    fn rect_geom(&mut self, w: f64, h: f64, n: &Json) -> Result<NewObject, EditError> {
        let mut gp = Map::new();
        gp.insert("width".into(), num(w.max(0.0)));
        gp.insert("height".into(), num(h.max(0.0)));
        let r = fnum(n.get("cornerRadius"), 0.0).max(0.0);
        if r > 0.0 {
            gp.insert("cornerRadius".into(), num(r));
        }
        Ok(obj("Rect", self.alloc_id()?, gp, Vec::new()))
    }

    fn rect_shape(
        &mut self,
        n: &Json,
        rx: f64,
        ry: f64,
        w: f64,
        h: f64,
        in_flex: bool,
    ) -> Result<NewObject, EditError> {
        let props = self.common_props(n, rx + w / 2.0, ry + h / 2.0);
        let mut children = vec![self.rect_geom(w, h, n)?];
        children.extend(self.paints(n, "fills", w, h, true)?);
        children.extend(self.paints(n, "strokes", w, h, false)?);
        children.extend(self.effects(n)?);
        children.extend(self.layout_sizing(n, in_flex)?);
        Ok(obj("Shape", self.alloc_id()?, props, children))
    }

    fn ellipse_shape(
        &mut self,
        n: &Json,
        rx: f64,
        ry: f64,
        w: f64,
        h: f64,
        in_flex: bool,
    ) -> Result<NewObject, EditError> {
        let props = self.common_props(n, rx + w / 2.0, ry + h / 2.0);
        let mut gp = Map::new();
        gp.insert("width".into(), num(w.max(0.0)));
        gp.insert("height".into(), num(h.max(0.0)));
        let mut children = vec![obj("Ellipse", self.alloc_id()?, gp, Vec::new())];
        children.extend(self.paints(n, "fills", w, h, true)?);
        children.extend(self.paints(n, "strokes", w, h, false)?);
        children.extend(self.effects(n)?);
        children.extend(self.layout_sizing(n, in_flex)?);
        Ok(obj("Shape", self.alloc_id()?, props, children))
    }

    #[expect(clippy::too_many_arguments)]
    fn vector_shape(
        &mut self,
        n: &Json,
        kind: &str,
        rx: f64,
        ry: f64,
        w: f64,
        h: f64,
        in_flex: bool,
    ) -> Result<NewObject, EditError> {
        let props = self.common_props(n, rx + w / 2.0, ry + h / 2.0);
        let mut children = Vec::new();
        let path_str = n
            .get("fillGeometry")
            .or_else(|| n.get("strokeGeometry"))
            .and_then(Json::as_array)
            .and_then(|arr| arr.first())
            .and_then(|g| g.get("path"))
            .and_then(Json::as_str);
        if let Some(d) = path_str {
            let (verts, closed) = parse_svg_path(d, w / 2.0, h / 2.0)?;
            let mut v_objs = Vec::with_capacity(verts.len());
            for v in verts {
                let mut vp = Map::new();
                vp.insert("x".into(), num(v.x));
                vp.insert("y".into(), num(v.y));
                if v.cubic {
                    vp.insert("vertexKind".into(), json!("cubic"));
                    vp.insert("inX".into(), num(v.in_x));
                    vp.insert("inY".into(), num(v.in_y));
                    vp.insert("outX".into(), num(v.out_x));
                    vp.insert("outY".into(), num(v.out_y));
                }
                v_objs.push(obj("Vertex", self.alloc_id()?, vp, Vec::new()));
            }
            let mut pp = Map::new();
            pp.insert("closed".into(), json!(closed));
            children.push(obj("PointsPath", self.alloc_id()?, pp, v_objs));
        } else if kind == "REGULAR_POLYGON" {
            let mut gp = Map::new();
            gp.insert("width".into(), num(w.max(0.0)));
            gp.insert("height".into(), num(h.max(0.0)));
            gp.insert(
                "points".into(),
                json!(
                    n.get("pointCount")
                        .and_then(Json::as_u64)
                        .unwrap_or(5)
                        .clamp(3, 64)
                ),
            );
            children.push(obj("Polygon", self.alloc_id()?, gp, Vec::new()));
        } else if kind == "STAR" {
            let mut gp = Map::new();
            gp.insert("width".into(), num(w.max(0.0)));
            gp.insert("height".into(), num(h.max(0.0)));
            gp.insert(
                "points".into(),
                json!(
                    n.get("pointCount")
                        .and_then(Json::as_u64)
                        .unwrap_or(5)
                        .clamp(3, 64)
                ),
            );
            gp.insert(
                "innerRadius".into(),
                num(fnum(n.get("innerRadius"), 0.5).clamp(0.05, 0.99)),
            );
            children.push(obj("Star", self.alloc_id()?, gp, Vec::new()));
        } else if kind == "LINE" {
            let v1 = obj(
                "Vertex",
                self.alloc_id()?,
                json!({"x": -w / 2.0, "y": 0.0})
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                Vec::new(),
            );
            let v2 = obj(
                "Vertex",
                self.alloc_id()?,
                json!({"x": w / 2.0, "y": 0.0})
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                Vec::new(),
            );
            children.push(obj(
                "PointsPath",
                self.alloc_id()?,
                Map::new(),
                vec![v1, v2],
            ));
        } else {
            self.skip("vector_fallback");
            children.push(self.rect_geom(w, h, n)?);
        }
        children.extend(self.paints(n, "fills", w, h, true)?);
        children.extend(self.paints(n, "strokes", w, h, false)?);
        children.extend(self.effects(n)?);
        children.extend(self.layout_sizing(n, in_flex)?);
        Ok(obj("Shape", self.alloc_id()?, props, children))
    }

    fn text_node(
        &mut self,
        n: &Json,
        rx: f64,
        ry: f64,
        w: f64,
        h: f64,
        in_flex: bool,
    ) -> Result<NewObject, EditError> {
        let mut props = self.common_props(n, rx + w / 2.0, ry + h / 2.0);
        let style = n.get("style");
        let font_size = fnum(style.and_then(|s| s.get("fontSize")), 16.0).max(1.0);
        let align = match style
            .and_then(|s| s.get("textAlignHorizontal"))
            .and_then(Json::as_str)
        {
            Some("CENTER") => "center",
            Some("RIGHT") => "right",
            _ => "left",
        };
        let line_height_px = fnum(style.and_then(|s| s.get("lineHeightPx")), font_size * 1.2);
        let letter_spacing = fnum(style.and_then(|s| s.get("letterSpacing")), 0.0);
        props.insert("width".into(), num(w.max(1.0)));
        props.insert("height".into(), num(h.max(1.0)));
        props.insert("align".into(), json!(align));
        props.insert("wrap".into(), json!("wrap"));
        props.insert("overflow".into(), json!("visible"));
        props.insert(
            "lineHeight".into(),
            num((line_height_px / font_size).clamp(0.5, 4.0)),
        );
        props.insert("letterSpacing".into(), num(letter_spacing));

        let color = n
            .get("fills")
            .and_then(Json::as_array)
            .and_then(|arr| {
                arr.iter().find(|p| {
                    is_visible(p) && p.get("type").and_then(Json::as_str) == Some("SOLID")
                })
            })
            .and_then(|p| {
                p.get("color")
                    .map(|c| hex_color(c, fnum(p.get("opacity"), 1.0)))
            })
            .unwrap_or_else(|| "#FFFFFFFF".into());

        let mut rp = Map::new();
        rp.insert("name".into(), json!("run1"));
        rp.insert(
            "text".into(),
            json!(n.get("characters").and_then(Json::as_str).unwrap_or("")),
        );
        rp.insert("fontSize".into(), num(font_size));
        rp.insert("color".into(), json!(color));
        if let Some(fid) = self.default_font_id {
            rp.insert("fontId".into(), json!(fid));
        }
        let mut children = vec![obj("TextRun", self.alloc_id()?, rp, Vec::new())];
        children.extend(self.effects(n)?);
        children.extend(self.layout_sizing(n, in_flex)?);
        Ok(obj("Text", self.alloc_id()?, props, children))
    }

    fn paints(
        &mut self,
        n: &Json,
        field: &str,
        w: f64,
        h: f64,
        is_fill: bool,
    ) -> Result<Vec<NewObject>, EditError> {
        let Some(arr) = n.get(field).and_then(Json::as_array) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for p in arr {
            if !is_visible(p) {
                continue;
            }
            let opacity = fnum(p.get("opacity"), 1.0);
            let paint_child = match p.get("type").and_then(Json::as_str) {
                Some("SOLID") => {
                    let Some(c) = p.get("color") else { continue };
                    let mut sp = Map::new();
                    sp.insert("color".into(), json!(hex_color(c, opacity)));
                    obj("SolidColor", self.alloc_id()?, sp, Vec::new())
                }
                Some("GRADIENT_LINEAR") => {
                    let pts = p.get("gradientHandlePositions").and_then(Json::as_array);
                    let pt = |i: usize, dx: f64, dy: f64| -> (f64, f64) {
                        let q = pts.and_then(|a| a.get(i));
                        (
                            (fnum(q.and_then(|v| v.get("x")), dx) - 0.5) * w,
                            (fnum(q.and_then(|v| v.get("y")), dy) - 0.5) * h,
                        )
                    };
                    let (sx, sy) = pt(0, 0.0, 0.5);
                    let (ex, ey) = pt(1, 1.0, 0.5);
                    let mut gp = Map::new();
                    gp.insert("startX".into(), num(sx));
                    gp.insert("startY".into(), num(sy));
                    gp.insert("endX".into(), num(ex));
                    gp.insert("endY".into(), num(ey));
                    obj(
                        "LinearGradient",
                        self.alloc_id()?,
                        gp,
                        self.stops(p, opacity)?,
                    )
                }
                Some("GRADIENT_RADIAL") => {
                    let pts = p.get("gradientHandlePositions").and_then(Json::as_array);
                    let pt = |i: usize, dx: f64, dy: f64| -> (f64, f64) {
                        let q = pts.and_then(|a| a.get(i));
                        (
                            (fnum(q.and_then(|v| v.get("x")), dx) - 0.5) * w,
                            (fnum(q.and_then(|v| v.get("y")), dy) - 0.5) * h,
                        )
                    };
                    let (cx, cy) = pt(0, 0.5, 0.5);
                    let (rx, ry) = pt(1, 1.0, 0.5);
                    let radius = ((rx - cx).powi(2) + (ry - cy).powi(2)).sqrt().max(0.0);
                    let mut gp = Map::new();
                    gp.insert("centerX".into(), num(cx));
                    gp.insert("centerY".into(), num(cy));
                    gp.insert("radius".into(), num(radius));
                    obj(
                        "RadialGradient",
                        self.alloc_id()?,
                        gp,
                        self.stops(p, opacity)?,
                    )
                }
                _ => {
                    self.skip("paint");
                    continue;
                }
            };
            let mut holder_props = Map::new();
            let holder = if is_fill {
                "Fill"
            } else {
                holder_props.insert(
                    "thickness".into(),
                    num(fnum(n.get("strokeWeight"), 1.0).max(0.0)),
                );
                "Stroke"
            };
            out.push(obj(
                holder,
                self.alloc_id()?,
                holder_props,
                vec![paint_child],
            ));
        }
        Ok(out)
    }

    fn stops(&mut self, paint: &Json, opacity: f64) -> Result<Vec<NewObject>, EditError> {
        let Some(arr) = paint.get("gradientStops").and_then(Json::as_array) else {
            return Ok(Vec::new());
        };
        if arr.len() > MAX_FIGMA_STOPS {
            return Err(EditError::BadFigma("gradient exceeds 256 stops".into()));
        }
        let mut out = Vec::with_capacity(arr.len());
        for s in arr {
            let Some(c) = s.get("color") else { continue };
            let mut sp = Map::new();
            sp.insert(
                "position".into(),
                num(fnum(s.get("position"), 0.0).clamp(0.0, 1.0)),
            );
            sp.insert("color".into(), json!(hex_color(c, opacity)));
            out.push(obj("GradientStop", self.alloc_id()?, sp, Vec::new()));
        }
        Ok(out)
    }

    fn effects(&mut self, n: &Json) -> Result<Vec<NewObject>, EditError> {
        let Some(arr) = n.get("effects").and_then(Json::as_array) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for e in arr {
            let enabled = is_visible(e);
            let radius = fnum(e.get("radius"), 0.0).max(0.0);
            let kind = match e.get("type").and_then(Json::as_str) {
                Some("DROP_SHADOW") => "DropShadow",
                Some("INNER_SHADOW") => "InnerShadow",
                Some("LAYER_BLUR") => "LayerBlur",
                Some("BACKGROUND_BLUR") => "BackgroundBlur",
                _ => {
                    self.skip("effect");
                    continue;
                }
            };
            let mut ep = Map::new();
            ep.insert("blurRadius".into(), num(radius));
            ep.insert("enabled".into(), json!(enabled));
            if kind == "DropShadow" || kind == "InnerShadow" {
                let off = e.get("offset");
                ep.insert(
                    "offsetX".into(),
                    num(fnum(off.and_then(|o| o.get("x")), 0.0)),
                );
                ep.insert(
                    "offsetY".into(),
                    num(fnum(off.and_then(|o| o.get("y")), 0.0)),
                );
                ep.insert("spread".into(), num(fnum(e.get("spread"), 0.0)));
                let tint = e
                    .get("color")
                    .map_or_else(|| "#80000000".into(), |c| hex_color(c, 1.0));
                ep.insert("effectTint".into(), json!(tint));
            }
            self.report.effects += 1;
            out.push(obj(kind, self.alloc_id()?, ep, Vec::new()));
        }
        Ok(out)
    }

    fn layout_sizing(&mut self, n: &Json, in_flex: bool) -> Result<Option<NewObject>, EditError> {
        let sh = n.get("layoutSizingHorizontal").and_then(Json::as_str);
        let sv = n.get("layoutSizingVertical").and_then(Json::as_str);
        let grow = fnum(n.get("layoutGrow"), 0.0).max(0.0);
        if !in_flex && sh.is_none() && sv.is_none() && grow == 0.0 {
            return Ok(None);
        }
        let mode = |s: Option<&str>| match s {
            Some("HUG") => "hug",
            Some("FILL") => "fill",
            _ => "fixed",
        };
        let mut sp = Map::new();
        sp.insert("widthMode".into(), json!(mode(sh)));
        sp.insert("heightMode".into(), json!(mode(sv)));
        if grow > 0.0 {
            sp.insert("flexGrow".into(), num(grow));
        }
        for (fig, key) in [
            ("minWidth", "minWidth"),
            ("maxWidth", "maxWidth"),
            ("minHeight", "minHeight"),
            ("maxHeight", "maxHeight"),
        ] {
            let v = fnum(n.get(fig), 0.0);
            if v > 0.0 {
                sp.insert(key.into(), num(v));
            }
        }
        Ok(Some(obj("LayoutSizing", self.alloc_id()?, sp, Vec::new())))
    }
}

struct ParsedVert {
    x: f64,
    y: f64,
    cubic: bool,
    in_x: f64,
    in_y: f64,
    out_x: f64,
    out_y: f64,
}

fn tokenize_path(d: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            tokens.push(&d[i..i + 1]);
            i += 1;
            continue;
        }
        let start = i;
        if b == b'-' || b == b'+' {
            i += 1;
        }
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            i += 1;
            if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        if i > start {
            tokens.push(&d[start..i]);
        } else {
            i += 1;
        }
    }
    tokens
}

fn parse_svg_path(d: &str, cx: f64, cy: f64) -> Result<(Vec<ParsedVert>, bool), EditError> {
    let toks = tokenize_path(d);
    let mut i = 0;
    let mut cmd = "";
    let mut closed = false;
    let (mut cur_x, mut cur_y) = (0.0f64, 0.0f64);
    let mut verts: Vec<ParsedVert> = Vec::new();
    let push_v = |verts: &mut Vec<ParsedVert>, x: f64, y: f64| -> Result<(), EditError> {
        if verts.len() >= MAX_FIGMA_VERTICES {
            return Err(EditError::BadFigma(
                "vector path exceeds 4096 vertices".into(),
            ));
        }
        verts.push(ParsedVert {
            x: x - cx,
            y: y - cy,
            cubic: false,
            in_x: 0.0,
            in_y: 0.0,
            out_x: 0.0,
            out_y: 0.0,
        });
        Ok(())
    };
    let next_f = |toks: &[&str], idx: &mut usize| -> Option<f64> {
        let v = toks
            .get(*idx)?
            .parse::<f64>()
            .ok()?
            .is_finite()
            .then(|| toks[*idx].parse::<f64>().ok())
            .flatten()?;
        *idx += 1;
        Some(v)
    };
    while i < toks.len() {
        if toks[i].len() == 1 && toks[i].as_bytes()[0].is_ascii_alphabetic() {
            cmd = toks[i];
            i += 1;
            if cmd == "Z" || cmd == "z" {
                closed = true;
                continue;
            }
        }
        match cmd {
            "M" | "L" => {
                let (Some(x), Some(y)) = (next_f(&toks, &mut i), next_f(&toks, &mut i)) else {
                    break;
                };
                cur_x = x;
                cur_y = y;
                push_v(&mut verts, x, y)?;
                if cmd == "M" {
                    cmd = "L";
                }
            }
            "H" => {
                let Some(x) = next_f(&toks, &mut i) else {
                    break;
                };
                cur_x = x;
                push_v(&mut verts, cur_x, cur_y)?;
            }
            "V" => {
                let Some(y) = next_f(&toks, &mut i) else {
                    break;
                };
                cur_y = y;
                push_v(&mut verts, cur_x, cur_y)?;
            }
            "C" => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                ) else {
                    break;
                };
                if let Some(prev) = verts.last_mut() {
                    prev.cubic = true;
                    prev.out_x = x1 - cx - prev.x;
                    prev.out_y = y1 - cy - prev.y;
                }
                push_v(&mut verts, x, y)?;
                if let Some(last) = verts.last_mut() {
                    last.cubic = true;
                    last.in_x = x2 - x;
                    last.in_y = y2 - y;
                }
                cur_x = x;
                cur_y = y;
            }
            "Q" => {
                let (Some(qx), Some(qy), Some(x), Some(y)) = (
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                    next_f(&toks, &mut i),
                ) else {
                    break;
                };
                let c1x = cur_x + (2.0 / 3.0) * (qx - cur_x);
                let c1y = cur_y + (2.0 / 3.0) * (qy - cur_y);
                let c2x = x + (2.0 / 3.0) * (qx - x);
                let c2y = y + (2.0 / 3.0) * (qy - y);
                if let Some(prev) = verts.last_mut() {
                    prev.cubic = true;
                    prev.out_x = c1x - cx - prev.x;
                    prev.out_y = c1y - cy - prev.y;
                }
                push_v(&mut verts, x, y)?;
                if let Some(last) = verts.last_mut() {
                    last.cubic = true;
                    last.in_x = c2x - x;
                    last.in_y = c2y - y;
                }
                cur_x = x;
                cur_y = y;
            }
            _ => i += 1,
        }
    }
    Ok((verts, closed))
}
