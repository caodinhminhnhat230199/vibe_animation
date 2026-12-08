mod emit;
mod registry;

use std::{fs, path::Path, process::Command, process::ExitCode};

fn run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let read = root.join("spec/registry.json");
    let json = fs::read_to_string(&read).map_err(|e| format!("{}: {e}", read.display()))?;
    let reg = registry::load(&json)?;
    let rust = root.join("core/crates/vbie-schema/src/generated.rs");
    let outs = [
        (rust.clone(), emit::rust(&reg)),
        (
            root.join("runtimes/web/src/generated/schema.ts"),
            emit::ts(&reg),
        ),
        (
            root.join("runtimes/flutter/lib/src/generated/schema.dart"),
            emit::dart(&reg),
        ),
    ];
    for (path, text) in &outs {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let status = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(&rust)
        .status()
        .map_err(|e| format!("rustfmt: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("rustfmt failed".into())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vbie-codegen: {e}");
            ExitCode::FAILURE
        }
    }
}
