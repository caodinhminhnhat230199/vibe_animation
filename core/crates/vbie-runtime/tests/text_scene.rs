use std::sync::Arc;

use vbie_draw::{Command, Encoder, FillRule, decode};
use vbie_format::{Document, Object, Property, Value, Version};
use vbie_runtime::{File, Fit, Instance, PointerKind, Viewport};
use vbie_schema::{
    BlendMode, ListenerEvent, MaskMode, TextAlign, TextOverflow, TextWrap, props, types,
};

fn roboto_bytes() -> Vec<u8> {
    include_bytes!("../../../../fixtures/fonts/Roboto-Regular.ttf").to_vec()
}

fn prop(key: u16, value: Value) -> Property {
    Property { key, value }
}

fn obj(type_key: u16, properties: Vec<Property>) -> Object {
    Object {
        type_key,
        properties,
    }
}

fn doc_with(objects: Vec<Object>) -> Document {
    Document {
        min_runtime: Version { major: 1, minor: 2 },
        objects,
    }
}

fn basic_text_doc(overflow: TextOverflow, extra: Vec<Object>) -> Document {
    let mut objs = vec![
        obj(
            types::ARTBOARD,
            vec![
                prop(props::ID, Value::Id(1)),
                prop(props::NAME, Value::String("Main".into())),
                prop(props::WIDTH, Value::Float(300.0)),
                prop(props::HEIGHT, Value::Float(200.0)),
            ],
        ),
        obj(
            types::FONT_ASSET,
            vec![
                prop(props::ID, Value::Id(2)),
                prop(props::NAME, Value::String("Roboto".into())),
                prop(props::BYTES, Value::Bytes(roboto_bytes())),
            ],
        ),
        obj(
            types::TEXT,
            vec![
                prop(props::ID, Value::Id(3)),
                prop(props::PARENT_ID, Value::Id(1)),
                prop(props::NAME, Value::String("Title".into())),
                prop(props::X, Value::Float(150.0)),
                prop(props::Y, Value::Float(100.0)),
                prop(props::WIDTH, Value::Float(200.0)),
                prop(props::HEIGHT, Value::Float(80.0)),
                prop(props::ALIGN, Value::Enum(TextAlign::Center as u32)),
                prop(props::WRAP, Value::Enum(TextWrap::Wrap as u32)),
                prop(props::OVERFLOW, Value::Enum(overflow as u32)),
                prop(props::LINE_HEIGHT, Value::Float(1.25)),
                prop(props::LETTER_SPACING, Value::Float(0.0)),
            ],
        ),
        obj(
            types::TEXT_RUN,
            vec![
                prop(props::ID, Value::Id(4)),
                prop(props::PARENT_ID, Value::Id(3)),
                prop(props::NAME, Value::String("head".into())),
                prop(props::TEXT, Value::String("Hello ".into())),
                prop(props::FONT_ID, Value::Id(2)),
                prop(props::FONT_SIZE, Value::Float(28.0)),
                prop(props::COLOR, Value::Color(0xFFFF0000)),
            ],
        ),
        obj(
            types::TEXT_RUN,
            vec![
                prop(props::ID, Value::Id(5)),
                prop(props::PARENT_ID, Value::Id(3)),
                prop(props::NAME, Value::String("tail".into())),
                prop(props::TEXT, Value::String("vbie".into())),
                prop(props::FONT_ID, Value::Id(2)),
                prop(props::FONT_SIZE, Value::Float(24.0)),
                prop(props::COLOR, Value::Color(0xFF00AAFF)),
            ],
        ),
    ];
    objs.extend(extra);
    doc_with(objs)
}

fn draw(inst: &mut Instance) -> Vec<Command> {
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width: 300.0,
            height: 200.0,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    let Ok(cmds) = decode(enc.as_bytes()) else {
        panic!("draw list must decode cleanly");
    };
    cmds
}

