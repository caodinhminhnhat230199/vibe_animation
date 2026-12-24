import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { POINTER } from '../src/core/types';
import { loadTemplate, TEMPLATES } from '../src/templates';

let core: EditorCore;
beforeAll(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
});

describe('templates', () => {
  it.each(TEMPLATES)('$id opens, is named, moves and answers its taps', async ({ id, poster, seconds, taps = [] }) => {
    core.open(await loadTemplate(id));
    const { width, height } = core.artboard()!;
    const machine = core.stateMachines()[0];
    const animation = core.animations()[0]!;
    // Every top layer says what it is: people and the AI Agent find parts by name.
    if (id !== 'year-recap') for (const layer of core.tree()!.children) expect(layer.name).not.toMatch(/^(Group|Shape|Text)?$/);
    expect(poster).toBeLessThanOrEqual(seconds);

    const frames = new Set<string>();
    const events: string[] = [];
    if (machine) core.playStart(machine.id);
    for (let i = 0; i < seconds * 30; i++) {
      const [from, to] = [i / 30, (i + 1) / 30];
      for (const [at, x, y] of taps) {
        expect(x > 0 && x < width && y > 0 && y < height).toBe(true);
        if (at < from || at >= to) continue;
        for (const kind of [POINTER.move, POINTER.down, POINTER.up]) core.playPointer(kind, x, y);
      }
      if (machine) {
        core.playAdvance(1 / 30);
        events.push(...core.playEvents().map((e) => e.name));
      }
      if (i % 5 === 0) frames.add(Buffer.from(machine ? core.drawList() : core.drawListAt({ animation: animation.id, time: from })).toString('base64'));
    }
    core.playStop();
    expect(frames.size).toBeGreaterThan(3);
    expect(events.length).toBeGreaterThanOrEqual(taps.length);
  });

  it('refuses an unknown name', async () => {
    await expect(loadTemplate('nope')).rejects.toThrow('No template nope');
  });
});
