//! Zero-dependency typed controller codegen (`--lang ts|dart`) for vbie documents.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use vbie_format::{Document, Object, Value};
use vbie_schema::{ViewModelKind, props, types};

#[derive(Debug, Clone, PartialEq, Eq)]
enum InputKind {
    Bool,
    Number,
    Trigger,
}

#[derive(Debug, Clone)]
struct InputSpec {
    name: String,
    kind: InputKind,
}

#[derive(Debug, Clone)]
struct StateMachineSpec {
    name: String,
    inputs: Vec<InputSpec>,
}

#[derive(Debug, Clone)]
struct VmPropSpec {
    /// Wire name (either bare property name or `"<instance>.<prop>"`).
    path: String,
    kind: ViewModelKind,
}

#[derive(Debug, Clone)]
struct DocSpec {
    class_name: String,
    artboards: Vec<String>,
    machines: Vec<StateMachineSpec>,
    events: Vec<String>,
    text_runs: Vec<String>,
    vm_props: Vec<VmPropSpec>,
}

pub(crate) fn generate(doc: &Document, stem: &str, lang: &str) -> Result<String, ()> {
    let spec = collect_spec(doc, stem);
    match lang {
        "ts" => Ok(emit_ts(&spec)),
        "dart" => Ok(emit_dart(&spec)),
        _ => Err(()),
    }
}