#[test]
fn text_emits_glyph_paths_clip_and_layer_for_multi_run() {
    let mut doc = basic_text_doc(TextOverflow::Clip, vec![]);
    if let Some(t) = doc.objects.iter_mut().find(|o| o.type_key == types::TEXT) {
        t.properties.push(prop(props::OPACITY, Value::Float(0.5)));
        t.properties.push(prop(
            props::BLEND_MODE,
            Value::Enum(BlendMode::Multiply as u32),
        ));
    }
    let file = Arc::new(File::from_document(&doc));
    assert_eq!(file.rejected_fonts(), 0);
    let mut inst = match Instance::new(file, None, None) {
        Ok(i) => i,
        Err(e) => panic!("instance failed: {e}"),
    };
    let cmds = draw(&mut inst);
    let define_count = cmds
        .iter()
        .filter(|c| matches!(c, Command::DefinePath { .. }))
        .count();
    assert_eq!(define_count, 3); // 2 text runs + 1 clip rect

    // Verify exact emission sequence for Text node: Save -> Transform -> ClipPath -> LayerBegin -> FillSolid* -> LayerEnd -> Restore.
    let node_ops: Vec<&str> = cmds
        .iter()
        .skip_while(|c| !matches!(c, Command::Transform { .. }))
        .skip(1) // skip outer artboard fit Transform
        .filter_map(|c| match c {
            Command::Save => Some("Save"),
            Command::Transform { .. } => Some("Transform"),
            Command::ClipPath { .. } => Some("ClipPath"),
            Command::LayerBegin { opacity, blend } => {
                assert!((*opacity - 0.5).abs() < 1e-4);
                assert_eq!(*blend, vbie_draw::BlendMode::Multiply);
                Some("LayerBegin")
            }
            Command::FillSolid {
                argb,
                rule: FillRule::NonZero,
                ..
            } => {
                assert!(*argb == 0xFFFF0000 || *argb == 0xFF00AAFF);
                Some("FillSolid")
            }
            Command::LayerEnd => Some("LayerEnd"),
            Command::Restore => Some("Restore"),
            _ => None,
        })
        .collect();
    assert_eq!(
        node_ops,
        [
            "Save",
            "Transform",
            "ClipPath",
            "LayerBegin",
            "FillSolid",
            "FillSolid",
            "LayerEnd",
            "Restore", // node Restore
            "Restore", // outer artboard fit Restore
        ]
    );

    // Fixed width + auto-height (`height: 0.0`) with `TextOverflow::Clip` still clips to `[w, content_height]`.
    let mut auto_h_clip = basic_text_doc(TextOverflow::Clip, vec![]);
    if let Some(t) = auto_h_clip
        .objects
        .iter_mut()
        .find(|o| o.type_key == types::TEXT)
    {
        for p in &mut t.properties {
            if p.key == props::HEIGHT {
                p.value = Value::Float(0.0);
            }
        }
    }
    let auto_h_file = Arc::new(File::from_document(&auto_h_clip));
    let Ok(mut auto_h) = Instance::new(auto_h_file, None, None) else {
        panic!("auto_h failed");
    };
    let auto_h_cmds = draw(&mut auto_h);
    assert!(
        auto_h_cmds
            .iter()
            .any(|c| matches!(c, Command::ClipPath { .. }))
    );

    // Empty clipped box (`text = ""`, `width = 0.0`, `height = 0.0`, `Clip`) never falls back to unclipped drawing.
    let mut zero_clip = basic_text_doc(TextOverflow::Clip, vec![]);
    if let Some(t) = zero_clip
        .objects
        .iter_mut()
        .find(|o| o.type_key == types::TEXT)
    {
        for p in &mut t.properties {
            if p.key == props::WIDTH || p.key == props::HEIGHT {
                p.value = Value::Float(0.0);
            }
        }
    }
    for o in &mut zero_clip.objects {
        if o.type_key == types::TEXT_RUN {
            for p in &mut o.properties {
                if p.key == props::TEXT {
                    p.value = Value::String(String::new());
                }
            }
        }
    }
    let zero_file = Arc::new(File::from_document(&zero_clip));
    let Ok(mut zero_inst) = Instance::new(zero_file, None, None) else {
        panic!("zero_inst failed");
    };
    let zero_cmds = draw(&mut zero_inst);
    assert!(
        !zero_cmds
            .iter()
            .any(|c| matches!(c, Command::FillSolid { .. }))
    );

    // Visible overflow emits no clip rect path.
    let vis_file = Arc::new(File::from_document(&basic_text_doc(
        TextOverflow::Visible,
        vec![],
    )));
    let Ok(mut vis) = Instance::new(vis_file, None, None) else {
        panic!("vis failed");
    };
    let vis_cmds = draw(&mut vis);
    assert!(
        !vis_cmds
            .iter()
            .any(|c| matches!(c, Command::ClipPath { .. }))
    );
}

