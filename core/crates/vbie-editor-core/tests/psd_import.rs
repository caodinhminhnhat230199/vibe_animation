//! PSD import: layer order, position, masks and folders, and bounds on hostile files.
#![allow(clippy::unwrap_used)]

use vbie_editor_core::{Editor, PsdImportReport};
use vbie_format::Value;
use vbie_raster::Pixmap;
use vbie_schema::{props, types};

#[derive(Clone)]
struct TestLayer {
    name: &'static str,
    /// Top, left, bottom, right.
    rect: [i32; 4],
    color: [u8; 4],
    opacity: u8,
    flags: u8,
    clipping: u8,
    blend: &'static [u8; 4],
    section: u32,
    /// Rect, value inside, value outside, flags.
    mask: Option<([i32; 4], u8, u8, u8)>,
    compression: u16,
    /// Extra tagged blocks, written after an unpadded one-byte name.
    extra: Vec<u8>,
}

fn layer(name: &'static str, rect: [i32; 4], color: [u8; 4]) -> TestLayer {
    TestLayer {
        name,
        rect,
        color,
        opacity: 255,
        flags: 0,
        clipping: 0,
        blend: b"norm",
        section: 0,
        mask: None,
        compression: 1,
        extra: Vec::new(),
    }
}

fn folder(name: &'static str, section: u32) -> TestLayer {
    TestLayer {
        section,
        ..layer(name, [0; 4], [0; 4])
    }
}

fn block(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_be_bytes()[..], data].concat()
}

fn plane(rect: [i32; 4], value: u8, compression: u16) -> Vec<u8> {
    let (w, h) = ((rect[3] - rect[1]) as usize, (rect[2] - rect[0]) as usize);
    let mut out = compression.to_be_bytes().to_vec();
    if compression != 1 {
        out.extend(vec![value; w * h]);
        return out;
    }
    let mut row = Vec::new();
    let mut left = w;
    while left > 0 {
        let run = left.min(128);
        // A run of one is a literal, so both packet kinds are covered.
        row.extend(if run == 1 {
            [0, value]
        } else {
            [(257 - run) as u8, value]
        });
        left -= run;
    }
    for _ in 0..h {
        out.extend((row.len() as u16).to_be_bytes());
    }
    out.extend(row.repeat(h));
    out
}

