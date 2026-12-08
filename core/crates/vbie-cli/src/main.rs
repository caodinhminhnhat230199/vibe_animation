//! `vbie` command line tool: validate, convert and dump animation files.

use std::io::Read;
use std::process::ExitCode;
use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_format::{FormatError, LoadReport, MAX_BYTES, from_bytes, write_binary, write_json};
use vbie_runtime::{File, Fit, Instance, Viewport};

const USAGE: &str =
    "usage: vbie validate <file> | convert <in> <out> | dump <file> --time <s> [--size WxH]";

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
    match args[..] {
        ["validate", path] => {
            let (doc, report) = from_bytes(&read(path)?)?;
            warn(&report);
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
        _ => Err(Failure::Usage),
    }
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
    let time: f32 = time
        .parse()
        .ok()
        .filter(|t: &f32| t.is_finite())
        .ok_or(Failure::Usage)?;
    let size = match size {
        Some(s) => {
            let (w, h) = s.split_once('x').ok_or(Failure::Usage)?;
            let dim = |v: &str| v.parse::<f32>().ok().filter(|d| d.is_finite() && *d > 0.0);
            Some((dim(w).ok_or(Failure::Usage)?, dim(h).ok_or(Failure::Usage)?))
        }
        None => None,
    };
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
    Ok(debug_dump(&decode(enc.as_bytes())?))
}
