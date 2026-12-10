import { describe, expect, it } from 'vitest';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';
import { HandTool } from '../src/tools/hand';
import type { Tool } from '../src/tools/tool';

const p = (x: number, y: number, down = true) => ({ x, y, shift: false, alt: false, mod: false, down });

describe('HandTool', () => {
  it('hand_drag_pans', () => {
    const ui = createStore(initialUi);
    const hand: Tool = new HandTool(ui);
    expect(hand.cursor(p(0, 0, false))).toBe('grab');
    hand.down(p(10, 10));
    expect(hand.cursor(p(10, 10))).toBe('grabbing');
    hand.move(p(30, 15));
    expect(ui.get().camera).toEqual({ x: 20, y: 5, zoom: 1 });
    hand.up(p(30, 15, false));
    hand.move(p(50, 50, false));
    expect(ui.get().camera).toEqual({ x: 20, y: 5, zoom: 1 });
    expect(hand.cursor(p(50, 50, false))).toBe('grab');
  });
});