#[test]
fn set_text_get_text_empty_free_and_reset() {
    let file = Arc::new(File::from_document(&basic_text_doc(
        TextOverflow::Visible,
        vec![],
    )));
    let Ok(mut inst) = Instance::new(file, None, None) else {
        panic!("instance failed");
    };
    assert_eq!(inst.get_text("head"), Some("Hello "));
    assert_eq!(inst.get_text("missing"), None);
    assert_eq!(inst.text_runs(), vec![("head", "Hello "), ("tail", "vbie")]);
    assert!(!inst.set_text("", "ignored"));
    assert!(!inst.set_text("missing", "nope"));

    let _ = draw(&mut inst);
    assert!(inst.set_text("head", "Hi!"));
    assert_eq!(inst.get_text("head"), Some("Hi!"));
    let cmds2 = draw(&mut inst);
    assert!(
        cmds2
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );

    // Setting a run to empty frees its path cleanly.
    assert!(inst.set_text("head", ""));
    let cmds3 = draw(&mut inst);
    assert!(cmds3.iter().any(|c| matches!(c, Command::FreePath { .. })));

    // Reset restores authored strings and redefines on invalidate_paths.
    inst.reset();
    assert_eq!(inst.get_text("head"), Some("Hello "));
    inst.invalidate_paths();
    let cmds4 = draw(&mut inst);
    assert!(
        cmds4
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );
}

