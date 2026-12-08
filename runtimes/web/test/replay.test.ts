import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { decode } from '../src/render/decode';
import { PathCache, replay } from '../src/render/replay';

const golden = new URL('../../../fixtures/golden/bounce/', import.meta.url);

function fakeCtx() {
  const calls: string[] = [];
  const ctx = {
    fillStyle: '',
    save: () => calls.push('save'),
    restore: () => calls.push('restore'),
    transform: () => calls.push('transform'),
    fill: () => calls.push('fill'),
  };
  return { ctx: ctx as unknown as CanvasRenderingContext2D, calls, raw: ctx };
}

// Path2D does not exist in Node; a stub is enough because the fake ctx ignores it.
class FakePath2D {
  moveTo() {}
  lineTo() {}
  bezierCurveTo() {}
  closePath() {}
}
globalThis.Path2D = FakePath2D as unknown as typeof Path2D;

describe('replay', () => {
  it('replays_into_fake_context', () => {
    const cmds = decode(new Uint8Array(readFileSync(new URL('t0500.bin', golden))));
    const { ctx, calls, raw } = fakeCtx();
    replay(ctx, cmds, new PathCache());
    expect(calls).toEqual(['save', 'transform', 'save', 'transform', 'fill', 'restore', 'restore']);
    expect(raw.fillStyle).toBe('rgba(59,91,219,1)');
  });

  it('cache_cleared_triggers_missing_path_skip', () => {
    const { ctx, calls } = fakeCtx();
    expect(() =>
      replay(ctx, [{ op: 'fill', pathId: 9, rule: 0, paint: { kind: 'solid', argb: 0xff000000 } }], new PathCache()),
    ).not.toThrow();
    expect(calls).toEqual([]);
  });
});
