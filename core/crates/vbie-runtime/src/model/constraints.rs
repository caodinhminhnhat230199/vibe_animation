use vbie_schema::DistanceMode;

pub(crate) struct ConstraintDef {
    pub target_node: usize,
    pub strength: usize,
    pub kind: ConstraintKind,
}

pub(crate) enum ConstraintKind {
    Ik {
        /// Bone chain in root..=tip order (`1..=MAX_IK_CHAIN`), ending at owner Bone.
        bones: Vec<usize>,
        invert: bool,
        pole_node: Option<usize>,
    },
    Transform {
        owner_node: usize,
        copy_x: bool,
        copy_y: bool,
        copy_rot: bool,
        copy_scale: bool,
    },
    Rotation {
        owner_node: usize,
        offset_angle: usize,
    },
    Scale {
        owner_node: usize,
        copy_x: bool,
        copy_y: bool,
    },
    Distance {
        owner_node: usize,
        distance: usize,
        mode: DistanceMode,
    },
    FollowPath {
        owner_node: usize,
        target_path: usize,
        path_offset: usize,
        orient: bool,
        offset_angle: usize,
    },
}
