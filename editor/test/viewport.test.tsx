// @vitest-environment jsdom
import { cleanup, fireEvent, render } from '@testing-library/react';
import { Replayer } from '@vbie/web/render';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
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

  it('clears cached drawing assets when a new document replaces the current one', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const clear = vi.spyOn(Replayer.prototype, 'clear');
    let notify = () => {};
    const core = {
      generation: 0, invalidateDraw: vi.fn(),
      subscribe: (callback: () => void) => { notify = callback; return () => {}; },
    };
    render(<Viewport core={core as unknown as EditorCore} ui={createStore(initialUi)} tool={fake()} />);
    notify();
    expect(clear).not.toHaveBeenCalled();
    core.generation++;
    notify();
    expect(clear).toHaveBeenCalledOnce();
    expect(core.invalidateDraw).toHaveBeenCalledTimes(2);
  });

  it('offers_keys_to_the_tool_first_and_forwards_dblclick', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {} } as unknown as EditorCore;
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

  it('blocks_clipboard_events_and_mod_keys_mid_drag', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {} } as unknown as EditorCore;
    const tool = fake();
    const view = render(<Viewport core={core} ui={createStore(initialUi)} tool={tool} />);
    const canvas = view.container.querySelector('canvas') as HTMLCanvasElement;
    canvas.setPointerCapture = vi.fn(); // not in jsdom
    const app = vi.fn(); // App's own clipboard listener (bubble phase on window)
    window.addEventListener('paste', app);
    window.addEventListener('copy', app);
    const pointer = (type: string, buttons: number) => {
      const e = new MouseEvent(type, { bubbles: true, button: 0, buttons, clientX: 5, clientY: 5 });
      Object.defineProperties(e, { isPrimary: { value: true }, pointerId: { value: 1 } }); // no PointerEvent in jsdom
      canvas.dispatchEvent(e);
    };
    const clip = (type: string) => {
      const e = new Event(type, { bubbles: true, cancelable: true });
      document.body.dispatchEvent(e);
      return e.defaultPrevented;
    };
    try {
      pointer('pointerdown', 1);
      expect(clip('paste')).toBe(true);
      expect(clip('copy')).toBe(true);
      expect(app).not.toHaveBeenCalled();
      const key = new KeyboardEvent('keydown', { key: 'v', code: 'KeyV', metaKey: true, cancelable: true });
      window.dispatchEvent(key);
      expect(key.defaultPrevented).toBe(true);
      pointer('pointerup', 0);
      expect(clip('paste')).toBe(false);
      expect(app).toHaveBeenCalledOnce(); // after the drag it reaches App again
    } finally {
      window.removeEventListener('paste', app);
      window.removeEventListener('copy', app);
    }
  });

  it('drops_svg_and_picture_files_at_the_artboard_point', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {} } as unknown as EditorCore;
    const ui = createStore({ ...initialUi, camera: { x: 10, y: 20, zoom: 2 } });
    const onDropFiles = vi.fn();
    const view = render(<Viewport core={core} ui={ui} tool={fake()} onDropFiles={onDropFiles} />);
    const canvas = view.container.querySelector('canvas') as HTMLCanvasElement;
    const svg = new File(['<svg/>'], 'a.svg');
    const typed = new File(['<svg/>'], 'logo', { type: 'image/svg+xml' });
    const png = new File([''], 'b.png', { type: 'image/png' });
    const pdf = new File([''], 'c.pdf', { type: 'application/pdf' });
    const drop = (target: EventTarget, files: File[]) => {
      const e = new MouseEvent('drop', { bubbles: true, cancelable: true, clientX: 110, clientY: 220 }); // jsdom rect: 0, 0
      Object.defineProperty(e, 'dataTransfer', { value: { types: ['Files'], files } });
      target.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(drop(canvas, [svg, png, pdf, typed])).toBe(true);
    expect(onDropFiles).toHaveBeenCalledWith([svg, png, typed], [50, 100]);
    expect(drop(canvas, [pdf])).toBe(true);
    expect(onDropFiles).toHaveBeenCalledOnce(); // no picture: nothing handed over
    expect(drop(document.body, [svg])).toBe(true); // outside the canvas: the browser must not open the file
    expect(onDropFiles).toHaveBeenCalledOnce();
  });

  it('pointer_down_pauses_playback', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {}, animations: () => [{ id: 6, duration: 1 }] } as unknown as EditorCore;
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6, time: 0.4873, playing: true });
    const playing: boolean[] = [];
    const tool = { ...fake(), down: vi.fn(() => void playing.push(ui.get().playing)) };
    const view = render(<Viewport core={core} ui={ui} tool={tool} />);
    const canvas = view.container.querySelector('canvas') as HTMLCanvasElement;
    canvas.setPointerCapture = vi.fn();
    const e = new MouseEvent('pointerdown', { bubbles: true, button: 0, buttons: 1 });
    Object.defineProperties(e, { isPrimary: { value: true }, pointerId: { value: 1 } });
    canvas.dispatchEvent(e);
    expect(playing).toEqual([false]); // paused before the tool sees the press
    expect(ui.get().time).toBe(29 / 60); // on the frame grid
    ui.set({ playing: true });
    fireEvent.keyDown(window, { key: 'ArrowLeft', code: 'ArrowLeft' }); // a nudge is an edit too
    expect(ui.get().playing).toBe(false);
    ui.set({ playing: true });
    fireEvent.keyDown(window, { key: 'Shift', code: 'ShiftLeft', shiftKey: true }); // a bare modifier keeps playing
    expect(ui.get().playing).toBe(true);
  });

  it('enter_on_a_focused_button_clicks_it', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {} } as unknown as EditorCore;
    const play = vi.fn();
    render(<Viewport core={core} ui={createStore(initialUi)} tool={fake()} actions={{ play }} />);
    const button = document.body.appendChild(document.createElement('button'));
    try {
      const e = new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true });
      button.dispatchEvent(e);
      expect([play.mock.calls.length, e.defaultPrevented]).toEqual([0, false]);
      fireEvent.keyDown(window, { key: 'Enter', code: 'Enter' });
      expect(play).toHaveBeenCalledOnce();
    } finally {
      button.remove();
    }
  });

  it('preview_forwards_pointers', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = { generation: 0, subscribe: () => () => {}, invalidateDraw: () => {} } as unknown as EditorCore;
    const ui = createStore<UiState>({ ...initialUi, camera: { x: 10, y: 20, zoom: 2 }, preview: true });
    const tool = { ...fake(), down: vi.fn() };
    const togglePreview = vi.fn();
    const del = vi.fn();
    const onPointer = vi.fn();
    const view = render(
      <Viewport
        core={core}
        ui={ui}
        tool={tool}
        actions={{ preview: togglePreview, delete: del }}
        preview={onPointer}
      />,
    );
    const canvas = view.container.querySelector('canvas') as HTMLCanvasElement;
    const down = new MouseEvent('pointerdown', { bubbles: true, button: 0, clientX: 30, clientY: 40 });
    Object.defineProperties(down, { isPrimary: { value: true }, pointerType: { value: 'mouse' } });
    canvas.dispatchEvent(down);
    expect(onPointer).toHaveBeenCalledWith(0, [10, 10]);
    expect(tool.down).not.toHaveBeenCalled();

    fireEvent.keyDown(window, { key: ' ', code: 'Space', shiftKey: true });
    expect(togglePreview).toHaveBeenCalledOnce();
    fireEvent.keyDown(window, { key: 'Backspace', code: 'Backspace' });
    expect(del).not.toHaveBeenCalled();

    const exitPreview = vi.fn();
    view.rerender(
      <Viewport
        core={core}
        ui={ui}
        tool={tool}
        actions={{ preview: togglePreview, exitPreview }}
        preview={onPointer}
      />,
    );
    const range = document.body.appendChild(document.createElement('input'));
    range.type = 'range';
    try {
      range.focus();
      fireEvent.keyDown(range, { key: 'Escape', code: 'Escape' });
      expect(exitPreview).toHaveBeenCalledOnce();
    } finally {
      range.remove();
    }

    // Blocking preview entry while a canvas tool drag is active.
    togglePreview.mockClear();
    canvas.setPointerCapture = vi.fn();
    view.rerender(<Viewport core={core} ui={ui} tool={tool} actions={{ preview: togglePreview }} />);
    const dragStart = new MouseEvent('pointerdown', { bubbles: true, button: 0, buttons: 1, clientX: 5, clientY: 5 });
    Object.defineProperties(dragStart, { isPrimary: { value: true }, pointerId: { value: 1 } });
    canvas.dispatchEvent(dragStart);
    fireEvent.keyDown(window, { key: ' ', code: 'Space', shiftKey: true });
    expect(togglePreview).not.toHaveBeenCalled();
  });
});
