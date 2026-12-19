//! Maps an artboard onto a viewport.

use vbie_draw::Mat2D;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Contain = 0,
    Cover = 1,
    Fill = 2,
    /// Reflow an artboard layout to the view aspect at the artboard’s authored height.
    Layout = 3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub fit: Fit,
}

/// Centered artboard-to-view matrix. `None` when any dimension is not a
/// positive finite number, or the result would not be finite.
pub fn fit_matrix(artboard_w: f32, artboard_h: f32, view: Viewport) -> Option<Mat2D> {
    let ok = |v: f32| v.is_finite() && v > 0.0;
    if !(ok(artboard_w) && ok(artboard_h) && ok(view.width) && ok(view.height)) {
        return None;
    }
    let (sx, sy) = (view.width / artboard_w, view.height / artboard_h);
    let (sx, sy) = match view.fit {
        Fit::Contain | Fit::Layout => (sx.min(sy), sx.min(sy)),
        Fit::Cover => (sx.max(sy), sx.max(sy)),
        Fit::Fill => (sx, sy),
    };
    let m = Mat2D::from_trs(
        (view.width - artboard_w * sx) / 2.0,
        (view.height - artboard_h * sy) / 2.0,
        0.0,
        sx,
        sy,
    );
    m.0.iter().all(|v| v.is_finite()).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(w: f32, h: f32, fit: Fit) -> Viewport {
        Viewport {
            width: w,
            height: h,
            fit,
        }
    }

    #[test]
    fn fit_contain_square_in_wide() {
        let m = fit_matrix(200., 200., view(400., 200., Fit::Contain)).unwrap();
        assert_eq!(m.0, [1., 0., 0., 1., 100., 0.]);
    }

    #[test]
    fn fit_cover() {
        let m = fit_matrix(200., 200., view(400., 200., Fit::Cover)).unwrap();
        assert_eq!(m.0, [2., 0., 0., 2., 0., -100.]);
    }

    #[test]
    fn fit_fill() {
        let m = fit_matrix(200., 200., view(400., 200., Fit::Fill)).unwrap();
        assert_eq!(m.0, [2., 0., 0., 1., 0., 0.]);
    }

    #[test]
    fn fit_zero_view_none() {
        assert!(fit_matrix(200., 200., view(0., 0., Fit::Contain)).is_none());
        assert!(fit_matrix(0., 0., view(200., 200., Fit::Contain)).is_none());
        assert!(fit_matrix(200., 200., view(f32::NAN, 10., Fit::Fill)).is_none());
        assert!(fit_matrix(f32::MIN_POSITIVE, 1., view(f32::MAX, 1., Fit::Fill)).is_none());
    }
}
