//! Format 1.10: numbers that count to their ViewModel value (`PropertyBinding.progress`),
//! number formatting, and bindings on path geometry.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use vbie_draw::{Command as DrawCmd, Encoder};
use vbie_runtime::animation::KeyValue;
use vbie_runtime::{File, Fit, Instance, Viewport};
use vbie_schema::props;

/// `binding` holds the extra properties of the text binding; `extra` more objects.
fn file(value: &str, binding: &str, extra: &str) -> Arc<File> {
    let json = format!(
        r##"{{"format":"vbie","version":{{"major":1,"minor":10}},"minRuntime":{{"major":1,"minor":10}},"objects":[
{{"type":"Artboard","id":1,"name":"A","width":100,"height":100,"viewModelId":20}},
{{"type":"ViewModel","id":20,"name":"VM"}},
{{"type":"ViewModelProperty","id":21,"parentId":20,"name":"spent","vmKind":"number","numberValue":{value}}},
{{"type":"Text","id":2,"parentId":1,"width":100,"height":20}},
{{"type":"TextRun","id":3,"parentId":2,"name":"n","text":"?","fontSize":12,"color":"#FF000000"}},
{{"type":"PropertyBinding","id":4,"parentId":3,"vmPropertyId":21,"targetProperty":"text"{binding}}},
{{"type":"Shape","id":5,"parentId":1,"name":"Bar"}},
{{"type":"Rect","id":6,"parentId":5,"width":10,"height":10}},
{{"type":"Fill","id":7,"parentId":5}},
{{"type":"SolidColor","id":8,"parentId":7,"color":"#FF000000"}}{extra}
]}}"##
    );
    Arc::new(File::from_json(json.as_bytes()).unwrap())
}

