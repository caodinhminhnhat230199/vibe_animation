import { describe, expect, it } from 'vitest';
import type { PaintInfo } from '../src/core/types';
import { alphaOf, hexOf, newDash, newFill, newStroke, newTrim, parseHex, swapPaint, toArgb } from '../src/panels/paint';

const BOX: [number, number, number, number] = [-50, -25, 50, 25];
const SOLID: PaintInfo = { id: 5, type: 'SolidColor', color: '#FF3B5BDB' };

describe('paint', () => {
  it('color_helpers', () => {
    expect(hexOf('#FF3B5BDB')).toBe('#3b5bdb');
    expect(alphaOf('#803B5BDB')).toBe(50);
    expect(alphaOf('#00FF0000')).toBe(0);
    expect(toArgb('#3b5bdb', 50)).toBe('#803B5BDB');
    expect(toArgb('#000000', 100)).toBe('#FF000000');
    expect(parseHex('3b5bdb')).toBe('#3b5bdb');
    expect(parseHex('#3B5BDB')).toBe('#3b5bdb');
    expect(parseHex('abc')).toBe('#aabbcc');
    expect(parseHex('xyz')).toBeNull();
  });

  it('new_paint_commands', () => {
    expect(newFill(2)).toEqual({ op: 'create', object: { type: 'Fill', parentId: 2, children: [{ type: 'SolidColor', props: { color: '#FFD9D9D9' } }] } });
    expect(newStroke(2)).toEqual({
      op: 'create',
      object: { type: 'Stroke', parentId: 2, props: { thickness: 1 }, children: [{ type: 'SolidColor', props: { color: '#FF000000' } }] },
    });
    expect(newTrim(9)).toEqual({ op: 'create', object: { type: 'TrimPath', parentId: 9 } });
    expect(newDash(7)).toEqual({
      op: 'create',
      object: { type: 'Dash', parentId: 7, children: [{ type: 'DashSegment', props: { length: 10 } }, { type: 'DashSegment', props: { length: 10 } }] },
    });
  });

  it('swap_paint_uses_box_defaults', () => {
    const stops = [{ type: 'GradientStop', props: { position: 0, color: '#FF3B5BDB' } }, { type: 'GradientStop', props: { position: 1, color: '#003B5BDB' } }];
    expect(swapPaint(4, SOLID, 'LinearGradient', BOX)).toEqual([
      { op: 'delete', id: 5 },
      { op: 'create', object: { type: 'LinearGradient', parentId: 4, props: { startX: -50, startY: 0, endX: 50, endY: 0 }, children: stops } },
    ]);
    expect(swapPaint(4, SOLID, 'RadialGradient', BOX)).toEqual([
      { op: 'delete', id: 5 },
      { op: 'create', object: { type: 'RadialGradient', parentId: 4, props: { centerX: 0, centerY: 0, radius: 50 }, children: stops } },
    ]);
    const gradient: PaintInfo = {
      id: 6, type: 'LinearGradient', startX: 0, startY: 0, endX: 1, endY: 0,
      stops: [{ id: 7, position: 0, color: '#FF112233' }, { id: 8, position: 1, color: '#FF445566' }],
    };
    expect(swapPaint(4, gradient, 'SolidColor', BOX)).toEqual([
      { op: 'delete', id: 6 },
      { op: 'create', object: { type: 'SolidColor', parentId: 4, props: { color: '#FF112233' } } },
    ]);
    const [, create] = swapPaint(4, SOLID, 'LinearGradient', null);
    expect(create).toMatchObject({ object: { props: { startX: -50, startY: 0, endX: 50, endY: 0 } } });
    expect(swapPaint(4, SOLID, 'SolidColor', BOX)).toEqual([]); // same type: nothing to do
  });
});