fn psd(width: u32, height: u32, layers: &[TestLayer]) -> Vec<u8> {
    let mut info = (-(layers.len() as i16)).to_be_bytes().to_vec();
    let mut pixels: Vec<u8> = Vec::new();
    for l in layers {
        let mut planes: Vec<(i16, Vec<u8>)> = [(-1, 3), (0, 0), (1, 1), (2, 2)]
            .map(|(id, channel)| (id, plane(l.rect, l.color[channel], l.compression)))
            .to_vec();
        let mut mask = Vec::new();
        if let Some((rect, inside, outside, flags)) = l.mask {
            planes.push((-2, plane(rect, inside, 1)));
            mask.extend(rect.iter().flat_map(|v| v.to_be_bytes()));
            mask.extend([outside, flags]);
            // Density 51 of 255 and a 2 px feather.
            mask.extend(if flags & 16 != 0 {
                [&[3, 51][..], &2f64.to_be_bytes()].concat()
            } else {
                vec![0, 0]
            });
        }
        info.extend(l.rect.iter().flat_map(|v| v.to_be_bytes()));
        info.extend((planes.len() as u16).to_be_bytes());
        for (id, data) in &planes {
            info.extend(id.to_be_bytes());
            info.extend((data.len() as u32).to_be_bytes());
            pixels.extend(data);
        }
        info.extend(b"8BIM");
        info.extend(l.blend);
        info.extend([l.opacity, l.clipping, l.flags, 0]);
        let mut extra = block(&mask);
        extra.extend(block(&[]));
        extra.extend([1, b'?']);
        if l.extra.is_empty() {
            extra.extend([0, 0]);
        }
        extra.extend(&l.extra);
        let utf16: Vec<u16> = l.name.encode_utf16().collect();
        let mut unicode = (utf16.len() as u32).to_be_bytes().to_vec();
        unicode.extend(utf16.iter().flat_map(|u| u.to_be_bytes()));
        extra.extend(b"8BIMluni");
        extra.extend(block(&unicode));
        if l.section != 0 {
            extra.extend(b"8BIMlsct");
            extra.extend(block(&l.section.to_be_bytes()));
        }
        info.extend(block(&extra));
    }
    info.extend(pixels);
    let mut file = b"8BPS\0\x01\0\0\0\0\0\0\0\x04".to_vec();
    file.extend(height.to_be_bytes());
    file.extend(width.to_be_bytes());
    file.extend([0, 8, 0, 3]);
    file.extend(block(&[]));
    file.extend(block(&[]));
    file.extend(block(&block(&info)));
    file
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn import(bytes: &[u8]) -> (Editor, PsdImportReport) {
    let mut editor = Editor::new();
    let (_, report) = editor.import_psd(bytes, "Hero").unwrap();
    (editor, report)
}

fn error(bytes: &[u8]) -> String {
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let message = editor.import_psd(bytes, "Hero").unwrap_err().to_string();
    assert_eq!(editor.document(), &before);
    message
}

fn float(editor: &Editor, id: u32, key: u16) -> f32 {
    let object = editor.document().objects.iter().find(|o| o.id() == id);
    match object.unwrap().get(key) {
        Some(Value::Float(v)) => *v,
        None => 0.0,
        other => panic!("{other:?}"),
    }
}

/// The pixels stored for the layer at `index`.
fn stored(editor: &Editor, index: usize) -> Pixmap {
    let asset = editor
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::IMAGE_ASSET)
        .nth(index)
        .unwrap();
    let Some(Value::Bytes(png)) = asset.get(props::BYTES) else {
        panic!("no bytes");
    };
    Pixmap::decode_png(png).unwrap()
}

