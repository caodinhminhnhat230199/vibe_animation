use std::ops::Mul;

/// 2D affine matrix `[a c tx; b d ty]`, stored as `[a, b, c, d, tx, ty]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat2D(pub [f32; 6]);

impl Mat2D {
    pub const IDENTITY: Mat2D = Mat2D([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// Translate · rotate · scale (scale applies first).
    pub fn from_trs(x: f32, y: f32, rotation: f32, scale_x: f32, scale_y: f32) -> Mat2D {
        // f64 so results match across platforms (Global Constraints); cast once.
        let (sin, cos) = f64::from(rotation).sin_cos();
        let (sin, cos) = (sin as f32, cos as f32);
        Mat2D([
            cos * scale_x,
            sin * scale_x,
            -sin * scale_y,
            cos * scale_y,
            x,
            y,
        ])
    }

    /// The inverse, computed in f64. `None` when the determinant is 0 or a
    /// result is not finite as f32.
    pub fn invert(self) -> Option<Mat2D> {
        finite(inverse64(self.0.map(f64::from))?)
    }

    /// `self⁻¹ · s` computed in f64 (a path matrix relative to a CTM). `None`
    /// when `self` is singular or a result is not finite as f32.
    pub fn relative(self, s: Mat2D) -> Option<Mat2D> {
        finite(mul64(inverse64(self.0.map(f64::from))?, s.0.map(f64::from)))
    }
}

fn inverse64([a, b, c, d, tx, ty]: [f64; 6]) -> Option<[f64; 6]> {
    let det = a * d - b * c;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    Some([ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)])
}

fn mul64(l: [f64; 6], r: [f64; 6]) -> [f64; 6] {
    [
        l[0] * r[0] + l[2] * r[1],
        l[1] * r[0] + l[3] * r[1],
        l[0] * r[2] + l[2] * r[3],
        l[1] * r[2] + l[3] * r[3],
        l[0] * r[4] + l[2] * r[5] + l[4],
        l[1] * r[4] + l[3] * r[5] + l[5],
    ]
}

fn finite(m: [f64; 6]) -> Option<Mat2D> {
    let m = Mat2D(m.map(|v| v as f32));
    m.0.iter().all(|v| v.is_finite()).then_some(m)
}

impl Mul for Mat2D {
    type Output = Mat2D;

    /// `self * rhs` applies `rhs` first, then `self`.
    fn mul(self, rhs: Mat2D) -> Mat2D {
        let [a, b, c, d, tx, ty] = self.0;
        let [ra, rb, rc, rd, rtx, rty] = rhs.0;
        Mat2D([
            a * ra + c * rb,
            b * ra + d * rb,
            a * rc + c * rd,
            b * rc + d * rd,
            a * rtx + c * rty + tx,
            b * rtx + d * rty + ty,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn from_trs_translate_only() {
        let m = Mat2D::from_trs(10.0, 20.0, 0.0, 1.0, 1.0);
        assert_eq!(m.0, [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]);
    }

    #[test]
    fn from_trs_rotate_quarter() {
        let m = Mat2D::from_trs(0.0, 0.0, FRAC_PI_2, 1.0, 1.0).0;
        assert!(m[0].abs() < 1e-6);
        assert!((m[1] - 1.0).abs() < 1e-6);
        assert!((m[2] + 1.0).abs() < 1e-6);
        assert!(m[3].abs() < 1e-6);
    }

    #[test]
    fn invert_round_trips() {
        let m = Mat2D::from_trs(10., 20., 0.5, 2., 3.);
        let p = (m * m.invert().unwrap()).0;
        for (v, e) in p.iter().zip(Mat2D::IDENTITY.0) {
            assert!((v - e).abs() < 1e-5, "{p:?}");
        }
        assert_eq!(Mat2D::from_trs(0., 0., 0., 0., 1.).invert(), None);
        assert_eq!(Mat2D([1e-40, 0., 0., 1e-40, 0., 0.]).invert(), None);
    }

    #[test]
    fn relative_is_inverse_times_other() {
        let w = Mat2D::from_trs(10., 0., 0., 1., 1.);
        let s = Mat2D::from_trs(50., 0., 0., 1., 1.);
        assert_eq!(w.relative(s).unwrap().0, [1., 0., 0., 1., 40., 0.]);
        assert_eq!(Mat2D([0.; 6]).relative(s), None);
    }

    #[test]
    fn mul_identity() {
        let m = Mat2D::from_trs(3.0, 4.0, 0.5, 2.0, 3.0);
        assert_eq!(m * Mat2D::IDENTITY, m);
        assert_eq!(Mat2D::IDENTITY * m, m);
    }

    #[test]
    fn mul_applies_rhs_first() {
        let t = Mat2D::from_trs(10.0, 0.0, 0.0, 1.0, 1.0);
        let s = Mat2D::from_trs(0.0, 0.0, 0.0, 2.0, 2.0);
        // scale, then translate: point (1,0) -> (2,0) -> (12,0)
        assert_eq!((t * s).0, [2.0, 0.0, 0.0, 2.0, 10.0, 0.0]);
    }
}
