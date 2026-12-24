//! Bounded reader for the layers of an 8-bit RGB PSD file (Adobe Photoshop File Formats Specification).
//!
//! `parse` reads the records only. `Layer::decode` unpacks one layer at a time, so a caller never holds every
//! full-size layer at once.

mod decode;

use std::collections::BTreeSet;

use crate::EditError;
use vbie_raster::Pixmap;

pub const MAX_PSD_BYTES: usize = 64 * 1024 * 1024;
const MAX_CANVAS_SIDE: u32 = 8192;
const MAX_RECORDS: usize = 512;
const MAX_CHANNELS: usize = 56;
const MAX_PLANE_PIXELS: usize = 16 * 1024 * 1024;
/// Pixels one file may unpack: PackBits expands up to 64 times, so the file size alone is no bound.
const MAX_TOTAL_PIXELS: usize = 128 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 128;

pub(crate) struct Psd<'a> {
    pub width: u32,
    pub height: u32,
    /// Bottom layer first, folders flattened.
    pub layers: Vec<Layer<'a>>,
}

pub(crate) struct Layer<'a> {
    pub name: String,
    /// The layer or a folder around it is hidden.
    pub hidden: bool,
    /// `0..=1`, multiplied by the opacity of the folders around it.
    pub opacity: f32,
    /// Features the import cannot apply, the folders' own included: keys of `PsdImportReport::simplified`.
    pub dropped: BTreeSet<&'static str>,
    rect: Rect,
    channels: Vec<(i16, &'a [u8])>,
    mask: Option<Mask>,
}

pub(crate) struct DecodedLayer {
    pub image: Pixmap,
    /// Top-left corner on the canvas.
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy)]
struct Rect {
    top: i32,
    left: i32,
    width: usize,
    height: usize,
}

struct Mask {
    rect: Rect,
    outside: u8,
    /// How strongly the mask hides: 255 fully, 0 not at all.
    density: u8,
}

struct Reader<'a>(&'a [u8]);

pub(crate) fn bad(message: &str) -> EditError {
    EditError::BadPsd(message.into())
}

fn truncated() -> EditError {
    bad("the file is damaged or cut short")
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], EditError> {
        let (head, tail) = self.0.split_at_checked(len).ok_or_else(truncated)?;
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], EditError> {
        let (head, tail) = self.0.split_first_chunk::<N>().ok_or_else(truncated)?;
        self.0 = tail;
        Ok(*head)
    }

    fn u8(&mut self) -> Result<u8, EditError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, EditError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn i16(&mut self) -> Result<i16, EditError> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, EditError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    /// The block behind a 32-bit length.
    fn block(&mut self) -> Result<Reader<'a>, EditError> {
        let len = self.u32()? as usize;
        Ok(Reader(self.take(len)?))
    }

    fn rect(&mut self) -> Result<Rect, EditError> {
        let [top, left, bottom, right] = [self.u32()?, self.u32()?, self.u32()?, self.u32()?]
            .map(|edge| i64::from(edge.cast_signed()));
        // Photoshop writes a negative size for some empty layers.
        let size =
            |from: i64, to: i64| usize::try_from((to - from).max(0)).map_err(|_| truncated());
        Ok(Rect {
            top: top as i32,
            left: left as i32,
            width: size(left, right)?,
            height: size(top, bottom)?,
        })
    }
}

