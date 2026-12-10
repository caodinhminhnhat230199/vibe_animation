// @vitest-environment jsdom
import { cleanup, fireEvent, render } from '@testing-library/react';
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
    vi.unstubAllGlobals();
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

  it('offers_keys_to_the_tool_first_and_forwards_dblclick', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {} } as unknown as EditorCore;
    const tool = { ...fake(), key: vi.fn(() => true), dblclick: vi.fn() };
    const undo = vi.fn();
    const view = render(<Viewport core={core} ui={createStore(initialUi)} tool={tool} actions={{ undo }} />);
    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    expect(tool.key).toHaveBeenCalledOnce();
    expect(undo).not.toHaveBeenCalled();
    tool.key.mockReturnValue(false);
    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    expect(undo).toHaveBeenCalledOnce();
    fireEvent.doubleClick(view.container.querySelector('canvas') as HTMLCanvasElement, { clientX: 5, clientY: 6 });
    expect(tool.dblclick).toHaveBeenCalledWith(expect.objectContaining({ x: 5, y: 6 }));
  });
});
