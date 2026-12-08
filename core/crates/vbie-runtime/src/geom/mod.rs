//! Pure geometry generators (shapes → `Path`). Not yet wired into the scene.
#![allow(dead_code, unused_imports)]

mod shapes;

pub(crate) use shapes::{
    KAPPA, PathVertex, ellipse, points_path, polygon, rect, rounded_polygon, star,
};
