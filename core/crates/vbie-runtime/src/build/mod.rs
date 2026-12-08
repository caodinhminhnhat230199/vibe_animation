//! Builds the immutable model from a validated document. Lookups that miss
//! (unknown parents, wrong types) are skipped: validation already reported them.

mod anim;
mod scene;
pub(crate) mod slots;

use std::collections::HashMap;

use vbie_format::Object;
use vbie_schema::{props, types};

use crate::model::artboard::ArtboardDef;
use scene::SceneBuilder;

pub(crate) fn artboards(objs: &[Object]) -> Vec<ArtboardDef> {
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, o) in objs.iter().enumerate() {
        if let Some(p) = o.parent_id() {
            children.entry(p).or_default().push(i);
        }
    }
    let mut boards: Vec<ArtboardDef> = objs
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .map(|o| {
            let mut b = SceneBuilder {
                objs,
                children: &children,
                nodes: Vec::new(),
                paths: Vec::new(),
                slots: Default::default(),
            };
            let roots = b.nodes_under(o, 0);
            ArtboardDef {
                name: o.string(props::NAME).to_owned(),
                width: o.float(props::WIDTH),
                height: o.float(props::HEIGHT),
                roots,
                nodes: b.nodes,
                paths: b.paths,
                slots: b.slots,
                animations: Vec::new(),
            }
        })
        .collect();
    anim::add_animations(objs, &mut boards);
    boards
}
