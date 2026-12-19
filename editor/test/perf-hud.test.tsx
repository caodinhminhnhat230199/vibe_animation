// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import type { PerfReport, ValidationReport } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';
import { decode } from '@vbie/web/render';
import { FpsMeter, PerfHud, budgetLevel, countFrame, formatBytes } from '../src/viewport/PerfHud';

const wasmBytes = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));

let core: EditorCore | undefined;

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  core?.free();
  core = undefined;
});

function makeCoreMocks(perf: PerfReport, val: ValidationReport, binLen = 2048) {
  return {
    perfReport: vi.fn(() => perf),
    validate: vi.fn(() => val),
    exportBinary: vi.fn(() => new Uint8Array(binLen)),
  };
}

describe('PerfHud', () => {
  it('stays_hidden_without_querying_core', () => {
    const mocks = makeCoreMocks(
      { drawListBytes: 100, drawCalls: 2, pathsDefined: 1, pathsUpdated: 0, masks: 0, saveLayers: 0, maxLayerDepth: 0, clipCalls: 0, vertices: 4, warnings: [] },
      { valid: true, minRuntime: { major: 1, minor: 0 }, objectCount: 2, artboardCount: 1, issues: [] },
    );
    render(<PerfHud core={mocks} docRevision={0} visible={false} />);
    expect(screen.queryByRole('region', { name: 'Performance HUD' })).toBeNull();
    expect(mocks.perfReport).not.toHaveBeenCalled();
    expect(mocks.validate).not.toHaveBeenCalled();
    expect(mocks.exportBinary).not.toHaveBeenCalled();
  });

  it('displays_metrics_and_budget_levels_without_requerying_on_fps_ticks', async () => {
    const mocks = makeCoreMocks(
      { drawListBytes: 4096, drawCalls: 120, pathsDefined: 4, pathsUpdated: 0, masks: 2, saveLayers: 2, maxLayerDepth: 2, clipCalls: 1, vertices: 24, warnings: ['drawCalls > 100'] },
      { valid: true, minRuntime: { major: 1, minor: 8 }, objectCount: 12, artboardCount: 1, issues: [] },
      2048,
    );
    const meter = new FpsMeter();
    render(<PerfHud core={mocks} docRevision={1} visible={true} frameSource={meter} />);

    expect(screen.getByText('120').closest('.perf-hud-cell')?.getAttribute('data-level')).toBe('danger');
    expect(screen.getByText('4').closest('.perf-hud-cell')?.getAttribute('data-level')).toBe('warn');
    expect(screen.getByText('v1.8')).toBeTruthy();
    expect(screen.getByText('drawCalls > 100')).toBeTruthy();
    await waitFor(() => expect(screen.getByText(/B|KiB/)).toBeTruthy());

    expect(mocks.perfReport).toHaveBeenCalledTimes(1);
    expect(mocks.validate).toHaveBeenCalledTimes(1);
    expect(mocks.exportBinary).toHaveBeenCalledTimes(1);

    act(() => {
      for (let i = 0; i <= 60; i++) meter.record(i * (1000 / 60));
    });
    expect(screen.getByText('60')).toBeTruthy();
    expect(mocks.perfReport).toHaveBeenCalledTimes(1);
    expect(mocks.validate).toHaveBeenCalledTimes(1);
    expect(mocks.exportBinary).toHaveBeenCalledTimes(1);

    expect(budgetLevel(10, 60, 100)).toBe('ok');
    expect(budgetLevel(80, 60, 100)).toBe('warn');
    expect(budgetLevel(120, 60, 100)).toBe('danger');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(2048)).toBe('2.0 KiB');
    expect(formatBytes(2 * 1024 * 1024)).toBe('2.00 MiB');
  });

  it('toggles_from_toolbar_view_menu', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(wasmBytes);
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    expect(screen.queryByRole('region', { name: 'Performance HUD' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'View options' }));
    const checkbox = screen.getByLabelText('Performance HUD');
    fireEvent.click(checkbox);

    expect(screen.getByRole('region', { name: 'Performance HUD' })).toBeTruthy();
    expect(ui.get().viewOptions?.showPerfHud).toBe(true);

    fireEvent.click(checkbox);
    expect(screen.queryByRole('region', { name: 'Performance HUD' })).toBeNull();
  });

  it('updates draw and layer counts from the displayed frame without a document revision', () => {
    const mocks = makeCoreMocks(
      { drawListBytes: 0, drawCalls: 0, pathsDefined: 0, pathsUpdated: 0, masks: 0, saveLayers: 0, maxLayerDepth: 0, clipCalls: 0, vertices: 0, warnings: [] },
      { valid: true, minRuntime: { major: 1, minor: 0 }, objectCount: 2, artboardCount: 1, issues: [] },
    );
    const meter = new FpsMeter();
    render(<PerfHud core={mocks} docRevision={1} visible frameSource={meter} />);
    act(() => meter.record(0, []));
    act(() => meter.record(16, [
      { op: 'maskBegin', mode: 0 },
      { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xff000000 } },
      { op: 'maskContent' },
      { op: 'effectBegin', opacity: 1, blend: 0, effect: 1, sigma: 2, tint: 0xff000000 },
      { op: 'fill', pathId: 2, rule: 0, paint: { kind: 'solid', argb: 0xff000000 } },
      { op: 'layerEnd' },
      { op: 'maskEnd' },
    ]));
    expect(screen.getByText('Draws').parentElement?.textContent).toBe('Draws2');
    expect(screen.getByText('Layers').parentElement?.textContent).toBe('Layers2');
    expect(mocks.perfReport).toHaveBeenCalledTimes(1);
    expect(mocks.validate).toHaveBeenCalledTimes(1);
  });

  it('counts the displayed frame exactly like the core perf report', async () => {
    core = await EditorCore.create(wasmBytes);
    for (const name of ['bounce', 'kitchen-sink', 'multi-effects', 'masks']) {
      core.open(new Uint8Array(readFileSync(join(import.meta.dirname, `../../fixtures/${name}.vbie.json`))));
      const perf = core.perfReport();
      expect(countFrame(decode(core.drawList())), name).toEqual({
        draws: perf.drawCalls,
        layers: perf.saveLayers + perf.masks,
        warnings: perf.warnings,
      });
    }
  });

  it('reports every core warning from the displayed frame', () => {
    const fill = { op: 'fill', pathId: 0, paint: { kind: 'solid', argb: 0 }, rule: 'nonzero' } as const;
    const nested = Array.from({ length: 9 }, () => ({ op: 'layerBegin', opacity: 1, blend: 'srcOver' }) as const);
    const masks = Array.from({ length: 5 }, () => ({ op: 'maskBegin', mode: 'alpha' }) as const);
    const frame = [...Array.from({ length: 101 }, () => fill), ...nested, ...masks, { op: 'vertices' }];
    expect(countFrame(frame as never)).toEqual({
      draws: 101,
      layers: 14,
      warnings: ['drawCalls > 100', 'saveLayers > 4', 'maxLayerDepth > 8', 'masks > 4'],
    });
    const sequential = Array.from({ length: 9 }, () => [{ op: 'layerBegin', opacity: 1, blend: 'srcOver' }, { op: 'layerEnd' }]).flat();
    expect(countFrame(sequential as never).warnings).toEqual(['saveLayers > 4']);
  });
});
