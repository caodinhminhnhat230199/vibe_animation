// @vitest-environment jsdom
import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';
import type { Tool } from '../src/tools/tool';
import { Viewport } from '../src/viewport/Viewport';

const fake = (): Tool => ({ down() {}, move() {}, up() {}, cancel() {}, cursor: () => 'default', finish: vi.fn() });

describe('Viewport', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('finishes_the_previous_tool_on_change_and_unmount', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null); // no 2D canvas in jsdom: the drawing effect bails out
    const core = {} as EditorCore;
    const ui = createStore(initialUi);
    const [pen, other] = [fake(), fake()];
    const view = render(<Viewport core={core} ui={ui} tool={pen} />);
    expect(pen.finish).not.toHaveBeenCalled();
    view.rerender(<Viewport core={core} ui={ui} tool={other} />);
    expect(pen.finish).toHaveBeenCalledOnce();
    view.unmount();
    expect(other.finish).toHaveBeenCalledOnce();
    expect(pen.finish).toHaveBeenCalledOnce();
  });
});
