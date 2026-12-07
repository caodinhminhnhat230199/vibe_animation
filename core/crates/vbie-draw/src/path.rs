/// Path segment kind; the discriminant is the wire value.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Move = 0,
    Line = 1,
    Cubic = 2,
    Close = 3,
}

impl Verb {
    pub fn from_u8(v: u8) -> Option<Verb> {
        match v {
            0 => Some(Verb::Move),
            1 => Some(Verb::Line),
            2 => Some(Verb::Cubic),
            3 => Some(Verb::Close),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    pub verbs: Vec<Verb>,
    pub points: Vec<[f32; 2]>,
}

impl Path {
    /// Rectangle centered on the origin: top-left, top-right, bottom-right, bottom-left.
    pub fn rect(width: f32, height: f32) -> Path {
        let (hw, hh) = (width / 2.0, height / 2.0);
        Path {
            verbs: vec![Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close],
            points: vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_path_points() {
        let p = Path::rect(100.0, 50.0);
        assert_eq!(
            p.points,
            [[-50., -25.], [50., -25.], [50., 25.], [-50., 25.]]
        );
        assert_eq!(
            p.verbs,
            [Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close]
        );
    }

    #[test]
    fn verb_from_u8() {
        assert_eq!(Verb::from_u8(2), Some(Verb::Cubic));
        assert_eq!(Verb::from_u8(4), None);
    }
}
