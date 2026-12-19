//! State machines (Call 5): built leniently, an invalid reference disables
//! the item. The budgets are checked at `Instance::new`.

use std::collections::HashMap;

use vbie_format::{Object, Value};
use vbie_schema::{
    BoolChange, ConditionOp, KeyEventKind, LayerBlendMode, ListenerEvent, StateEventWhen, props,
    types,
};

use super::anim::Interp;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::{
    ActionDef, ConditionDef, InputDef, KeyListenerDef, LayerDef, ListenerDef, StateDef, StateKind,
    StateMachineDef, TransitionDef,
};
use crate::state_machine::{InputValue, MAX_LISTENERS};

/// Listener node ids kept for the whole file. Machines are not limited in
/// number, so without it many listeners on a big subtree are a memory bomb;
/// past it, listeners are disabled.
/// ponytail: a flat cap; store subtrees as node ranges if real files hit it.
const MAX_LISTENER_NODES: usize = 1 << 20;

const STATE_KINDS: [u16; 6] = [
    types::ENTRY_STATE,
    types::ANY_STATE,
    types::EXIT_STATE,
    types::ANIMATION_STATE,
    types::BLEND_STATE1D,
    types::BLEND_STATE2D,
];

/// Resolves an input reference stored in property `prop_key` to the index of an
/// input of `kind` owned by the machine being built.
type Input<'i> = dyn Fn(&Object, u16, u16) -> Option<usize> + 'i;

struct Ctx<'a> {
    children: HashMap<u32, Vec<&'a Object>>,
    /// Animation id -> (artboard, index in its animations).
    anims: HashMap<u32, (usize, usize)>,
    /// Per artboard: node id -> index.
    nodes: Vec<HashMap<u32, usize>>,
    interps: &'a HashMap<u32, Interp>,
    events: &'a HashMap<u32, usize>,
    /// Object id -> position in the file.
    order: HashMap<u32, usize>,
    node_budget: usize,
    /// Nodes visited by listener walks.
    walked: usize,
}

/// Adds every StateMachine to the artboard that owns the first animation its
/// states reference, states in file order (a BlendState1D's BlendAnimations
/// at its position); none resolvable → the first artboard.
pub(crate) fn add_state_machines(
    objs: &[Object],
    boards: &mut [ArtboardDef],
    events: &HashMap<u32, usize>,
    interps: &HashMap<u32, Interp>,
) {
    add_with_budget(objs, boards, events, interps, MAX_LISTENER_NODES);
}

/// [`add_state_machines`] with `node_budget` listener node ids; returns how
/// many nodes the listener walks visited.
fn add_with_budget(
    objs: &[Object],
    boards: &mut [ArtboardDef],
    events: &HashMap<u32, usize>,
    interps: &HashMap<u32, Interp>,
    node_budget: usize,
) -> usize {
    let mut children: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in objs {
        if let Some(p) = o.parent_id() {
            children.entry(p).or_default().push(o);
        }
    }
    let anims = boards
        .iter()
        .enumerate()
        .flat_map(|(b, board)| {
            let ids = board.animations.iter().map(|a| a.id);
            ids.enumerate().map(move |(i, id)| (id, (b, i)))
        })
        .collect();
    let nodes = boards
        .iter()
        .map(|b| b.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect())
        .collect();
    let mut cx = Ctx {
        children,
        anims,
        nodes,
        interps,
        events,
        order: objs.iter().enumerate().map(|(i, o)| (o.id(), i)).collect(),
        node_budget,
        walked: 0,
    };
    for sm in objs.iter().filter(|o| o.type_key == types::STATE_MACHINE) {
        let b = cx.owner(sm);
        let def = cx.machine(sm, b, boards);
        if let Some(board) = boards.get_mut(b) {
            board.state_machines.push(def);
        }
    }
    cx.walked
}

