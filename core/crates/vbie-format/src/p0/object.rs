use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoopMode {
    OneShot,
    Loop,
    PingPong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PropertyKey {
    X,
    Y,
    Rotation,
    ScaleX,
    ScaleY,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FillRuleObj {
    NonZero,
    EvenOdd,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtboardObj {
    pub id: u32,
    pub name: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeObj {
    pub id: u32,
    pub parent_id: u32,
    pub name: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "one")]
    pub scale_x: f64,
    #[serde(default = "one")]
    pub scale_y: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RectObj {
    pub id: u32,
    pub parent_id: u32,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillObj {
    pub id: u32,
    pub parent_id: u32,
    pub fill_rule: Option<FillRuleObj>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolidColorObj {
    pub id: u32,
    pub parent_id: u32,
    /// Raw `#RRGGBB` / `#AARRGGBB` string; validated with `parse_color`.
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationObj {
    pub id: u32,
    pub name: String,
    pub duration: f64,
    #[serde(rename = "loop")]
    pub loop_mode: LoopMode,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedPropertyObj {
    pub id: u32,
    pub parent_id: u32,
    pub object_id: u32,
    pub property: PropertyKey,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeObj {
    pub id: u32,
    pub parent_id: u32,
    pub time: f64,
    pub value: f64,
    /// Id of a `CubicInterpolator`; `None` means linear.
    pub interp: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CubicObj {
    pub id: u32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type")]
pub enum Object {
    Artboard(ArtboardObj),
    Shape(ShapeObj),
    Rect(RectObj),
    Fill(FillObj),
    SolidColor(SolidColorObj),
    Animation(AnimationObj),
    KeyedProperty(KeyedPropertyObj),
    Keyframe(KeyframeObj),
    CubicInterpolator(CubicObj),
}

/// The `type` names P0 understands.
pub(crate) const KNOWN_TYPES: [&str; 9] = [
    "Artboard",
    "Shape",
    "Rect",
    "Fill",
    "SolidColor",
    "Animation",
    "KeyedProperty",
    "Keyframe",
    "CubicInterpolator",
];

impl Object {
    pub fn id(&self) -> u32 {
        match self {
            Object::Artboard(o) => o.id,
            Object::Shape(o) => o.id,
            Object::Rect(o) => o.id,
            Object::Fill(o) => o.id,
            Object::SolidColor(o) => o.id,
            Object::Animation(o) => o.id,
            Object::KeyedProperty(o) => o.id,
            Object::Keyframe(o) => o.id,
            Object::CubicInterpolator(o) => o.id,
        }
    }

    pub fn parent_id(&self) -> Option<u32> {
        match self {
            Object::Shape(o) => Some(o.parent_id),
            Object::Rect(o) => Some(o.parent_id),
            Object::Fill(o) => Some(o.parent_id),
            Object::SolidColor(o) => Some(o.parent_id),
            Object::KeyedProperty(o) => Some(o.parent_id),
            Object::Keyframe(o) => Some(o.parent_id),
            Object::Artboard(_) | Object::Animation(_) | Object::CubicInterpolator(_) => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Object::Artboard(_) => "Artboard",
            Object::Shape(_) => "Shape",
            Object::Rect(_) => "Rect",
            Object::Fill(_) => "Fill",
            Object::SolidColor(_) => "SolidColor",
            Object::Animation(_) => "Animation",
            Object::KeyedProperty(_) => "KeyedProperty",
            Object::Keyframe(_) => "Keyframe",
            Object::CubicInterpolator(_) => "CubicInterpolator",
        }
    }
}
