//! DEFINE_IMAGE / IMAGE (ADR-0004 Images). Decoding is synchronous here; a
//! decode failure leaves the id defined but undrawable.

use tiny_skia::{BlendMode, FilterQuality, IntSize, Mask, Pixmap, PixmapPaint, Transform};
use vbie_draw::ImageMime;

use crate::paint::unit;

/// Largest decoded width or height. Bigger images are decode failures,
/// refused from the header before any pixel buffer is allocated.
pub const MAX_IMAGE_SIDE: u32 = 4096;

pub(crate) struct Image {
    /// Kept so an identical DEFINE_IMAGE is a no-op.
    bytes: Vec<u8>,
    /// `None` = decode failure: IMAGE is skipped.
    pixmap: Option<Pixmap>,
}

impl Image {
    /// `None` when `bytes` equal the held image's (no re-decode).
    pub(crate) fn define(held: Option<&Image>, mime: ImageMime, bytes: &[u8]) -> Option<Image> {
        if held.is_some_and(|i| i.bytes == bytes) {
            return None;
        }
        let pixmap = decode_image(mime, bytes, MAX_IMAGE_SIDE * MAX_IMAGE_SIDE);
        Some(Image {
            bytes: bytes.to_vec(),
            pixmap,
        })
    }

    /// Stretches the whole image to `[x, y, w, h]` in `ctm` space: bilinear,
    /// clamp-to-edge (tiny-skia pads), no mipmaps.
    pub(crate) fn draw(
        &self,
        target: &mut Pixmap,
        [x, y, w, h]: [f32; 4],
        opacity: f32,
        ctm: Transform,
        clip: Option<&Mask>,
    ) {
        let Some(img) = &self.pixmap else { return };
        if !(w > 0.0 && h > 0.0) {
            return;
        }
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let ts = ctm.pre_concat(Transform::from_row(w / iw, 0.0, 0.0, h / ih, x, y));
        let paint = PixmapPaint {
            opacity: unit(opacity),
            blend_mode: BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        };
        target.draw_pixmap(0, 0, img.as_ref(), &paint, ts, clip);
    }

    pub(crate) fn pixmap(&self) -> Option<&Pixmap> {
        self.pixmap.as_ref()
    }
}

/// Decodes a PNG or JPEG after checking its dimensions and pixel budget.
pub fn decode_image(mime: ImageMime, bytes: &[u8], max_pixels: u32) -> Option<Pixmap> {
    match mime {
        ImageMime::Png => png(bytes, max_pixels),
        ImageMime::Jpeg => jpeg(bytes, max_pixels),
    }
}

fn fits(w: u32, h: u32, max_pixels: u32) -> bool {
    (1..=MAX_IMAGE_SIDE).contains(&w) && (1..=MAX_IMAGE_SIDE).contains(&h) && w * h <= max_pixels
}

/// tiny-skia decode (png's 64 MiB limit) after a header size check.
fn png(b: &[u8], max_pixels: u32) -> Option<Pixmap> {
    // Signature (8), IHDR length (4) and type (4), then width and height (BE).
    let be = |r: std::ops::Range<usize>| Some(u32::from_be_bytes(b.get(r)?.try_into().ok()?));
    if b.get(12..16)? != b"IHDR" || !fits(be(16..20)?, be(20..24)?, max_pixels) {
        return None;
    }
    Pixmap::decode_png(b).ok()
}

/// RGB24 and L8 to opaque RGBA; any other pixel format is a failure.
fn jpeg(b: &[u8], max_pixels: u32) -> Option<Pixmap> {
    let mut d = jpeg_decoder::Decoder::new(b);
    d.set_max_decoding_buffer_size(64 << 20);
    d.read_info().ok()?;
    let info = d.info()?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    if !fits(w, h, max_pixels) {
        return None;
    }
    let px = d.decode().ok()?;
    let rgba: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&l| [l, l, l, 255]).collect(),
        _ => return None,
    };
    Pixmap::from_vec(rgba, IntSize::from_wh(w, h)?)
}
