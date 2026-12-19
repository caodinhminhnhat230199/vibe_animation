// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { CodeHandoffPanel } from '../src/panels/CodeHandoffPanel';
import { generateHandoffCode, type HandoffSpec } from '../src/panels/handoff';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

const wasmBytes = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const buttonFile = readFileSync(join(import.meta.dirname, '../../fixtures/button.vbie.json'));

const sampleSpec: HandoffSpec = {
  fileName: 'neon-btn.vbie.json',
  artboardName: 'Main',
  machines: [{
    id: 10,
    name: 'Button',
    inputs: [
      { id: 1, type: 'bool', name: 'hover', value: true },
      { id: 2, type: 'number', name: 'progress', value: 0.5 },
      { id: 3, type: 'trigger', name: 'pressed' },
    ],
    layers: [],
    listeners: [],
  }],
  events: [{ id: 20, name: "it's $done", payload: '' }],
  textRuns: ['label'],
  viewModels: {
    viewModels: [{
      id: 30,
      name: 'ButtonVM',
      properties: [
        { id: 31, name: 'count', vmKind: 'number', numberValue: 3, boolDefault: false, stringValue: '', colorDefault: '#FF000000', enumValues: '' },
        { id: 32, name: 'title', vmKind: 'string', numberValue: 0, boolDefault: false, stringValue: 'Go', colorDefault: '#FF000000', enumValues: '' },
        { id: 33, name: 'tint', vmKind: 'color', numberValue: 0, boolDefault: false, stringValue: '', colorDefault: '#FF00FF88', enumValues: '' },
      ],
    }],
    bindings: [],
  },
};

let core: EditorCore | undefined;

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  core?.free();
  core = undefined;
});

describe('CodeHandoffPanel', () => {
  it('generates_react_web_and_flutter_snippets_with_safe_escaping', () => {
    const react = generateHandoffCode(sampleSpec, 'react');
    expect(react).toContain('@vbie/react');
    expect(react).toContain('stateMachine={"Button"}');
    expect(react).toContain('ref.current?.setBool("hover", true)');
    expect(react).toContain('ref.current?.setNumber("progress", 0.5)');
    expect(react).toContain('ref.current?.fireTrigger("pressed")');
    expect(react).toContain('ref.current?.setText("label"');
    expect(react).toContain('ref.current?.viewModel()?.setNumber("count", 3)');

    const web = generateHandoffCode(sampleSpec, 'web');
    expect(web).toContain('@vbie/web');
    expect(web).toContain('export async function createAnimation(canvas: HTMLCanvasElement)');
    expect(web).toContain('VbiePlayer.create({\n    canvas,\n    src: "./neon-btn.vbie",');
    expect(web).toContain('player.setBool("hover", true)');
    expect(web).toContain('player.viewModel().setColor("tint", 0xFF00FF88)');

    const flutter = generateHandoffCode(sampleSpec, 'flutter');
    expect(flutter).toContain('package:vbie_flutter/vbie_flutter.dart');
    expect(flutter).toContain('Widget buildAnimation(VbieController controller) => VbieView(');
    expect(flutter).toContain('void applyAnimationState(VbieController controller) {');
    expect(flutter).toContain("controller.setBool('hover', true)");
    expect(flutter).toContain("controller.viewModel.setString('title', \"Go\")".replaceAll('"', "'"));
    expect(flutter).toContain("it's $done");
  });

  it('switches_targets_and_copies_snippet', () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });

    render(<CodeHandoffPanel spec={sampleSpec} />);
    expect(screen.getByText(/@vbie\/react/)).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: 'Flutter' }));
    expect(screen.getByText(/VbieSource\.asset/)).toBeTruthy();
    expect(screen.getByText(/--lang dart/)).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Copy' }));
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: 'Copied!' })).toBeTruthy();
  });

  it('code_tab_remains_interactive_during_preview', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(wasmBytes);
    core.open(buttonFile);
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(ui.get().preview).toBe(true);
    expect((screen.getByRole('tab', { name: 'AI Agent' }) as HTMLButtonElement).disabled).toBe(true);

    const codeTab = screen.getByRole('tab', { name: 'Code' }) as HTMLButtonElement;
    expect(codeTab.disabled).toBe(false);
    fireEvent.click(codeTab);
    expect(screen.getByLabelText('Code handoff')).toBeTruthy();
    expect(screen.getByText(/stateMachine=\{"Button"\}/)).toBeTruthy();
    expect(screen.getByText(/setBool\("hover"/)).toBeTruthy();
  });
});