#[test]
fn animates_text_properties_and_handles_mask_and_listener() {
    let extra = vec![
        // Mask Shape before Text node? Wait: Artboard children: Shape mask vs Text node.
        obj(
            types::ANIMATION,
            vec![
                prop(props::ID, Value::Id(10)),
                prop(props::NAME, Value::String("Grow".into())),
                prop(props::DURATION, Value::Float(1.0)),
            ],
        ),
        obj(
            types::KEYED_PROPERTY,
            vec![
                prop(props::ID, Value::Id(11)),
                prop(props::PARENT_ID, Value::Id(10)),
                prop(props::OBJECT_ID, Value::Id(4)),
                prop(props::PROPERTY, Value::Uint(u32::from(props::FONT_SIZE))),
            ],
        ),
        obj(
            types::KEYFRAME,
            vec![
                prop(props::ID, Value::Id(12)),
                prop(props::PARENT_ID, Value::Id(11)),
                prop(props::TIME, Value::Float(0.0)),
                prop(props::VALUE, Value::Float(12.0)),
            ],
        ),
        obj(
            types::KEYFRAME,
            vec![
                prop(props::ID, Value::Id(13)),
                prop(props::PARENT_ID, Value::Id(11)),
                prop(props::TIME, Value::Float(1.0)),
                prop(props::VALUE, Value::Float(48.0)),
            ],
        ),
        obj(
            types::KEYED_PROPERTY,
            vec![
                prop(props::ID, Value::Id(14)),
                prop(props::PARENT_ID, Value::Id(10)),
                prop(props::OBJECT_ID, Value::Id(4)),
                prop(props::PROPERTY, Value::Uint(u32::from(props::COLOR))),
            ],
        ),
        obj(
            types::KEYFRAME_COLOR,
            vec![
                prop(props::ID, Value::Id(15)),
                prop(props::PARENT_ID, Value::Id(14)),
                prop(props::TIME, Value::Float(0.0)),
                prop(props::COLOR_VALUE, Value::Color(0xFF000000)),
            ],
        ),
        obj(
            types::KEYFRAME_COLOR,
            vec![
                prop(props::ID, Value::Id(16)),
                prop(props::PARENT_ID, Value::Id(14)),
                prop(props::TIME, Value::Float(1.0)),
                prop(props::COLOR_VALUE, Value::Color(0xFF00FF00)),
            ],
        ),
        // StateMachine listener targeting Text (id 3)
        obj(
            types::EVENT,
            vec![
                prop(props::ID, Value::Id(20)),
                prop(props::NAME, Value::String("clicked_text".into())),
            ],
        ),
        obj(
            types::STATE_MACHINE,
            vec![
                prop(props::ID, Value::Id(21)),
                prop(props::NAME, Value::String("SM".into())),
            ],
        ),
        obj(
            types::STATE_MACHINE_LAYER,
            vec![
                prop(props::ID, Value::Id(22)),
                prop(props::PARENT_ID, Value::Id(21)),
            ],
        ),
        obj(
            types::ENTRY_STATE,
            vec![
                prop(props::ID, Value::Id(23)),
                prop(props::PARENT_ID, Value::Id(22)),
            ],
        ),
        obj(
            types::ANIMATION_STATE,
            vec![
                prop(props::ID, Value::Id(24)),
                prop(props::PARENT_ID, Value::Id(22)),
                prop(props::ANIMATION_ID, Value::Id(10)),
            ],
        ),
        obj(
            types::STATE_TRANSITION,
            vec![
                prop(props::ID, Value::Id(25)),
                prop(props::PARENT_ID, Value::Id(23)),
                prop(props::TARGET_ID, Value::Id(24)),
                prop(props::DURATION, Value::Float(0.0)),
            ],
        ),
        obj(
            types::LISTENER,
            vec![
                prop(props::ID, Value::Id(26)),
                prop(props::PARENT_ID, Value::Id(21)),
                prop(props::TARGET_ID, Value::Id(3)),
                prop(
                    props::POINTER_EVENT,
                    Value::Enum(ListenerEvent::Down as u32),
                ),
            ],
        ),
        obj(
            types::LISTENER_FIRE_EVENT,
            vec![
                prop(props::ID, Value::Id(27)),
                prop(props::PARENT_ID, Value::Id(26)),
                prop(props::EVENT_ID, Value::Id(20)),
            ],
        ),
    ];

    let mut doc_animated = basic_text_doc(TextOverflow::Visible, extra);
    // Add letterSpacing keyframe on Text id 3 to verify text-level animated float tracking.
    doc_animated.objects.push(obj(
        types::KEYED_PROPERTY,
        vec![
            prop(props::ID, Value::Id(28)),
            prop(props::PARENT_ID, Value::Id(10)),
            prop(props::OBJECT_ID, Value::Id(3)),
            prop(
                props::PROPERTY,
                Value::Uint(u32::from(props::LETTER_SPACING)),
            ),
        ],
    ));
    doc_animated.objects.push(obj(
        types::KEYFRAME,
        vec![
            prop(props::ID, Value::Id(29)),
            prop(props::PARENT_ID, Value::Id(28)),
            prop(props::TIME, Value::Float(0.0)),
            prop(props::VALUE, Value::Float(0.0)),
        ],
    ));
    doc_animated.objects.push(obj(
        types::KEYFRAME,
        vec![
            prop(props::ID, Value::Id(30)),
            prop(props::PARENT_ID, Value::Id(28)),
            prop(props::TIME, Value::Float(1.0)),
            prop(props::VALUE, Value::Float(6.0)),
        ],
    ));

    let file = Arc::new(File::from_document(&doc_animated));
    let Ok(mut anim_inst) = Instance::new(file.clone(), None, None) else {
        panic!("anim instance failed");
    };
    let fills_of = |cmds: &[Command]| -> Vec<u32> {
        cmds.iter()
            .filter_map(|c| match c {
                Command::FillSolid { argb, .. } => Some(*argb),
                _ => None,
            })
            .collect()
    };
    let c0 = draw(&mut anim_inst);
    assert_eq!(fills_of(&c0), [0xFF000000, 0xFF00AAFF]);
    assert!(anim_inst.advance(1.0));
    let c1 = draw(&mut anim_inst);
    assert!(c1.iter().any(|c| matches!(c, Command::UpdatePath { .. })));
    assert_eq!(fills_of(&c1), [0xFF00FF00, 0xFF00AAFF]);
    assert!(anim_inst.seek(None, 0.0));
    let c_base = draw(&mut anim_inst);
    assert!(
        c_base
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );
    assert_eq!(fills_of(&c_base), [0xFFFF0000, 0xFF00AAFF]);

    // Hit-test via StateMachine listener targeting Text id 3.
    let Ok(mut sm_inst) = Instance::new(file, None, Some("SM")) else {
        panic!("sm instance failed");
    };
    let _ = draw(&mut sm_inst);
    assert!(sm_inst.pointer(PointerKind::Down, 10.0, 10.0)); // outside centered 200x80 at (150,100) -> [50..250, 60..140]
    sm_inst.advance(0.016);
    assert!(sm_inst.drain_events().is_empty());

    assert!(sm_inst.pointer(PointerKind::Down, 150.0, 100.0)); // inside Text box
    sm_inst.advance(0.016);
    let ev = sm_inst.drain_events();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].name.as_ref(), "clicked_text");

    // Mask Shape + Text blending & rejected corrupt font: actually instantiate and draw cleanly.
    let masked = doc_with(vec![
        obj(
            types::ARTBOARD,
            vec![
                prop(props::ID, Value::Id(1)),
                prop(props::NAME, Value::String("Main".into())),
                prop(props::WIDTH, Value::Float(100.0)),
                prop(props::HEIGHT, Value::Float(100.0)),
            ],
        ),
        obj(
            types::FONT_ASSET,
            vec![
                prop(props::ID, Value::Id(2)),
                prop(props::BYTES, Value::Bytes(vec![9, 9, 9])),
            ],
        ),
        obj(
            types::SHAPE,
            vec![
                prop(props::ID, Value::Id(3)),
                prop(props::PARENT_ID, Value::Id(1)),
                prop(props::MASK_MODE, Value::Enum(MaskMode::Alpha as u32)),
            ],
        ),
        obj(
            types::RECT,
            vec![
                prop(props::ID, Value::Id(4)),
                prop(props::PARENT_ID, Value::Id(3)),
                prop(props::WIDTH, Value::Float(50.0)),
                prop(props::HEIGHT, Value::Float(50.0)),
            ],
        ),
        obj(
            types::FILL,
            vec![
                prop(props::ID, Value::Id(5)),
                prop(props::PARENT_ID, Value::Id(3)),
            ],
        ),
        obj(
            types::SOLID_COLOR,
            vec![
                prop(props::ID, Value::Id(6)),
                prop(props::PARENT_ID, Value::Id(5)),
                prop(props::COLOR, Value::Color(0xFFFFFFFF)),
            ],
        ),
        obj(
            types::TEXT,
            vec![
                prop(props::ID, Value::Id(7)),
                prop(props::PARENT_ID, Value::Id(1)),
                prop(props::WIDTH, Value::Float(80.0)),
                prop(props::HEIGHT, Value::Float(30.0)),
                prop(props::BLEND_MODE, Value::Enum(BlendMode::Multiply as u32)),
            ],
        ),
        obj(
            types::TEXT_RUN,
            vec![
                prop(props::ID, Value::Id(8)),
                prop(props::PARENT_ID, Value::Id(7)),
                prop(props::TEXT, Value::String("Bad".into())),
                prop(props::FONT_ID, Value::Id(2)),
                prop(props::COLOR, Value::Color(0xFF000000)),
            ],
        ),
    ]);
    let mf = Arc::new(File::from_document(&masked));
    assert_eq!(mf.rejected_fonts(), 1);
    let Ok(mut m_inst) = Instance::new(mf, None, None) else {
        panic!("masked instance failed");
    };
    let m_cmds = draw(&mut m_inst);
    assert!(
        m_cmds
            .iter()
            .any(|c| matches!(c, Command::MaskBegin { .. }))
    );
    assert!(m_cmds.iter().any(|c| matches!(c, Command::MaskContent)));
    assert!(m_cmds.iter().any(|c| matches!(
        c,
        Command::LayerBegin {
            blend: vbie_draw::BlendMode::Multiply,
            ..
        }
    )));
    assert!(m_cmds.iter().any(|c| matches!(c, Command::MaskEnd)));
}
