//! Run explicitly in release mode to measure the preview rebuild optimization.

use std::time::{Duration, Instant};
use vbie_editor_core::{Command, Editor, Key, ShapeKind};

#[test]
#[ignore = "run explicitly on an idle machine in release mode"]
fn incremental_scrub_300_nodes_meets_budget() {
    assert!(
        !std::hint::black_box(cfg!(debug_assertions)),
        "run with --release"
    );
    let mut editor = Editor::new();
    let shapes: Vec<_> = (0..300)
        .map(|index| Command::AddShape {
            parent_id: 1,
            kind: ShapeKind::Rect,
            rect: [
                (index % 20) as f32 * 18.0,
                (index / 20) as f32 * 18.0,
                12.0,
                12.0,
            ],
            index: None,
        })
        .collect();
    let id = editor.apply(&shapes).unwrap()[0];
    let frame = |editor: &mut Editor, step: u32, rebuild: bool| {
        editor
            .apply(&[Command::Set {
                id,
                key: Key::Name("x".into()),
                value: serde_json::json!(step % 100),
            }])
            .unwrap();
        if rebuild {
            editor.invalidate_draw();
        }
        std::hint::black_box(editor.draw(None, 0.0).unwrap());
    };
    let measure = |editor: &mut Editor, rebuild: bool| {
        editor.begin().unwrap();
        editor.draw(None, 0.0).unwrap();
        for step in 1..=50 {
            frame(editor, step, rebuild);
        }
        let start = Instant::now();
        for step in 51..=450 {
            frame(editor, step, rebuild);
        }
        let average = start.elapsed() / 400;
        editor.rollback().unwrap();
        average
    };

    let incremental = (0..3).map(|_| measure(&mut editor, false)).min().unwrap();
    let rebuild = (0..3).map(|_| measure(&mut editor, true)).min().unwrap();
    println!("300 nodes: {incremental:?} incremental vs {rebuild:?} forced rebuild");
    assert!(incremental < Duration::from_millis(1));
    assert!(rebuild >= incremental * 3);
}
