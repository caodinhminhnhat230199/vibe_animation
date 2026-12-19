//! Structural Dart callbacks and adapters for the nominal controller interfaces.

use std::fmt::Write as _;

struct Method {
    result: &'static str,
    name: &'static str,
    parameters: &'static str,
    arguments: &'static str,
}

const fn set(name: &'static str, parameters: &'static str, arguments: &'static str) -> Method {
    Method {
        result: "void",
        name,
        parameters,
        arguments,
    }
}

const fn get(name: &'static str, result: &'static str) -> Method {
    Method {
        result,
        name,
        parameters: "String name",
        arguments: "name",
    }
}

const BOOL: Method = set("setBool", "String name, bool value", "name, value");
const NUMBER: Method = set("setNumber", "String name, double value", "name, value");
const TRIGGER: Method = set("fireTrigger", "String name", "name");

const PLAYER_METHODS: &[Method] = &[
    BOOL,
    get("getBool", "bool?"),
    NUMBER,
    get("getNumber", "double?"),
    TRIGGER,
    set("setText", "String name, String value", "name, value"),
    get("getText", "String?"),
];

const VM_METHODS: &[Method] = &[
    NUMBER,
    get("getNumber", "double?"),
    BOOL,
    get("getBool", "bool?"),
    set("setString", "String name, String value", "name, value"),
    get("getString", "String?"),
    set("setColor", "String name, int argb", "name, argb"),
    get("getColor", "int?"),
    TRIGGER,
];

pub(super) fn emit(out: &mut String) {
    emit_target(out, "ViewModel", VM_METHODS, false);
    emit_target(out, "Player", PLAYER_METHODS, true);
}

fn emit_target(out: &mut String, target: &str, methods: &[Method], has_vm: bool) {
    let interface = format!("Vbie{target}Target");
    let record = format!("Vbie{target}Bindings");
    let adapter = format!("_{target}Adapter");
    let _ = writeln!(out, "abstract interface class {interface} {{");
    for Method {
        result,
        name,
        parameters,
        ..
    } in methods
    {
        let _ = writeln!(out, "  {result} {name}({parameters});");
    }
    if has_vm {
        let _ = writeln!(out, "  VbieViewModelTarget get viewModel;");
    }
    let _ = writeln!(out, "}}\n");

    let _ = writeln!(out, "typedef {record} = ({{");
    for Method {
        result,
        name,
        parameters,
        ..
    } in methods
    {
        let _ = writeln!(out, "  {result} Function({parameters}) {name},");
    }
    if has_vm {
        let _ = writeln!(out, "  VbieViewModelBindings viewModel,");
    }
    let _ = writeln!(out, "}});\n");

    let _ = writeln!(out, "class {adapter} implements {interface} {{");
    let _ = writeln!(
        out,
        "  {adapter}({record} bindings) : _bindings = bindings{};",
        if has_vm {
            ", viewModel = _ViewModelAdapter(bindings.viewModel)"
        } else {
            ""
        }
    );
    let _ = writeln!(out, "  final {record} _bindings;");
    if has_vm {
        let _ = writeln!(out, "  @override\n  final VbieViewModelTarget viewModel;");
    }
    for Method {
        result,
        name,
        parameters,
        arguments,
    } in methods
    {
        let _ = writeln!(
            out,
            "  @override\n  {result} {name}({parameters}) => _bindings.{name}({arguments});"
        );
    }
    let _ = writeln!(out, "}}\n");
}
