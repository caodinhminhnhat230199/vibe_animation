use crate::{Command, FillRule, Verb};
use std::fmt::Write;

/// Format a float with 3 decimals. Rule (shared with the TS and Dart runtimes):
/// `n = round_half_away_from_zero(v * 1000)`; `n == 0` prints `0.000` (never `-0.000`).
fn num(v: f32) -> String {
    let n = (f64::from(v) * 1000.0).round() as i64; // f64::round = half away from zero
    if n == 0 {
        return "0.000".to_string();
    }
    let a = n.unsigned_abs();
    format!(
        "{}{}.{:03}",
        if n < 0 { "-" } else { "" },
        a / 1000,
        a % 1000
    )
}

/// Text form of a command list; the golden-test format shared by every runtime.
pub fn debug_dump(commands: &[Command]) -> String {
    let mut out = String::new();
    // Writing to a String cannot fail, so the results are ignored.
    for cmd in commands {
        match cmd {
            Command::DefinePath { id, path } => {
                let _ = write!(out, "DEFINE_PATH {id}");
                let mut pts = path.points.iter();
                for verb in &path.verbs {
                    let n = match verb {
                        Verb::Move => {
                            out.push_str(" M");
                            1
                        }
                        Verb::Line => {
                            out.push_str(" L");
                            1
                        }
                        Verb::Cubic => {
                            out.push_str(" C");
                            3
                        }
                        Verb::Close => {
                            out.push_str(" Z");
                            0
                        }
                    };
                    for [x, y] in pts.by_ref().take(n) {
                        let _ = write!(out, " {} {}", num(*x), num(*y));
                    }
                }
            }
            Command::Save => out.push_str("SAVE"),
            Command::Restore => out.push_str("RESTORE"),
            Command::Transform(m) => {
                out.push_str("TRANSFORM");
                for v in m.0 {
                    let _ = write!(out, " {}", num(v));
                }
            }
            Command::FillSolid {
                path_id,
                argb,
                rule,
            } => {
                let rule = match rule {
                    FillRule::NonZero => "nonzero",
                    FillRule::EvenOdd => "evenodd",
                };
                let _ = write!(out, "FILL_SOLID {path_id} 0x{argb:08x} {rule}");
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mat2D, Path};

    #[test]
    fn debug_dump_sample() {
        let cmds = vec![
            Command::DefinePath {
                id: 1,
                path: Path::rect(100.0, 50.0),
            },
            Command::Save,
            Command::Transform(Mat2D([1.0, -0.0, 0.0, 1.0, 100.0, 40.0])),
            Command::FillSolid {
                path_id: 1,
                argb: 0xff3b5bdb,
                rule: FillRule::NonZero,
            },
            Command::Restore,
        ];
        let expected = "\
DEFINE_PATH 1 M -50.000 -25.000 L 50.000 -25.000 L 50.000 25.000 L -50.000 25.000 Z
SAVE
TRANSFORM 1.000 0.000 0.000 1.000 100.000 40.000
FILL_SOLID 1 0xff3b5bdb nonzero
RESTORE
";
        assert_eq!(debug_dump(&cmds), expected);
    }

    #[test]
    fn debug_dump_cubic_and_evenodd() {
        let path = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[0.0, 0.0], [1.0, 2.0], [3.0, 4.0], [5.0, 6.0]],
        };
        let cmds = vec![
            Command::DefinePath { id: 2, path },
            Command::FillSolid {
                path_id: 2,
                argb: 0x00000001,
                rule: FillRule::EvenOdd,
            },
        ];
        assert_eq!(
            debug_dump(&cmds),
            "DEFINE_PATH 2 M 0.000 0.000 C 1.000 2.000 3.000 4.000 5.000 6.000\nFILL_SOLID 2 0x00000001 evenodd\n"
        );
    }

    #[test]
    fn tiny_values_print_zero() {
        assert_eq!(num(-0.0004), "0.000");
        assert_eq!(num(-0.001), "-0.001");
    }

    #[test]
    fn num_matches_shared_vectors() {
        let vectors = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../fixtures/debug-num-vectors.txt"
        ));
        for line in vectors
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let (hex, want) = line.split_once(' ').unwrap();
            let v = f32::from_bits(u32::from_str_radix(hex, 16).unwrap());
            assert_eq!(num(v), want, "{hex}");
        }
    }
}