fn names(report: &PsdImportReport) -> Vec<&str> {
    report.layers.iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn imports_layers_in_place_bottom_first_as_one_undo_step() {
    let bytes = psd(
        100,
        50,
        &[
            layer("tóc sau", [0, 0, 50, 100], RED),
            layer("face", [10, 20, 30, 60], BLUE),
        ],
    );
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let (id, report) = editor.import_psd(&bytes, "Hero").unwrap();
    assert_eq!(names(&report), ["tóc sau", "face"]);
    assert_eq!((report.width, report.height), (100.0, 50.0));
    assert!(report.skipped.is_empty() && report.simplified.is_empty());
    let board = editor.active_artboard().unwrap();
    assert_eq!(
        float(&editor, id, props::X),
        (float(&editor, board, props::WIDTH) - 100.0) / 2.0
    );
    let face = &report.layers[1];
    assert_eq!(float(&editor, face.bone_id, props::X), 40.0);
    assert_eq!(float(&editor, face.bone_id, props::Y), 20.0);
    assert_eq!(float(&editor, face.image_id, props::WIDTH), 40.0);
    assert_eq!(float(&editor, face.image_id, props::HEIGHT), 20.0);
    let png = stored(&editor, 1);
    assert_eq!((png.width(), png.height()), (40, 20));
    assert_eq!(png.data()[..4], BLUE);

    assert!(editor.undo().unwrap());
    assert_eq!(editor.document(), &before);
    assert!(!editor.undo().unwrap());
}

#[test]
fn applies_masks_and_crops_to_the_visible_canvas() {
    let mut masked = layer("masked", [0, 0, 20, 20], RED);
    masked.mask = Some(([5, 5, 10, 15], 255, 0, 0));
    let mut disabled = masked.clone();
    disabled.mask = Some(([5, 5, 10, 15], 255, 0, 2));
    let mut relative = layer("relative", [10, 10, 30, 30], RED);
    relative.mask = Some(([15, 15, 20, 25], 255, 0, 1));
    let outside = layer("outside", [-10, -10, 10, 10], [255, 0, 0, 128]);
    let (editor, report) = import(&psd(40, 40, &[masked, disabled, relative, outside]));
    let size = |i| {
        let image = stored(&editor, i);
        (image.width(), image.height())
    };
    assert_eq!([size(0), size(1), size(2)], [(10, 5), (20, 20), (10, 5)]);
    let bone = |i: usize, key| float(&editor, report.layers[i].bone_id, key);
    assert_eq!((bone(0, props::X), bone(0, props::Y)), (10.0, 7.5));
    assert_eq!((bone(2, props::X), bone(2, props::Y)), (20.0, 17.5));
    assert_eq!(size(3), (10, 10));
    assert_eq!((bone(3, props::X), bone(3, props::Y)), (5.0, 5.0));
    assert_eq!(stored(&editor, 3).data()[..4], [128, 0, 0, 128]);
}

#[test]
fn flattens_folders_and_reports_what_it_left_out() {
    let mut faded = folder("group", 1);
    faded.opacity = 51;
    let mut hidden_folder = folder("alternates", 2);
    hidden_folder.flags = 2;
    let mut multiply = layer("shade", [0, 0, 4, 4], RED);
    multiply.blend = b"mul ";
    multiply.clipping = 1;
    let mut hidden = layer("hidden", [0, 0, 4, 4], RED);
    hidden.flags = 2;
    let (editor, report) = import(&psd(
        10,
        10,
        &[
            folder("</a>", 3),
            layer("in group", [0, 0, 4, 4], RED),
            folder("</b>", 3),
            layer("in hidden folder", [0, 0, 4, 4], RED),
            hidden_folder,
            faded,
            hidden,
            multiply,
            layer("empty", [0; 4], RED),
            layer("", [0, 0, 4, 4], BLUE),
        ],
    ));
    assert_eq!(names(&report), ["in group", "shade", "Layer 3"]);
    let opacity = float(&editor, report.layers[0].image_id, props::OPACITY);
    assert!((opacity - 0.2).abs() < 1e-6);
    let counts = |map: &std::collections::BTreeMap<&'static str, u32>| {
        map.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>()
    };
    assert_eq!(counts(&report.skipped), [("empty", 1), ("hidden", 2)]);
    assert_eq!(
        counts(&report.simplified),
        [("blendMode", 1), ("clipping", 1)]
    );
}

#[test]
fn applies_fill_opacity_and_mask_density_and_reports_the_rest() {
    let mut tagged = b"8BIMiOpa".to_vec();
    tagged.extend(block(&[51, 0, 0, 0]));
    tagged.extend(b"8BIMlfx2");
    tagged.extend(block(&[0; 4]));
    let mut filled = layer("filled", [0, 0, 4, 4], RED);
    filled.extra = tagged;
    let mut soft = layer("soft", [0, 0, 4, 4], RED);
    soft.mask = Some(([0, 0, 4, 2], 255, 0, 16));
    let mut masked = folder("masked", 1);
    masked.mask = Some(([0, 0, 1, 1], 255, 0, 0));
    masked.blend = b"mul ";
    let (editor, report) = import(&psd(
        10,
        10,
        &[
            filled,
            soft,
            folder("end", 3),
            layer("inner", [0, 0, 4, 4], RED),
            masked,
        ],
    ));
    assert_eq!(names(&report), ["filled", "soft", "inner"]);
    let opacity = float(&editor, report.layers[0].image_id, props::OPACITY);
    assert!((opacity - 0.2).abs() < 1e-6);
    let row: Vec<u8> = stored(&editor, 1).data()[..16]
        .chunks(4)
        .map(|p| p[3])
        .collect();
    assert_eq!(row, [255, 255, 204, 204]);
    let simplified: Vec<_> = report.simplified.into_iter().collect();
    assert_eq!(
        simplified,
        [
            ("blendMode", 1),
            ("effects", 1),
            ("feather", 1),
            ("folderMask", 1)
        ]
    );
}