impl<'a> Ctx<'a> {
    fn kids(&self, o: &Object, kind: &[u16]) -> Vec<&'a Object> {
        let all = self.children.get(&o.id()).map_or(&[][..], Vec::as_slice);
        all.iter()
            .copied()
            .filter(|c| kind.contains(&c.type_key))
            .collect()
    }

    fn states(&self, sm: &Object) -> Vec<&'a Object> {
        let layers = self.kids(sm, &[types::STATE_MACHINE_LAYER]);
        layers
            .iter()
            .flat_map(|l| self.kids(l, &STATE_KINDS))
            .collect()
    }

    fn owner(&self, sm: &Object) -> usize {
        let mut states = self.states(sm);
        states.sort_by_key(|s| self.order.get(&s.id()).copied());
        let board = |o: &Object| Some(self.anims.get(&o.reference(props::ANIMATION_ID)?)?.0);
        states
            .iter()
            .flat_map(|s| match s.type_key {
                types::ANIMATION_STATE => vec![*s],
                _ => self.kids(s, &[types::BLEND_ANIMATION, types::BLEND_ANIMATION2D]),
            })
            .find_map(board)
            .unwrap_or(0)
    }

    /// The animation `o` references when artboard `b` owns it.
    fn animation(&self, o: &Object, b: usize) -> Option<usize> {
        let &(owner, i) = self.anims.get(&o.reference(props::ANIMATION_ID)?)?;
        (owner == b).then_some(i)
    }

    fn machine(&mut self, sm: &Object, b: usize, boards: &[ArtboardDef]) -> StateMachineDef {
        let kinds = [types::BOOL_INPUT, types::NUMBER_INPUT, types::TRIGGER_INPUT];
        let input_objs = self.kids(sm, &kinds);
        // Input id -> (index, type): only this machine's inputs resolve.
        let ids: HashMap<u32, (usize, u16)> = input_objs
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id(), (i, o.type_key)))
            .collect();
        let input = |o: &Object, prop_key: u16, kind: u16| {
            let &(i, k) = ids.get(&o.reference(prop_key)?)?;
            (k == kind).then_some(i)
        };
        let inputs = input_objs
            .iter()
            .map(|o| InputDef {
                name: o.string(props::NAME).to_owned(),
                default: match o.type_key {
                    types::BOOL_INPUT => InputValue::Bool(flag(o, props::BOOL_VALUE)),
                    types::NUMBER_INPUT => InputValue::Number(finite(o.float(props::VALUE))),
                    _ => InputValue::Trigger,
                },
            })
            .collect();
        let layers = self
            .kids(sm, &[types::STATE_MACHINE_LAYER])
            .iter()
            .map(|l| self.layer(l, b, &input))
            .collect();
        let listeners = self
            .kids(sm, &[types::LISTENER])
            .iter()
            // One past the budget is enough for `Instance::new` to refuse it.
            .take(MAX_LISTENERS + 1)
            .map(|l| self.listener(l, b, boards, &input))
            .collect();
        let key_listeners = self
            .kids(sm, &[types::KEYBOARD_LISTENER])
            .iter()
            .map(|k| self.key_listener(k, &input))
            .collect();
        StateMachineDef {
            name: sm.string(props::NAME).to_owned(),
            inputs,
            layers,
            listeners,
            key_listeners,
        }
    }

    fn layer(&self, layer: &Object, b: usize, input: &Input) -> LayerDef {
        let objs = self.kids(layer, &STATE_KINDS);
        // Transition targets. Never Entry or Any: editor documents reach
        // `File::from_document` without the reader's type checks.
        let index: HashMap<u32, usize> = (objs.iter().enumerate())
            .filter(|(_, o)| {
                let targets = [
                    types::ANIMATION_STATE,
                    types::BLEND_STATE1D,
                    types::BLEND_STATE2D,
                    types::EXIT_STATE,
                ];
                targets.contains(&o.type_key)
            })
            .map(|(i, o)| (o.id(), i))
            .collect();
        let first = |kind| objs.iter().position(|o| o.type_key == kind);
        let blend = LayerBlendMode::from_u32(layer.uint(props::LAYER_BLEND))
            .unwrap_or(LayerBlendMode::Replace);
        let states = objs
            .iter()
            .map(|s| StateDef {
                id: s.id(),
                name: s.string(props::NAME).to_owned(),
                kind: match s.type_key {
                    types::ENTRY_STATE => StateKind::Entry,
                    types::ANY_STATE => StateKind::Any,
                    types::EXIT_STATE => StateKind::Exit,
                    types::ANIMATION_STATE => StateKind::Animation {
                        animation: self.animation(s, b),
                        speed: s.float(props::SPEED),
                        speed_input: s
                            .get(props::SPEED_INPUT_ID)
                            .and_then(|_| input(s, props::SPEED_INPUT_ID, types::NUMBER_INPUT)),
                    },
                    types::BLEND_STATE2D => StateKind::Blend2D {
                        x_input: input(s, props::X_INPUT_ID, types::NUMBER_INPUT),
                        y_input: input(s, props::Y_INPUT_ID, types::NUMBER_INPUT),
                        animations: self.blend2d(s, b),
                    },
                    _ => StateKind::Blend1D {
                        input: input(s, props::INPUT_ID, types::NUMBER_INPUT),
                        animations: self.blend(s, b),
                    },
                },
                transitions: self
                    .kids(s, &[types::STATE_TRANSITION])
                    .iter()
                    .map(|t| self.transition(t, &index, input))
                    .collect(),
                events: self
                    .kids(s, &[types::STATE_EVENT])
                    .iter()
                    .filter_map(|e| {
                        let when = StateEventWhen::from_u32(e.uint(props::WHEN))?;
                        Some((when, *self.events.get(&e.reference(props::EVENT_ID)?)?))
                    })
                    .collect(),
            })
            .collect();
        LayerDef {
            entry: first(types::ENTRY_STATE),
            any: first(types::ANY_STATE),
            blend,
            states,
        }
    }

    fn blend2d(&self, s: &Object, b: usize) -> Vec<([f32; 2], usize)> {
        self.kids(s, &[types::BLEND_ANIMATION2D])
            .iter()
            .filter_map(|a| {
                Some((
                    [finite(a.float(props::POS_X)), finite(a.float(props::POS_Y))],
                    self.animation(a, b)?,
                ))
            })
            .collect()
    }

    /// Resolved blend animations sorted by value, ties in file order.
    fn blend(&self, s: &Object, b: usize) -> Vec<(f32, usize)> {
        let mut out: Vec<(f32, usize)> = self
            .kids(s, &[types::BLEND_ANIMATION])
            .iter()
            // `+ 0.0` turns -0 into +0, so the two tie under `total_cmp`.
            .filter_map(|a| Some((a.float(props::VALUE) + 0.0, self.animation(a, b)?)))
            .collect();
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        out
    }

    fn transition(&self, t: &Object, states: &HashMap<u32, usize>, input: &Input) -> TransitionDef {
        let kinds = [
            types::BOOL_CONDITION,
            types::NUMBER_CONDITION,
            types::TRIGGER_CONDITION,
        ];
        TransitionDef {
            target: t
                .reference(props::TARGET_ID)
                .and_then(|id| states.get(&id).copied()),
            duration: t.float(props::DURATION),
            exit_time: t.float(props::EXIT_TIME),
            interruptible: flag(t, props::INTERRUPTIBLE),
            interp: t
                .reference(props::INTERP)
                .and_then(|i| self.interps.get(&i).cloned()),
            conditions: self
                .kids(t, &kinds)
                .iter()
                .map(|c| condition(c, input))
                .collect(),
        }
    }

    fn listener(
        &mut self,
        l: &Object,
        b: usize,
        boards: &[ArtboardDef],
        input: &Input,
    ) -> ListenerDef {
        let event = ListenerEvent::from_u32(l.uint(props::POINTER_EVENT));
        let target = l
            .reference(props::TARGET_ID)
            .and_then(|id| self.nodes.get(b)?.get(&id).copied());
        let mut nodes = Vec::new();
        if let (Some(t), Some(_), Some(board), true) =
            (target, event, boards.get(b), self.node_budget > 0)
        {
            let mut stack = vec![t];
            while let Some(n) = stack.pop().and_then(|i| board.nodes.get(i)) {
                self.walked += 1;
                if nodes.len() == self.node_budget {
                    // Over budget: this and every later listener is disabled,
                    // so at most one walk fails.
                    self.node_budget = 0;
                    nodes = Vec::new();
                    break;
                }
                nodes.push(n.id);
                stack.extend(n.children.iter().rev());
            }
            self.node_budget -= nodes.len();
        }
        let actions = self.listener_actions(l, input);
        ListenerDef {
            nodes,
            event: event.unwrap_or(ListenerEvent::Down),
            actions,
        }
    }

    fn key_listener(&self, k: &Object, input: &Input) -> KeyListenerDef {
        let down = KeyEventKind::from_u32(k.uint(props::KEY_EVENT)).unwrap_or(KeyEventKind::Down)
            == KeyEventKind::Down;
        KeyListenerDef {
            key_code: k.string(props::KEY_CODE).to_owned(),
            down,
            actions: self.listener_actions(k, input),
        }
    }

    fn listener_actions(&self, obj: &Object, input: &Input) -> Vec<ActionDef> {
        let kinds = [
            types::LISTENER_BOOL_CHANGE,
            types::LISTENER_NUMBER_CHANGE,
            types::LISTENER_TRIGGER_CHANGE,
            types::LISTENER_FIRE_EVENT,
        ];
        self.kids(obj, &kinds)
            .iter()
            .filter_map(|a| {
                Some(match a.type_key {
                    types::LISTENER_BOOL_CHANGE => ActionDef::Bool {
                        input: input(a, props::INPUT_ID, types::BOOL_INPUT)?,
                        change: BoolChange::from_u32(a.uint(props::BOOL_CHANGE))?,
                    },
                    types::LISTENER_NUMBER_CHANGE => ActionDef::Number {
                        input: input(a, props::INPUT_ID, types::NUMBER_INPUT)?,
                        value: Some(a.float(props::VALUE)).filter(|v| v.is_finite())?,
                    },
                    types::LISTENER_TRIGGER_CHANGE => ActionDef::Trigger {
                        input: input(a, props::INPUT_ID, types::TRIGGER_INPUT)?,
                    },
                    _ => ActionDef::Fire {
                        event: *self.events.get(&a.reference(props::EVENT_ID)?)?,
                    },
                })
            })
            .collect()
    }
}

fn condition(c: &Object, input: &Input) -> ConditionDef {
    let op = ConditionOp::from_u32(c.uint(props::OP));
    match c.type_key {
        types::BOOL_CONDITION => input(c, props::INPUT_ID, types::BOOL_INPUT)
            .zip(op)
            .map(|(input, op)| ConditionDef::Bool { input, op }),
        types::NUMBER_CONDITION => {
            input(c, props::INPUT_ID, types::NUMBER_INPUT)
                .zip(op)
                .map(|(input, op)| ConditionDef::Number {
                    input,
                    op,
                    value: c.float(props::VALUE),
                })
        }
        _ => input(c, props::INPUT_ID, types::TRIGGER_INPUT)
            .map(|input| ConditionDef::Trigger { input }),
    }
    .unwrap_or(ConditionDef::Never)
}

fn flag(o: &Object, key: u16) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

/// Stored numbers are always finite (Contracts, JSON encodings).
fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[cfg(test)]
#[path = "state_machine_tests.rs"]
mod tests;
