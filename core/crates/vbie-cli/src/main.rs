//! `vbie` command line tool: validate, convert, dump and render animation files, import SVG.

use std::io::Read;
use std::process::ExitCode;
use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_editor_core::{Command, Editor, Key};
use vbie_format::{FormatError, LoadReport, MAX_BYTES, from_bytes, write_binary, write_json};
use vbie_raster::{MAX_SIDE, render};
use vbie_runtime::{File, Fit, Instance, Viewport};

mod codegen_types;
mod mcp;

const USAGE: &str = "usage: vbie validate <file> | convert <in> <out> | dump <file> --time <s> [--size WxH] | render-png <file> --time <s> --size WxH --out <png> | import-svg <in.svg> <out.vbie.json> | codegen-types <file> --lang ts|dart [--out <path>] | mcp [--file <input>] [--save <output>]";

enum Failure {
    Usage,
    Error(String),
}

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Error(e.to_string())
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(Failure::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<String, Failure> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["validate", path] => {
            let bytes = read(path)?;
            let (doc, report) = from_bytes(&bytes)?;
            warn(&report);
            let file = File::from_bytes(&bytes)?;
            let rejected = file.rejected_images();
            if rejected > 0 {
                eprintln!(
                    "warning: {rejected} image assets rejected (unreadable header or a side over 4096 px)"
                );
            }
            let rejected = file.rejected_events();
            if rejected > 0 {
                eprintln!(
                    "warning: {rejected} events dropped (name over 1 KiB or payload over 64 KiB)"
                );
            }
            let v = report.source_version;
            Ok(format!(
                "ok: {} objects, format {}.{}\n",
                doc.objects.len(),
                v.major,
                v.minor
            ))
        }
        ["convert", input, output] => {
            let to_json = if output.ends_with(".json") {
                true
            } else if output.ends_with(".vbie") {
                false
            } else {
                return Err(Failure::Usage);
            };
            let (doc, report) = from_bytes(&read(input)?)?;
            warn(&report);
            let bytes = if to_json {
                write_json(&doc).into_bytes()
            } else {
                write_binary(&doc)
            };
            std::fs::write(output, bytes)?;
            Ok(String::new())
        }
        ["dump", path, "--time", time] => dump(path, time, None),
        ["dump", path, "--time", time, "--size", size] => dump(path, time, Some(size)),
        [
            "render-png",
            path,
            "--time",
            time,
            "--size",
            size,
            "--out",
            out,
        ] => render_png(path, time, size, out),
        ["import-svg", input, output] => import_svg(input, output),
        ["codegen-types", input, "--lang", lang] => {
            let (doc, report) = from_bytes(&read(input)?)?;
            warn(&report);
            let stem = std::path::Path::new(input).file_stem().map_or_else(
                || "VbieDocument".to_owned(),
                |s| s.to_string_lossy().into_owned(),
            );
            let stem = stem.strip_suffix(".vbie").unwrap_or(&stem);
            codegen_types::generate(&doc, stem, lang).map_err(|_| Failure::Usage)
        }
        ["codegen-types", input, "--lang", lang, "--out", out] => {
            let (doc, report) = from_bytes(&read(input)?)?;
            warn(&report);
            let stem = std::path::Path::new(input).file_stem().map_or_else(
                || "VbieDocument".to_owned(),
                |s| s.to_string_lossy().into_owned(),
            );
            let stem = stem.strip_suffix(".vbie").unwrap_or(&stem);
            let code = codegen_types::generate(&doc, stem, lang).map_err(|_| Failure::Usage)?;
            std::fs::write(out, code)?;
            Ok(String::new())
        }
        ["mcp", options @ ..] => {
            mcp::run(options)?;
            Ok(String::new())
        }
        _ => Err(Failure::Usage),
    }
}

/// A new document whose artboard is named after the file stem and sized to the SVG.
fn import_svg(input: &str, output: &str) -> Result<String, Failure> {
    let svg = String::from_utf8(read(input)?)?;
    let stem = std::path::Path::new(input)
        .file_stem()
        .map_or_else(|| "SVG".into(), |s| s.to_string_lossy());
    let mut editor = Editor::new();
    let (_, report) = editor.import_svg(&svg, &stem, [0.0, 0.0])?;
    let set = |key: &str, value: serde_json::Value| Command::Set {
        id: 1,
        key: Key::Name(key.into()),
        value,
    };
    editor.apply(&[
        set("name", stem.as_ref().into()),
        set("width", report.width.into()),
        set("height", report.height.into()),
    ])?;
    std::fs::write(output, editor.save_json())?;
    for (key, n) in &report.skipped {
        eprintln!("warning: skipped {n} {key}");
    }
    Ok(String::new())
}

/// Reads at most `MAX_BYTES + 1` bytes, so a huge file or an endless stream is refused
/// without being loaded.
fn read(path: &str) -> Result<Vec<u8>, Failure> {
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_BYTES as u64 {
        return Err(FormatError::TooLarge {
            bytes: usize::try_from(len).unwrap_or(usize::MAX),
        }
        .into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn warn(r: &LoadReport) {
    for (n, what) in [
        (r.unknown_types, "unknown types skipped"),
        (r.unknown_properties, "unknown properties skipped"),
        (r.dropped_objects, "orphaned objects dropped"),
    ] {
        if n > 0 {
            eprintln!("warning: {n} {what}");
        }
    }
}

fn dump(path: &str, time: &str, size: Option<&str>) -> Result<String, Failure> {
    let size = match size {
        Some(s) => {
            let dim = |v: &str| v.parse::<f32>().ok().filter(|d| d.is_finite() && *d > 0.0);
            Some(parse_size(s, dim)?)
        }
        None => None,
    };
    let enc = draw(path, time, size)?;
    Ok(debug_dump(&decode(enc.as_bytes())?))
}

fn render_png(path: &str, time: &str, size: &str, out: &str) -> Result<String, Failure> {
    let dim = |v: &str| v.parse::<u32>().ok().filter(|d| (1..=MAX_SIDE).contains(d));
    let (w, h) = parse_size(size, dim)?;
    let enc = draw(path, time, Some((w as f32, h as f32)))?;
    std::fs::write(out, render(enc.as_bytes(), w, h)?.encode_png()?)?;
    Ok(String::new())
}

/// `WxH`, each side accepted by `dim`, else usage.
fn parse_size<T>(s: &str, dim: impl Fn(&str) -> Option<T>) -> Result<(T, T), Failure> {
    let (w, h) = s.split_once('x').ok_or(Failure::Usage)?;
    Ok((dim(w).ok_or(Failure::Usage)?, dim(h).ok_or(Failure::Usage)?))
}

/// A fresh instance advanced by `time`, drawn once at `size` (default: the
/// first artboard's size) with `Fit::Contain`.
fn draw(path: &str, time: &str, size: Option<(f32, f32)>) -> Result<Encoder, Failure> {
    let time: f32 = time
        .parse()
        .ok()
        .filter(|t: &f32| t.is_finite())
        .ok_or(Failure::Usage)?;
    let file = Arc::new(File::from_bytes(&read(path)?)?);
    let (width, height) = size.or_else(|| file.artboard_size(0)).unwrap_or((0.0, 0.0));
    let mut inst = Instance::new(file, None, None)?;
    inst.advance(time);
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width,
            height,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    Ok(enc)
}