fn str_prop(obj: &Object, key: u16) -> String {
    match obj.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn collect_spec(doc: &Document, stem: &str) -> DocSpec {
    let base = to_pascal_ident(stem, "VbieDocument");
    let class_name = format!("{base}Controller");

    let mut artboards = Vec::new();
    let mut events = BTreeSet::new();
    let mut text_runs = BTreeSet::new();
    let mut vm_by_id: HashMap<u32, Vec<(String, ViewModelKind)>> = HashMap::new();
    let mut sm_objs: Vec<&Object> = Vec::new();
    let mut instances: Vec<&Object> = Vec::new();

    for obj in &doc.objects {
        match obj.type_key {
            types::ARTBOARD => {
                let n = str_prop(obj, props::NAME);
                if !n.is_empty() && !artboards.contains(&n) {
                    artboards.push(n);
                }
            }
            types::STATE_MACHINE => sm_objs.push(obj),
            types::EVENT => {
                let n = str_prop(obj, props::NAME);
                if !n.is_empty() {
                    events.insert(n);
                }
            }
            types::TEXT_RUN => {
                let n = str_prop(obj, props::NAME);
                if !n.is_empty() {
                    text_runs.insert(n);
                }
            }
            types::VIEW_MODEL_PROPERTY => {
                if let Some(vm_id) = obj.parent_id() {
                    let name = str_prop(obj, props::NAME);
                    if !name.is_empty() {
                        let kind = ViewModelKind::from_u32(obj.uint(props::VM_KIND))
                            .unwrap_or(ViewModelKind::Number);
                        vm_by_id.entry(vm_id).or_default().push((name, kind));
                    }
                }
            }
            types::COMPONENT_INSTANCE => instances.push(obj),
            _ => {}
        }
    }

    let mut machines = Vec::new();
    for sm in sm_objs {
        let sm_name = str_prop(sm, props::NAME);
        let mut seen = HashSet::new();
        let mut inputs = Vec::new();
        for obj in &doc.objects {
            if obj.parent_id() != Some(sm.id()) {
                continue;
            }
            let kind = match obj.type_key {
                types::BOOL_INPUT => InputKind::Bool,
                types::NUMBER_INPUT => InputKind::Number,
                types::TRIGGER_INPUT => InputKind::Trigger,
                _ => continue,
            };
            let name = str_prop(obj, props::NAME);
            if !name.is_empty() && seen.insert(name.clone()) {
                inputs.push(InputSpec { name, kind });
            }
        }
        machines.push(StateMachineSpec {
            name: sm_name,
            inputs,
        });
    }

    // Collect ViewModel properties: bare names for artboard-bound VMs (or all VMs),
    // plus dotted "<instance>.<prop>" paths for named ComponentInstances bound to a VM.
    let mut vm_seen = HashSet::new();
    let mut vm_props = Vec::new();
    let mut artboard_vms: HashSet<u32> = HashSet::new();
    for obj in &doc.objects {
        if obj.type_key == types::ARTBOARD
            && let Some(Value::Id(vm_id)) = obj.get(props::VIEW_MODEL_ID)
        {
            artboard_vms.insert(*vm_id);
        }
    }
    let mut vm_ids: Vec<u32> = vm_by_id.keys().copied().collect();
    vm_ids.sort_unstable();
    for vm_id in vm_ids {
        let include_bare = artboard_vms.is_empty() || artboard_vms.contains(&vm_id);
        if include_bare && let Some(list) = vm_by_id.get(&vm_id) {
            for (name, kind) in list {
                if vm_seen.insert(name.clone()) {
                    vm_props.push(VmPropSpec {
                        path: name.clone(),
                        kind: *kind,
                    });
                }
            }
        }
    }
    for inst in instances {
        let inst_name = str_prop(inst, props::NAME);
        if inst_name.is_empty() {
            continue;
        }
        let Some(Value::Id(vm_id)) = inst.get(props::VIEW_MODEL_ID) else {
            continue;
        };
        if let Some(list) = vm_by_id.get(vm_id) {
            for (name, kind) in list {
                let path = format!("{inst_name}.{name}");
                if vm_seen.insert(path.clone()) {
                    vm_props.push(VmPropSpec { path, kind: *kind });
                }
            }
        }
    }

    DocSpec {
        class_name,
        artboards,
        machines,
        events: events.into_iter().collect(),
        text_runs: text_runs.into_iter().collect(),
        vm_props,
    }
}

fn words(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(ch);
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::new();
    out.push(first.to_ascii_uppercase());
    for c in chars {
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn to_pascal_ident(raw: &str, fallback: &str) -> String {
    let parts = words(raw);
    if parts.is_empty() {
        return fallback.to_owned();
    }
    let mut out = String::new();
    for p in parts {
        out.push_str(&capitalize(&p));
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, 'V');
    }
    out
}

fn unique_ident(base: String, used: &mut HashSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    let mut idx = 2u32;
    loop {
        let candidate = format!("{base}{idx}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

fn ts_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

fn dart_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn union_type(items: &[String]) -> String {
    if items.is_empty() {
        "never".to_owned()
    } else {
        items
            .iter()
            .map(|s| ts_str(s))
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

fn emit_ts(spec: &DocSpec) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// Generated by vbie codegen-types. Do not edit.\n");

    let sm_names: Vec<String> = spec
        .machines
        .iter()
        .map(|m| m.name.clone())
        .filter(|n| !n.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let _ = writeln!(
        out,
        "export type ArtboardName = {};",
        union_type(&spec.artboards)
    );
    let _ = writeln!(
        out,
        "export type StateMachineName = {};",
        union_type(&sm_names)
    );
    let _ = writeln!(out, "export type EventName = {};", union_type(&spec.events));
    let _ = writeln!(
        out,
        "export type TextRunName = {};\n",
        union_type(&spec.text_runs)
    );

    let _ = writeln!(
        out,
        "export interface VbieViewModelLike {{\n  setNumber(name: string, value: number): void;\n  getNumber(name: string): number | undefined;\n  setBool(name: string, value: boolean): void;\n  getBool(name: string): boolean | undefined;\n  setString(name: string, value: string): void;\n  getString(name: string): string | undefined;\n  setColor(name: string, argb: number): void;\n  getColor(name: string): number | undefined;\n  fireTrigger(name: string): void;\n}}\n"
    );
    let _ = writeln!(
        out,
        "export interface VbiePlayerLike {{\n  setBool(name: string, value: boolean): void;\n  setNumber(name: string, value: number): void;\n  fireTrigger(name: string): void;\n  getBool?(name: string): boolean | undefined;\n  getNumber?(name: string): number | undefined;\n  setText(name: string, value: string): void;\n  getText(name: string): string | undefined;\n  viewModel?(): VbieViewModelLike | undefined;\n}}\n"
    );

    let _ = writeln!(out, "export class {} {{", spec.class_name);
    let _ = writeln!(
        out,
        "  static readonly EVENTS = [{}] as const;\n",
        spec.events
            .iter()
            .map(|e| ts_str(e))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        out,
        "  constructor(private readonly player: VbiePlayerLike) {{}}\n"
    );

    let mut used = HashSet::new();
    let mut emitted_inputs = HashSet::new();
    for sm in &spec.machines {
        for input in &sm.inputs {
            if !emitted_inputs.insert((input.name.clone(), format!("{:?}", input.kind))) {
                continue;
            }
            let base = to_pascal_ident(&input.name, "Input");
            let wire = ts_str(&input.name);
            match input.kind {
                InputKind::Bool => {
                    let setter = unique_ident(format!("set{base}"), &mut used);
                    let getter = unique_ident(format!("get{base}"), &mut used);
                    let _ = writeln!(
                        out,
                        "  {setter}(value: boolean): void {{ this.player.setBool({wire}, value); }}"
                    );
                    let _ = writeln!(
                        out,
                        "  {getter}(): boolean | undefined {{ return this.player.getBool?.({wire}); }}"
                    );
                }
                InputKind::Number => {
                    let setter = unique_ident(format!("set{base}"), &mut used);
                    let getter = unique_ident(format!("get{base}"), &mut used);
                    let _ = writeln!(
                        out,
                        "  {setter}(value: number): void {{ this.player.setNumber({wire}, value); }}"
                    );
                    let _ = writeln!(
                        out,
                        "  {getter}(): number | undefined {{ return this.player.getNumber?.({wire}); }}"
                    );
                }
                InputKind::Trigger => {
                    let fire = unique_ident(format!("fire{base}"), &mut used);
                    let _ = writeln!(
                        out,
                        "  {fire}(): void {{ this.player.fireTrigger({wire}); }}"
                    );
                }
            }
        }
    }

    for run in &spec.text_runs {
        let base = to_pascal_ident(run, "Text");
        let wire = ts_str(run);
        let setter = unique_ident(format!("setText{base}"), &mut used);
        let getter = unique_ident(format!("getText{base}"), &mut used);
        let _ = writeln!(
            out,
            "  {setter}(value: string): void {{ this.player.setText({wire}, value); }}"
        );
        let _ = writeln!(
            out,
            "  {getter}(): string | undefined {{ return this.player.getText({wire}); }}"
        );
    }

    for prop in &spec.vm_props {
        let base = to_pascal_ident(&prop.path, "Property");
        let wire = ts_str(&prop.path);
        match prop.kind {
            ViewModelKind::Number => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  {setter}(value: number): void {{ this.player.viewModel?.()?.setNumber({wire}, value); }}"
                );
                let _ = writeln!(
                    out,
                    "  {getter}(): number | undefined {{ return this.player.viewModel?.()?.getNumber({wire}); }}"
                );
            }
            ViewModelKind::Boolean => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  {setter}(value: boolean): void {{ this.player.viewModel?.()?.setBool({wire}, value); }}"
                );
                let _ = writeln!(
                    out,
                    "  {getter}(): boolean | undefined {{ return this.player.viewModel?.()?.getBool({wire}); }}"
                );
            }
            ViewModelKind::String | ViewModelKind::EnumKind => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  {setter}(value: string): void {{ this.player.viewModel?.()?.setString({wire}, value); }}"
                );
                let _ = writeln!(
                    out,
                    "  {getter}(): string | undefined {{ return this.player.viewModel?.()?.getString({wire}); }}"
                );
            }
            ViewModelKind::Color => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  {setter}(argb: number): void {{ this.player.viewModel?.()?.setColor({wire}, argb); }}"
                );
                let _ = writeln!(
                    out,
                    "  {getter}(): number | undefined {{ return this.player.viewModel?.()?.getColor({wire}); }}"
                );
            }
            ViewModelKind::Trigger => {
                let fire = unique_ident(format!("fireVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  {fire}(): void {{ this.player.viewModel?.()?.fireTrigger({wire}); }}"
                );
            }
        }
    }

    let _ = writeln!(out, "}}");
    out
}