#[test]
fn hidden_layers_and_empty_margins_do_not_use_the_pixel_limits() {
    let mut sketch = layer("sketch", [0, 0, 5000, 4000], RED);
    sketch.flags = 2;
    // Canvas-size records whose masks leave a few pixels, as some writers save every layer.
    let mut sparse = layer("sparse", [0, 0, 1000, 1000], RED);
    sparse.mask = Some(([0, 0, 10, 10], 255, 0, 0));
    let mut layers = vec![sparse; 20];
    layers.push(sketch);
    let (editor, report) = import(&psd(320, 320, &layers));
    assert_eq!(report.layers.len(), 20);
    assert!(report.simplified.is_empty());
    assert_eq!(stored(&editor, 0).width(), 10);
}

#[test]
fn scales_large_art_to_the_artboard_and_keeps_retina_pixels() {
    let mut raw = layer("body", [0, 0, 4000, 2000], RED);
    raw.compression = 0;
    let (editor, report) = import(&psd(2000, 4000, &[raw]));
    let board = editor.active_artboard().unwrap();
    let fit = float(&editor, board, props::HEIGHT) * 0.8;
    assert!((report.height - fit).abs() < 0.01);
    let image = report.layers[0].image_id;
    assert!((float(&editor, image, props::HEIGHT) - fit).abs() < 0.01);
    assert_eq!(stored(&editor, 0).height(), (fit * 2.0).ceil() as u32);
}

#[test]
fn an_imported_layer_takes_a_bend_mesh() {
    let (mut editor, report) = import(&psd(80, 40, &[layer("arm", [5, 5, 25, 75], RED)]));
    let arm = &report.layers[0];
    let args = serde_json::json!({
        "imageId": arm.image_id, "boneIds": [arm.bone_id], "density": "low"
    });
    vbie_editor_core::tools::call_tool(&mut editor, "mesh_image_part", &args, &[]).unwrap();
    assert!(
        editor
            .document()
            .objects
            .iter()
            .any(|o| o.type_key == types::MESH)
    );
}

#[test]
fn refuses_other_formats_and_hostile_files() {
    let good = psd(10, 10, &[layer("a", [0, 0, 8, 8], RED)]);
    assert!(error(b"\x89PNG\r\n\x1a\n").contains("choose a PSD"));
    let patched = |at: usize, value: &[u8]| {
        let mut bytes = good.clone();
        bytes[at..at + value.len()].copy_from_slice(value);
        bytes
    };
    assert!(error(&patched(4, &[0, 2])).contains("PSB"));
    assert!(error(&patched(14, &8193u32.to_be_bytes())).contains("8192"));
    assert!(error(&patched(22, &[0, 16])).contains("8 bits"));
    assert!(error(&patched(24, &[0, 4])).contains("RGB"));
    assert!(error(&psd(10, 10, &[])).contains("no visible layers"));

    let mut zip = layer("zip", [0, 0, 8, 8], RED);
    zip.compression = 2;
    assert!(error(&psd(10, 10, &[zip])).contains("ZIP"));

    let many = vec![layer("a", [0, 0, 1, 1], RED); 65];
    assert!(error(&psd(10, 10, &many)).contains("64 visible"));
    let many = vec![layer("a", [0; 4], RED); 513];
    assert!(error(&psd(10, 10, &many)).contains("512"));

    // Declared sizes far beyond the data: refused without allocating them.
    let rect_at = 26 + 4 + 4 + 4 + 4 + 2;
    let huge = |side: i32| {
        patched(
            rect_at + 8,
            &[side.to_be_bytes(), side.to_be_bytes()].concat(),
        )
    };
    assert!(error(&huge(i32::MAX)).contains("16 megapixels"));
    assert!(error(&huge(4096)).contains("damaged"));
    // Photoshop writes negative sizes for some empty layers.
    assert!(error(&huge(-1)).contains("no visible layers"));

    // Every prefix fails cleanly.
    for len in 0..good.len() {
        error(&good[..len]);
    }
}

