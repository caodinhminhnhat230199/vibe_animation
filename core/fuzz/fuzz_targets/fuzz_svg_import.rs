#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(svg) = std::str::from_utf8(data) {
        let _ = vbie_editor_core::svg_commands(svg, "fuzz", 2, 1, [0.0, 0.0]);
    }
});