fn emit_dart(spec: &DocSpec) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// Generated by vbie codegen-types. Do not edit.\n");
    let _ = writeln!(
        out,
        "abstract interface class VbieViewModelTarget {{\n  void setNumber(String name, double value);\n  double? getNumber(String name);\n  void setBool(String name, bool value);\n  bool? getBool(String name);\n  void setString(String name, String value);\n  String? getString(String name);\n  void setColor(String name, int argb);\n  int? getColor(String name);\n  void fireTrigger(String name);\n}}\n"
    );
    let _ = writeln!(
        out,
        "abstract interface class VbiePlayerTarget {{\n  void setBool(String name, bool value);\n  bool? getBool(String name);\n  void setNumber(String name, double value);\n  double? getNumber(String name);\n  void fireTrigger(String name);\n  void setText(String name, String value);\n  String? getText(String name);\n  VbieViewModelTarget get viewModel;\n}}\n"
    );

    let _ = writeln!(out, "class {} {{", spec.class_name);
    let _ = writeln!(out, "  const {}(this.player);\n", spec.class_name);
    let _ = writeln!(out, "  final VbiePlayerTarget player;\n");

    let mut used = HashSet::new();
    if !spec.events.is_empty() {
        let _ = writeln!(
            out,
            "  static const List<String> events = <String>[{}];\n",
            spec.events
                .iter()
                .map(|e| dart_str(e))
                .collect::<Vec<_>>()
                .join(", ")
        );
    } else {
        let _ = writeln!(out, "  static const List<String> events = <String>[];\n");
    }

    let mut emitted_inputs = HashSet::new();
    for sm in &spec.machines {
        for input in &sm.inputs {
            if !emitted_inputs.insert((input.name.clone(), format!("{:?}", input.kind))) {
                continue;
            }
            let base = to_pascal_ident(&input.name, "Input");
            let wire = dart_str(&input.name);
            match input.kind {
                InputKind::Bool => {
                    let setter = unique_ident(format!("set{base}"), &mut used);
                    let getter = unique_ident(format!("get{base}"), &mut used);
                    let _ = writeln!(
                        out,
                        "  void {setter}(bool value) => player.setBool({wire}, value);"
                    );
                    let _ = writeln!(out, "  bool? {getter}() => player.getBool({wire});");
                }
                InputKind::Number => {
                    let setter = unique_ident(format!("set{base}"), &mut used);
                    let getter = unique_ident(format!("get{base}"), &mut used);
                    let _ = writeln!(
                        out,
                        "  void {setter}(double value) => player.setNumber({wire}, value);"
                    );
                    let _ = writeln!(out, "  double? {getter}() => player.getNumber({wire});");
                }
                InputKind::Trigger => {
                    let fire = unique_ident(format!("fire{base}"), &mut used);
                    let _ = writeln!(out, "  void {fire}() => player.fireTrigger({wire});");
                }
            }
        }
    }

    for run in &spec.text_runs {
        let base = to_pascal_ident(run, "Text");
        let wire = dart_str(run);
        let setter = unique_ident(format!("setText{base}"), &mut used);
        let getter = unique_ident(format!("getText{base}"), &mut used);
        let _ = writeln!(
            out,
            "  void {setter}(String value) => player.setText({wire}, value);"
        );
        let _ = writeln!(out, "  String? {getter}() => player.getText({wire});");
    }

    for prop in &spec.vm_props {
        let base = to_pascal_ident(&prop.path, "Property");
        let wire = dart_str(&prop.path);
        match prop.kind {
            ViewModelKind::Number => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  void {setter}(double value) => player.viewModel.setNumber({wire}, value);"
                );
                let _ = writeln!(
                    out,
                    "  double? {getter}() => player.viewModel.getNumber({wire});"
                );
            }
            ViewModelKind::Boolean => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  void {setter}(bool value) => player.viewModel.setBool({wire}, value);"
                );
                let _ = writeln!(
                    out,
                    "  bool? {getter}() => player.viewModel.getBool({wire});"
                );
            }
            ViewModelKind::String | ViewModelKind::EnumKind => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  void {setter}(String value) => player.viewModel.setString({wire}, value);"
                );
                let _ = writeln!(
                    out,
                    "  String? {getter}() => player.viewModel.getString({wire});"
                );
            }
            ViewModelKind::Color => {
                let setter = unique_ident(format!("setVm{base}"), &mut used);
                let getter = unique_ident(format!("getVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  void {setter}(int argb) => player.viewModel.setColor({wire}, argb);"
                );
                let _ = writeln!(
                    out,
                    "  int? {getter}() => player.viewModel.getColor({wire});"
                );
            }
            ViewModelKind::Trigger => {
                let fire = unique_ident(format!("fireVm{base}"), &mut used);
                let _ = writeln!(
                    out,
                    "  void {fire}() => player.viewModel.fireTrigger({wire});"
                );
            }
        }
    }

    // Keep to_camel_ident exercised? Wait: remove unused helper if not needed.
    let _ = writeln!(out, "}}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_hostile_and_colliding_names() {
        assert_eq!(
            to_pascal_ident("123-btn! class", "Fallback"),
            "V123BtnClass"
        );
        let mut used = HashSet::new();
        assert_eq!(unique_ident("setFoo".into(), &mut used), "setFoo");
        assert_eq!(unique_ident("setFoo".into(), &mut used), "setFoo2");
        assert_eq!(dart_str("it's $cost\\n"), "'it\\'s \\$cost\\\\n'");
    }
}
