#![allow(clippy::unwrap_used, clippy::expect_used)]

use vbie_draw::decode;
use vbie_editor_core::svg_commands;
use vbie_format::{read_binary, read_json};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn mutate(&mut self, seed: &[u8], buf: &mut Vec<u8>) {
        buf.clear();
        buf.extend_from_slice(seed);
        if buf.is_empty() {
            return;
        }
        let ops = (self.next() % 4) + 1;
        for _ in 0..ops {
            let idx = (self.next() as usize) % buf.len();
            match self.next() % 3 {
                0 => buf[idx] ^= (self.next() as u8) | 1,
                1 => buf[idx] = self.next() as u8,
                _ => {
                    let new_len = ((self.next() as usize) % (buf.len() + 16)).max(1);
                    buf.truncate(new_len);
                }
            }
        }
    }
}

#[test]
fn hostile_fuzz_smoke_never_panics() {
    let json_seed = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/kitchen-sink.vbie.json"),
    )
    .unwrap();
    let bin_seed = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/bounce.vbie"),
    )
    .unwrap();
    let draw_seed = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/golden/contract/drawlist.bin"),
    )
    .unwrap();
    let svg_seed = b"<svg viewBox='0 0 100 100'><rect x='5' y='5' width='40' height='40' fill='#f00'/><path d='M0 0 C10 20 30 40 50 60 Z'/></svg>";

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut buf = Vec::new();
    for _ in 0..200 {
        rng.mutate(&bin_seed, &mut buf);
        let _ = read_binary(&buf);

        rng.mutate(&json_seed, &mut buf);
        let _ = read_json(&buf);

        rng.mutate(&draw_seed, &mut buf);
        let _ = decode(&buf);

        rng.mutate(svg_seed, &mut buf);
        if let Ok(s) = std::str::from_utf8(&buf) {
            let _ = svg_commands(s, "fuzz", 2, 1, [0.0, 0.0]);
        }
    }
}
