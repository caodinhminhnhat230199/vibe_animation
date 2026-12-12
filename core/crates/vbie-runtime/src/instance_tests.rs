use super::*;
use crate::Fit;
use vbie_draw::{Command, decode};

const VIEW: Viewport = Viewport {
    width: 200.0,
    height: 200.0,
    fit: Fit::Contain,
};

fn draw(i: &mut Instance, view: Viewport) -> Vec<Command> {
    let mut e = Encoder::new();
    i.draw(view, &mut e);
    decode(e.as_bytes()).unwrap()
}

#[test]
fn instance_is_send() {
    fn send<T: Send>() {}
    send::<Instance>();
}

#[test]
fn no_animation_never_advances() {
    let json = br##"{"format":"vbie","version":{"major":0,"minor":1},"objects":[
        {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
        {"type":"Shape","id":2,"parentId":1,"name":"S","x":1,"y":2},
        {"type":"Rect","id":3,"parentId":2,"width":4,"height":4},
        {"type":"Fill","id":4,"parentId":2,"fillRule":"evenodd"},
        {"type":"SolidColor","id":5,"parentId":4,"color":"#80112233"}]}"##;
    let mut i = Instance::new(Arc::new(File::from_json(json).unwrap()), None, None).unwrap();
    assert!(!i.advance(1.0));
    let c = draw(&mut i, VIEW);
    assert!(c.iter().any(|c| matches!(
        c,
        Command::FillSolid {
            argb: 0x8011_2233,
            rule: vbie_draw::FillRule::EvenOdd,
            ..
        }
    )));
}

#[test]
fn keyframes_before_their_keyed_property_still_apply() {
    let json = br##"{"format":"vbie","version":{"major":0,"minor":1},"objects":[
        {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
        {"type":"Shape","id":2,"parentId":1,"name":"S","x":0,"y":0},
        {"type":"Rect","id":3,"parentId":2,"width":4,"height":4},
        {"type":"Fill","id":4,"parentId":2},
        {"type":"Keyframe","id":9,"parentId":8,"time":0,"value":0},
        {"type":"Keyframe","id":10,"parentId":8,"time":1,"value":100},
        {"type":"KeyedProperty","id":8,"parentId":6,"objectId":2,"property":"x"},
        {"type":"Animation","id":6,"name":"Move","duration":1.0,"loop":"oneShot"}]}"##;
    let mut i = Instance::new(Arc::new(File::from_json(json).unwrap()), None, None).unwrap();
    i.advance(0.5);
    let m = draw(&mut i, VIEW)
        .into_iter()
        .filter_map(|c| match c {
            Command::Transform(m) => Some(m),
            _ => None,
        })
        .nth(1)
        .unwrap();
    assert!((m.0[4] - 50.0).abs() < 1e-3);
}

#[test]
fn interpolator_types_load() {
    let x_at_half = |interp: &str| {
        let json = format!(
            r##"{{"format":"vbie","version":{{"major":0,"minor":1}},"objects":[
            {{"type":"Artboard","id":1,"name":"A","width":10,"height":10}},
            {{"type":"Shape","id":2,"parentId":1,"name":"S","x":0,"y":0}},
            {{"type":"Animation","id":6,"name":"Move","duration":1.0,"loop":"oneShot"}},
            {{"type":"KeyedProperty","id":8,"parentId":6,"objectId":2,"property":"x"}},
            {{"type":"{interp}","id":20}},
            {{"type":"Keyframe","id":9,"parentId":8,"time":0,"value":0,"interp":20}},
            {{"type":"Keyframe","id":10,"parentId":8,"time":1,"value":100}}]}}"##
        );
        let mut i = Instance::new(
            Arc::new(File::from_json(json.as_bytes()).unwrap()),
            None,
            None,
        )
        .unwrap();
        i.advance(0.5);
        i.floats[0]
    };
    assert!((x_at_half("ElasticInterpolator") - 101.5625).abs() < 1e-3);
    assert!((x_at_half("SpringInterpolator") - 107.4591).abs() < 1e-3);
    assert_eq!(x_at_half("HoldInterpolator"), 0.0);
}
