//! LAYER_BEGIN / LAYER_END: an isolated transparent pixmap the size of the
//! target, composited once with its opacity and blend mode (ADR-0004 Layers).

use tiny_skia::{Color, FilterQuality, Mask, Pixmap, PixmapPaint, Transform};
use vbie_draw::BlendMode;

#[path = "layer_effect.rs"]
mod effect;
pub(crate) use effect::Effect;

use crate::paint::unit;

/// Open layers beyond this make LAYER_BEGIN act as SAVE (bounds offscreen memory).
pub(crate) const MAX_LAYER_DEPTH: usize = 32;

pub(crate) struct Layer {
    parent: Pixmap,
    paint: PixmapPaint,
    effect: Option<Effect>,
}

impl Layer {
    /// Swaps a transparent pixmap of the same size in as `target`.
    pub(crate) fn begin(
        target: &mut Pixmap,
        opacity: f32,
        blend: BlendMode,
        effect: Option<Effect>,
    ) -> Layer {
        // Clone + clear: infallible, unlike `Pixmap::new`.
        let mut layer = target.clone();
        layer.fill(Color::TRANSPARENT);
        Layer {
            parent: std::mem::replace(target, layer),
            effect,
            paint: PixmapPaint {
                opacity: unit(opacity),
                blend_mode: blend_mode(blend),
                quality: FilterQuality::Nearest,
            },
        }
    }

    /// Puts the parent back as `target` and composites the layer onto it
    /// through `clip` (the clip at LAYER_BEGIN).
    pub(crate) fn end(self, target: &mut Pixmap, clip: Option<&Mask>) {
        let mut layer = std::mem::replace(target, self.parent);
        if let Some(effect) = self.effect {
            effect.apply(&mut layer, target);
        }
        target.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &self.paint,
            Transform::identity(),
            clip,
        );
    }
}

fn blend_mode(b: BlendMode) -> tiny_skia::BlendMode {
    use tiny_skia::BlendMode as T;
    match b {
        BlendMode::Normal => T::SourceOver,
        BlendMode::Multiply => T::Multiply,
        BlendMode::Screen => T::Screen,
        BlendMode::Overlay => T::Overlay,
        BlendMode::Darken => T::Darken,
        BlendMode::Lighten => T::Lighten,
        BlendMode::ColorDodge => T::ColorDodge,
        BlendMode::ColorBurn => T::ColorBurn,
        BlendMode::HardLight => T::HardLight,
        BlendMode::SoftLight => T::SoftLight,
        BlendMode::Difference => T::Difference,
        BlendMode::Exclusion => T::Exclusion,
    }
}