impl Rect {
    fn pixels(self) -> Result<usize, EditError> {
        self.width
            .checked_mul(self.height)
            .filter(|pixels| *pixels <= MAX_PLANE_PIXELS)
            .ok_or_else(|| bad("a PSD layer is over 16 megapixels"))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Layer,
    Folder,
    /// Closes a folder: the record below the folder's lowest layer.
    FolderEnd,
}

struct Record {
    name: String,
    section: Section,
    hidden: bool,
    opacity: f32,
    dropped: BTreeSet<&'static str>,
    rect: Rect,
    channels: Vec<(i16, usize)>,
    mask: Option<Mask>,
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Psd<'_>, EditError> {
    if bytes.len() > MAX_PSD_BYTES {
        return Err(bad("the PSD file is over 64 MiB"));
    }
    let mut file = Reader(bytes);
    if file.take(4).ok() != Some(b"8BPS") {
        return Err(bad("choose a PSD file"));
    }
    if file.u16()? != 1 {
        return Err(bad("large PSB documents are not supported; save as PSD"));
    }
    file.take(6 + 2)?;
    let (height, width) = (file.u32()?, file.u32()?);
    let (depth, mode) = (file.u16()?, file.u16()?);
    if width == 0 || height == 0 || width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE {
        return Err(bad("the PSD canvas must be 1 to 8192 pixels per side"));
    }
    if depth != 8 || mode != 3 {
        return Err(bad("save the PSD as RGB with 8 bits per channel"));
    }
    file.block()?; // color mode data
    file.block()?; // image resources
    let mut info = file.block()?;
    let mut info = if info.0.is_empty() {
        info
    } else {
        info.block()?
    };
    if info.0.is_empty() {
        return Err(bad("the PSD has no layers"));
    }
    // A negative count only marks the merged image's first alpha channel as transparency.
    let count = usize::from(info.i16()?.unsigned_abs());
    if count > MAX_RECORDS {
        return Err(bad("the PSD has more than 512 layers"));
    }
    let records = (0..count)
        .map(|_| record(&mut info))
        .collect::<Result<Vec<_>, _>>()?;
    let mut layers = Vec::with_capacity(records.len());
    for record in records {
        let channels = record
            .channels
            .iter()
            .map(|&(id, len)| Ok((id, info.take(len)?)))
            .collect::<Result<Vec<_>, EditError>>()?;
        layers.push((
            record.section,
            Layer {
                name: record.name,
                hidden: record.hidden,
                opacity: record.opacity,
                dropped: record.dropped,
                rect: record.rect,
                channels,
                mask: record.mask,
            },
        ));
    }
    let layers = flatten(layers);
    let mut total = 0usize;
    for layer in layers.iter().filter(|layer| !layer.hidden) {
        total += layer.rect.pixels()?;
        total += layer.mask.as_ref().map_or(Ok(0), |m| m.rect.pixels())?;
        if total > MAX_TOTAL_PIXELS {
            return Err(bad("the PSD layers are over 128 megapixels together"));
        }
    }
    Ok(Psd {
        width,
        height,
        layers,
    })
}

/// Drops the folder records and hands their visibility, opacity and dropped features down. A folder's own record
/// comes after (above) its layers, so this walks from the top.
fn flatten(records: Vec<(Section, Layer<'_>)>) -> Vec<Layer<'_>> {
    let mut folders: Vec<(bool, f32, BTreeSet<&'static str>)> = Vec::new();
    let mut layers = Vec::with_capacity(records.len());
    for (section, mut layer) in records.into_iter().rev() {
        if section == Section::FolderEnd {
            folders.pop();
            continue;
        }
        if let Some((hidden, opacity, dropped)) = folders.last() {
            layer.hidden |= hidden;
            layer.opacity *= opacity;
            layer.dropped.extend(dropped);
        }
        if section == Section::Layer {
            layers.push(layer);
        } else {
            if layer.mask.is_some() {
                layer.dropped.insert("folderMask");
            }
            folders.push((layer.hidden, layer.opacity, layer.dropped));
        }
    }
    layers.reverse();
    layers
}

/// The mask of a layer record and whether it is feathered. `None` when absent or disabled.
fn mask(mut data: Reader<'_>) -> Result<Option<(Mask, bool)>, EditError> {
    if data.0.len() < 18 {
        return Ok(None);
    }
    // Canvas coordinates. The specification has a "relative to layer" flag, but GIMP and psd-tools read the
    // rectangle this way whatever the flag says.
    let rect = data.rect()?;
    let (outside, flags) = (data.u8()?, data.u8()?);
    let (mut density, mut feathered) = (255, false);
    if flags & 16 != 0 {
        let parameters = data.u8()?;
        if parameters & 1 != 0 {
            density = data.u8()?;
        }
        if parameters & 2 != 0 {
            feathered = f64::from_be_bytes(data.array()?) > 0.0;
        }
    }
    let mask = Mask {
        rect,
        outside,
        density,
    };
    Ok((flags & 2 == 0).then_some((mask, feathered)))
}

fn record(info: &mut Reader<'_>) -> Result<Record, EditError> {
    let rect = info.rect()?;
    let count = usize::from(info.u16()?);
    if count > MAX_CHANNELS {
        return Err(truncated());
    }
    let channels = (0..count)
        .map(|_| Ok((info.i16()?, info.u32()? as usize)))
        .collect::<Result<Vec<_>, EditError>>()?;
    if info.take(4)? != b"8BIM" {
        return Err(truncated());
    }
    let mut dropped = BTreeSet::new();
    if !matches!(info.take(4)?, b"norm" | b"pass") {
        dropped.insert("blendMode");
    }
    let mut opacity = f32::from(info.u8()?) / 255.0;
    if info.u8()? != 0 {
        dropped.insert("clipping");
    }
    let hidden = info.u8()? & 2 != 0;
    info.u8()?;

    let mut extra = info.block()?;
    let mask = mask(extra.block()?)?.map(|(mask, feathered)| {
        if feathered {
            dropped.insert("feather");
        }
        mask
    });
    extra.block()?; // blending ranges
    let len = usize::from(extra.u8()?);
    let mut name = String::from_utf8_lossy(extra.take(len)?).into_owned();

    let mut section = Section::Layer;
    // Some writers do not pad the name or the blocks, so look for the next signature instead of trusting the offset.
    while let Some(at) = extra
        .0
        .windows(4)
        .position(|four| matches!(four, b"8BIM" | b"8B64"))
    {
        extra.take(at + 4)?;
        let key = extra.take(4)?;
        let mut data = extra.block()?;
        match key {
            b"iOpa" => opacity *= f32::from(data.u8()?) / 255.0,
            b"lfx2" | b"lmfx" | b"lrFX" => {
                dropped.insert("effects");
            }
            b"luni" => name = unicode_name(&mut data)?,
            b"lsct" | b"lsdk" => {
                section = match data.u32()? {
                    1 | 2 => Section::Folder,
                    3 => Section::FolderEnd,
                    _ => Section::Layer,
                }
            }
            _ => {}
        }
    }
    let name: String = name
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    Ok(Record {
        name,
        section,
        hidden,
        opacity,
        dropped,
        rect,
        channels,
        mask,
    })
}

fn unicode_name(data: &mut Reader<'_>) -> Result<String, EditError> {
    let units = data.u32()? as usize;
    let text = data.take(units.checked_mul(2).ok_or_else(truncated)?)?;
    let units = text
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_be_bytes(*b));
    Ok(char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect())
}
