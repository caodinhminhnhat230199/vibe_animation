//! Format v1 schema. Everything in `generated` comes from `spec/registry.json`.

mod generated;
pub use generated::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Uint,
    Float,
    Color,
    String,
    Bytes,
    Bool,
    Id,
    Enum,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefaultValue {
    None,
    Uint(u32),
    Float(f32),
    Color(u32),
    String(&'static str),
    Bool(bool),
    Enum(u32),
}

#[derive(Debug)]
pub struct TypeDef {
    pub key: u16,
    pub name: &'static str,
    pub parents: &'static [u16],
    /// Parent names joined with `" or "`, for error messages.
    pub parents_text: &'static str,
    /// Format version `(major, minor)` that introduced the entry.
    pub since: (u16, u16),
    /// In a skippable group: old runtimes skip it, so it never raises `minRuntime`.
    pub skippable: bool,
}

#[derive(Debug)]
pub struct EnumValue {
    pub name: &'static str,
    pub value: u32,
    pub since: (u16, u16),
}

#[derive(Debug)]
pub struct PropDef {
    pub key: u16,
    pub name: &'static str,
    pub kind: Kind,
    pub owners: &'static [u16],
    pub required: bool,
    pub default: DefaultValue,
    pub enum_values: &'static [EnumValue],
    pub targets: &'static [u16],
    pub targets_text: &'static str,
    pub json_property_name: bool,
    pub since: (u16, u16),
    /// In a skippable group: old runtimes skip it, so it never raises `minRuntime`.
    pub skippable: bool,
}

impl PropDef {
    pub fn owned_by(&self, type_key: u16) -> bool {
        self.owners.contains(&type_key)
    }
}

// ponytail: linear scan over ~30 entries; index if the registry grows past a few hundred
pub fn type_def(key: u16) -> Option<&'static TypeDef> {
    TYPES.iter().find(|t| t.key == key)
}

pub fn type_by_name(name: &str) -> Option<&'static TypeDef> {
    TYPES.iter().find(|t| t.name == name)
}

pub fn prop_def(key: u16) -> Option<&'static PropDef> {
    PROPS.iter().find(|p| p.key == key)
}

pub fn prop_by_name(name: &str) -> Option<&'static PropDef> {
    PROPS.iter().find(|p| p.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_by_key_and_name() {
        assert_eq!(type_by_name("Shape").map(|t| t.key), Some(100));
        assert_eq!(
            prop_def(props::SCALE_X).unwrap().default,
            DefaultValue::Float(1.0)
        );
        assert!(prop_by_name("parentId").unwrap().owned_by(types::SHAPE));
        assert!(
            !prop_def(props::PARENT_ID)
                .unwrap()
                .owned_by(types::ARTBOARD)
        );
        assert!(
            prop_def(props::ID)
                .unwrap()
                .owned_by(types::CUBIC_INTERPOLATOR)
        );
        assert_eq!(
            type_def(types::KEYFRAME).unwrap().parents_text,
            "KeyedProperty"
        );
        assert_eq!(LoopMode::from_u32(2), Some(LoopMode::PingPong));
        assert_eq!(LoopMode::from_u32(3), None);
        assert!(type_def(1100).is_none());
        assert_eq!(type_def(types::BONE).unwrap().name, "Bone");
        assert!(!type_def(types::BONE).unwrap().skippable);
        assert_eq!(type_def(types::IKCONSTRAINT).unwrap().name, "IKConstraint");
        assert!(!type_def(types::IKCONSTRAINT).unwrap().skippable);
        assert_eq!(DistanceMode::from_u32(2), Some(DistanceMode::Max));
        assert_eq!(DistanceMode::from_u32(3), None);
        assert_eq!(type_def(types::FONT_ASSET).unwrap().name, "FontAsset");
        assert!(!type_def(types::TEXT).unwrap().skippable);
        assert!(
            type_def(types::STATE_MACHINE).unwrap().skippable
                && !type_def(types::SHAPE).unwrap().skippable
        );
        assert!(
            prop_def(props::TARGET_ID).unwrap().skippable
                && !prop_def(props::NAME).unwrap().skippable
        );
    }

    #[test]
    fn p1b_lookups() {
        assert_eq!(type_by_name("Group").map(|t| t.key), Some(2));
        assert_eq!(
            prop_def(props::BLEND_MODE).unwrap().default,
            DefaultValue::Enum(0)
        );
        assert_eq!(BlendMode::from_u32(11), Some(BlendMode::Exclusion));
        assert_eq!(prop_def(props::INTERP).unwrap().targets.len(), 4);
        assert!(prop_def(props::X).unwrap().owned_by(types::VERTEX));
        assert_eq!(
            type_def(types::SOLID_COLOR).unwrap().parents_text,
            "Fill or Stroke"
        );
    }
}