/// Written by psd-tools 1.27.0, the library See-through saves its layers with.
#[test]
fn draws_a_psd_tools_file_in_the_files_stacking_order() {
    let (mut editor, report) = import(include_bytes!("psd/character.psd"));
    assert_eq!(
        names(&report),
        ["back hair", "topwear", "face", "eyes", "front hair"]
    );
    let board = editor.active_artboard().unwrap();
    let [w, h] = [props::WIDTH, props::HEIGHT].map(|key| float(&editor, board, key));
    let png = editor.render_frame(None, 0.0, w as u32, h as u32).unwrap();
    let frame = Pixmap::decode_png(&png).unwrap();
    let [left, top] = [(w - 200.0) / 2.0, (h - 300.0) / 2.0];
    let at = |x: f32, y: f32| {
        let pixel = frame.pixel((left + x) as u32, (top + y) as u32).unwrap();
        [pixel.red(), pixel.green(), pixel.blue()]
    };
    assert_eq!(at(100.0, 120.0), [255, 220, 190]); // face over back hair
    assert_eq!(at(81.0, 91.0), [20, 20, 60]); // eyes over face
    assert_eq!(at(100.0, 250.0), [40, 90, 200]);
    // The fringe is translucent (alpha 200): it mixes with the face below it.
    let fringe = at(100.0, 60.0);
    for (got, want) in fringe.into_iter().zip([173u8, 119, 80]) {
        assert!(got.abs_diff(want) <= 2, "{fringe:?}");
    }
}

#[test]
fn shrinks_noisy_layers_to_the_image_budget() {
    // Noise does not compress: two imports leave the third one too little of the 8 MiB.
    const SIDE: i32 = 1000;
    let mut noisy = layer("noise", [0, 0, SIDE, SIDE], RED);
    noisy.compression = 0;
    let mut bytes = psd(SIDE as u32, SIDE as u32, &[noisy]);
    let mut state = 1u32;
    let plane = (SIDE * SIDE) as usize + 2;
    let colors = bytes.len() - 3 * plane;
    for (at, byte) in bytes[colors..].iter_mut().enumerate() {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        if at % plane >= 2 {
            *byte = (state >> 24) as u8;
        }
    }
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let grow = [props::WIDTH, props::HEIGHT].map(|key| {
        let key = vbie_schema::prop_def(key).unwrap().name;
        serde_json::json!({ "op": "set", "id": board, "key": key, "value": 1250.0 })
    });
    let commands = vbie_editor_core::parse_commands(&serde_json::json!(grow).to_string()).unwrap();
    editor.apply(&commands).unwrap();
    for reduced in [None, None, Some(&1)] {
        let (_, report) = editor.import_psd(&bytes, "Noise").unwrap();
        assert!((report.width - 1000.0).abs() < 0.01);
        assert_eq!(report.simplified.get("resolution"), reduced);
    }
    let used: usize = editor
        .document()
        .objects
        .iter()
        .filter_map(|o| match o.get(props::BYTES) {
            Some(Value::Bytes(png)) => Some(png.len()),
            _ => None,
        })
        .sum();
    assert!((6 << 20..=8 << 20).contains(&used), "{used}");
    assert_eq!(stored(&editor, 1).width(), 1000);
    let side = stored(&editor, 2).width();
    assert!((400..1000).contains(&side), "{side}");
    let error = editor.import_psd(&bytes, "Noise").unwrap_err();
    assert!(error.to_string().contains("image budget"), "{error}");
}
