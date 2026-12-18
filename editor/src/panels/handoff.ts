import { displayName } from '../io/files';
import type { EventInfo, StateMachineInfo, ViewModelsInfo } from '../core/types';

export type HandoffTarget = 'react' | 'web' | 'flutter';

export interface HandoffSpec {
  fileName: string;
  artboardName: string;
  machines: readonly StateMachineInfo[];
  events: readonly EventInfo[];
  textRuns: readonly string[];
  viewModels: ViewModelsInfo;
}

function dartStr(value: string): string {
  return `'${value
    .replaceAll('\\', '\\\\')
    .replaceAll("'", "\\'")
    .replaceAll('$', '\\$')
    .replaceAll('\n', '\\n')
    .replaceAll('\r', '\\r')
    .replaceAll('\t', '\\t')}'`;
}

function jsStr(value: string): string {
  return JSON.stringify(value);
}

/** Generates copy-pasteable React, Web, or Flutter integration snippets for the active document. */
export function generateHandoffCode(spec: HandoffSpec, target: HandoffTarget): string {
  const stem = displayName(spec.fileName) || 'animation';
  const file = `${stem}.vbie`;
  const machine = spec.machines[0] ?? null;
  const inputs = machine?.inputs ?? [];
  const vmProps = spec.viewModels.viewModels.flatMap((vm) => vm.properties);

  if (target === 'react') {
    const lines: string[] = [
      "import { useRef } from 'react';",
      "import { VbiePlayer, type VbieHandle } from '@vbie/react';",
      '',
      'export function AnimatedAsset() {',
      '  const ref = useRef<VbieHandle>(null);',
      '',
      '  const applyState = () => {',
    ];
    for (const input of inputs) {
      if (input.type === 'bool') lines.push(`    ref.current?.setBool(${jsStr(input.name)}, ${input.value ? 'true' : 'false'});`);
      else if (input.type === 'number') lines.push(`    ref.current?.setNumber(${jsStr(input.name)}, ${input.value});`);
      else lines.push(`    ref.current?.fireTrigger(${jsStr(input.name)});`);
    }
    for (const run of spec.textRuns) {
      lines.push(`    ref.current?.setText(${jsStr(run)}, 'Hello');`);
    }
    for (const prop of vmProps) {
      if (prop.vmKind === 'number') lines.push(`    ref.current?.viewModel()?.setNumber(${jsStr(prop.name)}, ${prop.numberValue});`);
      else if (prop.vmKind === 'boolean') lines.push(`    ref.current?.viewModel()?.setBool(${jsStr(prop.name)}, ${prop.boolDefault ? 'true' : 'false'});`);
      else if (prop.vmKind === 'color') lines.push(`    ref.current?.viewModel()?.setColor(${jsStr(prop.name)}, 0x${prop.colorDefault.replace('#', '') || 'FF000000'});`);
      else if (prop.vmKind === 'trigger') lines.push(`    ref.current?.viewModel()?.fireTrigger(${jsStr(prop.name)});`);
      else lines.push(`    ref.current?.viewModel()?.setString(${jsStr(prop.name)}, ${jsStr(prop.stringValue)});`);
    }
    lines.push('  };', '');
    lines.push('  return (');
    lines.push('    <VbiePlayer');
    lines.push('      ref={ref}');
    lines.push(`      src={${jsStr(`./${file}`)}}`);
    if (spec.artboardName) lines.push(`      artboard={${jsStr(spec.artboardName)}}`);
    if (machine?.name) lines.push(`      stateMachine={${jsStr(machine.name)}}`);
    lines.push('      onClick={applyState}');
    if (spec.events.length > 0) {
      lines.push('      onEvent={(e) => {');
      lines.push(`        // Events: ${spec.events.map((ev) => ev.name).join(', ')}`);
      lines.push('        console.log(e.name, e.payload);');
      lines.push('      }}');
    }
    lines.push('    />');
    lines.push('  );');
    lines.push('}');
    return lines.join('\n');
  }

  if (target === 'web') {
    const lines: string[] = [
      "import { VbiePlayer } from '@vbie/web';",
      '',
      `const res = await fetch(${jsStr(`./${file}`)});`,
      'const bytes = new Uint8Array(await res.arrayBuffer());',
      'const player = await VbiePlayer.create(canvas, bytes, {',
    ];
    if (spec.artboardName) lines.push(`  artboard: ${jsStr(spec.artboardName)},`);
    if (machine?.name) lines.push(`  stateMachine: ${jsStr(machine.name)},`);
    lines.push('});');
    if (spec.events.length > 0) {
      lines.push("player.on('event', (e) => {");
      lines.push(`  // Events: ${spec.events.map((ev) => ev.name).join(', ')}`);
      lines.push('  console.log(e.name, e.payload);');
      lines.push('});');
    }
    for (const input of inputs) {
      if (input.type === 'bool') lines.push(`player.setBool(${jsStr(input.name)}, ${input.value ? 'true' : 'false'});`);
      else if (input.type === 'number') lines.push(`player.setNumber(${jsStr(input.name)}, ${input.value});`);
      else lines.push(`player.fireTrigger(${jsStr(input.name)});`);
    }
    for (const run of spec.textRuns) {
      lines.push(`player.setText(${jsStr(run)}, 'Hello');`);
    }
    for (const prop of vmProps) {
      if (prop.vmKind === 'number') lines.push(`player.viewModel().setNumber(${jsStr(prop.name)}, ${prop.numberValue});`);
      else if (prop.vmKind === 'boolean') lines.push(`player.viewModel().setBool(${jsStr(prop.name)}, ${prop.boolDefault ? 'true' : 'false'});`);
      else if (prop.vmKind === 'color') lines.push(`player.viewModel().setColor(${jsStr(prop.name)}, 0x${prop.colorDefault.replace('#', '') || 'FF000000'});`);
      else if (prop.vmKind === 'trigger') lines.push(`player.viewModel().fireTrigger(${jsStr(prop.name)});`);
      else lines.push(`player.viewModel().setString(${jsStr(prop.name)}, ${jsStr(prop.stringValue)});`);
    }
    return lines.join('\n');
  }

  const lines: string[] = [
    "import 'package:flutter/widgets.dart';",
    "import 'package:vbie_flutter/vbie_flutter.dart';",
    '',
    'final controller = VbieController();',
    '',
    'VbieView(',
    `  source: VbieSource.asset(${dartStr(`assets/${file}`)}),`,
    '  controller: controller,',
  ];
  if (spec.artboardName) lines.push(`  artboard: ${dartStr(spec.artboardName)},`);
  if (machine?.name) lines.push(`  stateMachine: ${dartStr(machine.name)},`);
  if (spec.events.length > 0) {
    lines.push('  onEvent: (event) {');
    lines.push(`    // Events: ${spec.events.map((ev) => ev.name).join(', ')}`);
    lines.push('    debugPrint(event.name);');
    lines.push('  },');
  }
  lines.push(');');
  for (const input of inputs) {
    if (input.type === 'bool') lines.push(`controller.setBool(${dartStr(input.name)}, ${input.value ? 'true' : 'false'});`);
    else if (input.type === 'number') lines.push(`controller.setNumber(${dartStr(input.name)}, ${input.value});`);
    else lines.push(`controller.fireTrigger(${dartStr(input.name)});`);
  }
  for (const run of spec.textRuns) {
    lines.push(`controller.setText(${dartStr(run)}, 'Hello');`);
  }
  for (const prop of vmProps) {
    if (prop.vmKind === 'number') lines.push(`controller.viewModel.setNumber(${dartStr(prop.name)}, ${prop.numberValue});`);
    else if (prop.vmKind === 'boolean') lines.push(`controller.viewModel.setBool(${dartStr(prop.name)}, ${prop.boolDefault ? 'true' : 'false'});`);
    else if (prop.vmKind === 'color') lines.push(`controller.viewModel.setColor(${dartStr(prop.name)}, 0x${prop.colorDefault.replace('#', '') || 'FF000000'});`);
    else if (prop.vmKind === 'trigger') lines.push(`controller.viewModel.fireTrigger(${dartStr(prop.name)});`);
    else lines.push(`controller.viewModel.setString(${dartStr(prop.name)}, ${dartStr(prop.stringValue)});`);
  }
  return lines.join('\n');
}