const COUNT: &str = r#",
{"type":"Animation","id":30,"name":"Count","duration":1},
{"type":"KeyedProperty","id":31,"parentId":30,"objectId":4,"property":"progress"},
{"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
{"type":"Keyframe","id":33,"parentId":31,"time":1,"value":1}"#;

fn text(value: &str, binding: &str) -> String {
    let i = Instance::new(file(value, binding, ""), None, None).unwrap();
    i.get_text("n").unwrap().to_owned()
}

#[test]
fn formats_numbers() {
    for (value, binding, want) in [
        ("3.5", "", "3.5"),
        ("1284", "", "1284"),
        ("1284", r#","groupSeparator":".""#, "1.284"),
        ("41600000", r#","groupSeparator":".""#, "41.600.000"),
        ("41.6", r#","decimals":1,"decimalSeparator":",""#, "41,6"),
        ("312", r#","decimals":1"#, "312.0"),
        (
            "-1234.5",
            r#","decimals":1,"groupSeparator":",""#,
            "-1,234.5",
        ),
        ("-0.4", r#","decimals":0"#, "0"),
        ("999", r#","groupSeparator":".""#, "999"),
        ("0.5", r#","decimals":4000000000"#, "0.500000"),
        ("1000", r#","progress":0.5"#, "500"),
        ("1284", r#","progress":0.5,"fromValue":900"#, "1092"),
        ("1284", r#","progress":1,"fromValue":900"#, "1284"),
        (
            "3e38",
            r#","progress":3e38"#,
            &format!("{:.0}", f64::from(3e38_f32) * f64::from(3e38_f32)),
        ),
    ] {
        assert_eq!(text(value, binding), want, "{value} {binding}");
    }
}

#[test]
fn counts_in_the_same_frame_it_is_posed() {
    let mut i = Instance::new(file("1284", r#","groupSeparator":".""#, COUNT), None, None).unwrap();
    assert_eq!(i.get_text("n"), Some("0"));
    i.advance(0.5);
    assert_eq!(i.get_text("n"), Some("642"));
    // The host's own number, mid-count, without waiting for the next advance.
    assert!(i.vm_set_number("spent", 5000.0));
    assert_eq!(i.get_text("n"), Some("2.500"));
    i.advance(5.0);
    assert_eq!(i.get_text("n"), Some("5.000"));
    assert!(i.seek(Some(0), 0.25));
    assert_eq!(i.get_text("n"), Some("1.250"));
    assert!(i.seek(None, 0.0));
    assert_eq!(i.get_text("n"), Some("5.000"));
    i.reset();
    assert_eq!(i.get_text("n"), Some("0"));
}

#[test]
fn a_counted_two_way_binding_never_shrinks_its_source() {
    let extra = format!(
        r#",{{"type":"PropertyBinding","id":9,"parentId":5,"vmPropertyId":21,"targetProperty":"scaleX","bindingDir":"twoWay","progress":0.5}}{COUNT}"#
    );
    let mut i = Instance::new(file("4", "", &extra), None, None).unwrap();
    for _ in 0..5 {
        i.advance(0.1);
    }
    assert_eq!(i.vm_get_number("spent"), Some(4.0));
    assert_eq!(i.value(5, props::SCALE_X), Some(KeyValue::Float(2.0)));
}

fn bar_right_edge(i: &mut Instance) -> f32 {
    let mut out = Encoder::new();
    i.invalidate_paths();
    let view = Viewport {
        width: 100.0,
        height: 100.0,
        fit: Fit::Contain,
    };
    i.draw(view, &mut out);
    let cmds = vbie_draw::decode(out.as_bytes()).unwrap();
    let edge = cmds.iter().find_map(|c| match c {
        DrawCmd::DefinePath { id: 1, path } => {
            Some(path.points.iter().map(|p| p[0]).fold(f32::MIN, f32::max))
        }
        _ => None,
    });
    edge.unwrap()
}

#[test]
fn a_bound_width_reshapes_the_path() {
    let bind = r#",{"type":"PropertyBinding","id":9,"parentId":6,"vmPropertyId":21,"targetProperty":"width"}"#;
    let mut i = Instance::new(file("40", "", bind), None, None).unwrap();
    assert_eq!(bar_right_edge(&mut i), 20.0);
    assert!(i.vm_set_number("spent", 80.0));
    assert_eq!(bar_right_edge(&mut i), 40.0);
    // Scrubbing in the editor resets the base values; the binding must survive it.
    assert!(i.seek(None, 0.0));
    assert_eq!(bar_right_edge(&mut i), 40.0);
}

#[test]
fn a_separator_is_cut_to_eight_bytes() {
    let long = "·".repeat(1000);
    assert_eq!(
        text("1284", &format!(r#","groupSeparator":"{long}""#)),
        "1····284"
    );
}

#[test]
fn progress_does_not_stop_a_colour_from_being_read_back() {
    let extra = r##",
{"type":"ViewModelProperty","id":22,"parentId":20,"name":"tint","vmKind":"color","colorDefault":"#FF000000"},
{"type":"PropertyBinding","id":9,"parentId":8,"vmPropertyId":22,"targetProperty":"color","bindingDir":"targetToVm","progress":1},
{"type":"Animation","id":30,"name":"Tint","duration":1},
{"type":"KeyedProperty","id":31,"parentId":30,"objectId":8,"property":"color"},
{"type":"KeyframeColor","id":32,"parentId":31,"time":0,"colorValue":"#FF000000"},
{"type":"KeyframeColor","id":33,"parentId":31,"time":1,"colorValue":"#FFFF0000"}"##;
    let mut i = Instance::new(file("1", "", extra), None, None).unwrap();
    i.advance(1.0);
    assert_eq!(i.vm_get_color("tint"), Some(0xFFFF_0000));
}

/// An animated `x` is read into `spent`, which a text shows one advance later: that advance has to
/// say something changed, or the host never paints the last value.
#[test]
fn an_advance_that_only_moves_a_bound_value_reports_a_change() {
    let extra = r#",
{"type":"PropertyBinding","id":9,"parentId":5,"vmPropertyId":21,"targetProperty":"x","bindingDir":"targetToVm"},
{"type":"Animation","id":30,"name":"Move","duration":1},
{"type":"KeyedProperty","id":31,"parentId":30,"objectId":5,"property":"x"},
{"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
{"type":"Keyframe","id":33,"parentId":31,"time":1,"value":100}"#;
    let mut i = Instance::new(file("0", "", extra), None, None).unwrap();
    assert!(i.advance(1.0));
    assert!(i.advance(0.1));
    assert_eq!(i.get_text("n"), Some("100"));
    assert!(!i.advance(0.1));
}
