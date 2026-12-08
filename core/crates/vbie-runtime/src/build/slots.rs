//! Animatable values of one artboard: every float/color property the model reads.

use std::collections::HashMap;

use vbie_format::Object;

use crate::animation::Target;

#[derive(Default)]
pub(crate) struct Slots {
    /// Base values; an instance copies and animates them.
    pub floats: Vec<f32>,
    pub colors: Vec<u32>,
    /// `(object id, property key)` → slot.
    index: HashMap<(u32, u16), Target>,
}

impl Slots {
    /// Slot of float property `key` on `o`, allocated on first read and seeded
    /// with the stored value or the registry default.
    pub fn float(&mut self, o: &Object, key: u16) -> usize {
        match self.index.get(&(o.id(), key)) {
            Some(Target::Float(i)) => *i,
            _ => {
                self.floats.push(o.float(key));
                let i = self.floats.len() - 1;
                self.index.insert((o.id(), key), Target::Float(i));
                i
            }
        }
    }

    /// Slot of color property `key` on `o`; see [`Slots::float`].
    pub fn color(&mut self, o: &Object, key: u16) -> usize {
        match self.index.get(&(o.id(), key)) {
            Some(Target::Color(i)) => *i,
            _ => {
                self.colors.push(o.color(key));
                let i = self.colors.len() - 1;
                self.index.insert((o.id(), key), Target::Color(i));
                i
            }
        }
    }

    /// Ids of the objects that own a slot.
    pub fn object_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.index.keys().map(|&(id, _)| id)
    }

    /// The slot a KeyedProperty on `(id, key)` animates; `None` when the model
    /// never reads that property.
    pub fn target(&self, id: u32, key: u32) -> Option<Target> {
        let key = u16::try_from(key).ok()?;
        self.index.get(&(id, key)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vbie_format::{Property, Value};
    use vbie_schema::{props, types};

    #[test]
    fn slots_allocate_once_and_seed_defaults() {
        let o = Object {
            type_key: types::GROUP,
            properties: vec![
                Property {
                    key: props::ID,
                    value: Value::Id(7),
                },
                Property {
                    key: props::X,
                    value: Value::Float(3.0),
                },
            ],
        };
        let mut s = Slots::default();
        assert_eq!(s.float(&o, props::X), 0);
        assert_eq!(s.float(&o, props::SCALE_X), 1);
        assert_eq!(s.float(&o, props::X), 0);
        assert_eq!(s.floats, [3.0, 1.0]);
        assert_eq!(s.color(&o, props::COLOR), 0);
        assert_eq!(
            s.target(7, u32::from(props::SCALE_X)),
            Some(Target::Float(1))
        );
        assert_eq!(s.target(7, u32::from(props::COLOR)), Some(Target::Color(0)));
        assert_eq!(s.target(7, u32::from(props::Y)), None);
        assert_eq!(s.target(7, 1 << 20), None);
    }
}
