use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
        .join(name)
}

#[test]
fn codegen_types_emits_ts_and_dart_for_button_and_components_vm() {
    let bin = env!("CARGO_BIN_EXE_vbie");

    let out = Command::new(bin)
        .args([
            "codegen-types",
            fixture("button.vbie.json").to_str().unwrap(),
            "--lang",
            "ts",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ts = String::from_utf8(out.stdout).unwrap();
    assert!(ts.contains("export class ButtonController"));
    assert!(ts.contains("setHover(value: boolean)"));
    assert!(ts.contains("fireSuccess()"));

    let out = Command::new(bin)
        .args([
            "codegen-types",
            fixture("components-vm.vbie.json").to_str().unwrap(),
            "--lang",
            "dart",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dart = String::from_utf8(out.stdout).unwrap();
    assert!(dart.contains("class ComponentsVmController"));
    assert!(dart.contains("VbieViewModelTarget"));
    assert!(dart.contains("ComponentsVmController.fromBindings(VbiePlayerBindings bindings)"));
    assert!(dart.contains("_ViewModelAdapter(bindings.viewModel)"));

    assert!(dart.contains("player.viewModel"));
    assert!(dart.contains(
        "void setVmLeftRadius(double value) => player.viewModel.setNumber('left.radius', value);"
    ));
}

#[test]
fn codegen_types_handles_hostile_names_and_bad_lang() {
    let bin = env!("CARGO_BIN_EXE_vbie");
    let dir = std::env::temp_dir().join(format!("vbie-codegen-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("123-class.vbie.json");
    let out_ts = dir.join("out.ts");
    std::fs::write(
        &input,
        r#"{
  "format": "vbie",
  "version": { "major": 1, "minor": 8 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Main", "width": 100, "height": 100 },
    { "type": "StateMachine", "id": 2, "name": "class", "parentId": 1 },
    { "type": "BoolInput", "id": 3, "parentId": 2, "name": "123-btn!" },
    { "type": "BoolInput", "id": 4, "parentId": 2, "name": "123 btn" },
    { "type": "Event", "id": 5, "name": "it's $1" }
  ]
}"#,
    )
    .unwrap();

    let out = Command::new(bin)
        .args([
            "codegen-types",
            input.to_str().unwrap(),
            "--lang",
            "ts",
            "--out",
            out_ts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ts = std::fs::read_to_string(&out_ts).unwrap();
    assert!(ts.contains("export class V123ClassController"));
    assert!(ts.contains("setV123Btn("));
    assert!(ts.contains("setV123Btn2("));
    assert!(ts.contains("it's $1"));

    let bad = Command::new(bin)
        .args(["codegen-types", input.to_str().unwrap(), "--lang", "rust"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
