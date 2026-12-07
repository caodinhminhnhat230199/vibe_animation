use std::collections::HashMap;

use crate::color::parse_color;
use crate::document::Document;
use crate::error::FormatError;
use crate::object::Object;

/// Checks ids, parent links, parent types and numbers. Order matters: cycles are
/// reported before parent types so a two-shape loop is a `ParentCycle`.
pub fn validate(doc: &Document) -> Result<(), FormatError> {
    let objs = &doc.objects;
    let mut index: HashMap<u32, usize> = HashMap::with_capacity(objs.len());
    for (i, o) in objs.iter().enumerate() {
        if index.insert(o.id(), i).is_some() {
            return Err(FormatError::DuplicateId(o.id()));
        }
    }

    for o in objs {
        let id = o.id();
        let refs = [o.parent_id(), reference(o)];
        for target in refs.into_iter().flatten() {
            if !index.contains_key(&target) {
                return Err(FormatError::MissingParent {
                    id,
                    parent_id: target,
                });
            }
        }
    }

    check_cycles(objs, &index)?;

    for o in objs {
        let id = o.id();
        let kind = |target: u32| objs[index[&target]].type_name();
        if let (Some(p), Some(expected)) = (o.parent_id(), parent_type(o))
            && kind(p) != expected
        {
            return Err(FormatError::WrongParentType { id, expected });
        }
        if let Some(r) = reference(o) {
            let expected = if matches!(o, Object::Keyframe(_)) {
                "CubicInterpolator"
            } else {
                "Shape"
            };
            if kind(r) != expected {
                return Err(FormatError::WrongParentType { id, expected });
            }
        }
        check_numbers(o)?;
        if let Object::SolidColor(c) = o {
            parse_color(&c.color)?;
        }
    }
    Ok(())
}

/// Non-parent id reference: `KeyedProperty.objectId` or `Keyframe.interp`.
fn reference(o: &Object) -> Option<u32> {
    match o {
        Object::KeyedProperty(k) => Some(k.object_id),
        Object::Keyframe(k) => k.interp,
        _ => None,
    }
}

fn parent_type(o: &Object) -> Option<&'static str> {
    match o {
        Object::Shape(_) => Some("Artboard"),
        Object::Rect(_) | Object::Fill(_) => Some("Shape"),
        Object::SolidColor(_) => Some("Fill"),
        Object::KeyedProperty(_) => Some("Animation"),
        Object::Keyframe(_) => Some("KeyedProperty"),
        Object::Artboard(_) | Object::Animation(_) | Object::CubicInterpolator(_) => None,
    }
}

/// Linear-time cycle detection (every object has at most one parent).
fn check_cycles(objs: &[Object], index: &HashMap<u32, usize>) -> Result<(), FormatError> {
    // 0 = unvisited, 1 = on the current walk, 2 = known acyclic.
    let mut state = vec![0u8; objs.len()];
    for start in 0..objs.len() {
        let mut path = Vec::new();
        let mut cur = Some(start);
        while let Some(i) = cur {
            match state[i] {
                1 => return Err(FormatError::ParentCycle(objs[i].id())),
                2 => break,
                _ => {}
            }
            state[i] = 1;
            path.push(i);
            cur = objs[i].parent_id().and_then(|p| index.get(&p).copied());
        }
        for i in path {
            state[i] = 2;
        }
    }
    Ok(())
}

fn check_numbers(o: &Object) -> Result<(), FormatError> {
    let id = o.id();
    let fields: &[(&'static str, f64)] = match o {
        Object::Artboard(a) => &[("width", a.width), ("height", a.height)],
        Object::Shape(s) => &[
            ("x", s.x),
            ("y", s.y),
            ("rotation", s.rotation),
            ("scaleX", s.scale_x),
            ("scaleY", s.scale_y),
        ],
        Object::Rect(r) => &[("width", r.width), ("height", r.height)],
        Object::Animation(a) => &[("duration", a.duration)],
        Object::Keyframe(k) => &[("time", k.time), ("value", k.value)],
        Object::CubicInterpolator(c) => &[("x1", c.x1), ("y1", c.y1), ("x2", c.x2), ("y2", c.y2)],
        Object::Fill(_) | Object::SolidColor(_) | Object::KeyedProperty(_) => &[],
    };
    // The runtime stores f32, so a value that overflows f32 would become inf.
    match fields
        .iter()
        .find(|(_, v)| !v.is_finite() || !(*v as f32).is_finite())
    {
        Some(&(field, _)) => Err(FormatError::InvalidNumber { id, field }),
        None => Ok(()),
    }
}
