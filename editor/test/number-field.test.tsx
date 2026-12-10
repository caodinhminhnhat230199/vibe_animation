// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NumberField } from '../src/panels/NumberField';

function setup(value: number | null = 10, extra: { min?: number; max?: number; suffix?: string } = {}) {
  const onChange = vi.fn();
  const onCancel = vi.fn();
  render(<NumberField label="X" value={value} onChange={onChange} onCancel={onCancel} {...extra} />);
  return { onChange, onCancel, input: screen.getByRole<HTMLInputElement>('textbox', { name: 'X' }), label: screen.getByText('X') };
}

describe('NumberField', () => {
  afterEach(cleanup);

  it('enter_and_blur_commit', () => {
    const { onChange, input } = setup();
    fireEvent.change(input, { target: { value: '42' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).toHaveBeenLastCalledWith(42, 'commit');
    fireEvent.change(input, { target: { value: '7' } });
    fireEvent.blur(input);
    expect(onChange).toHaveBeenLastCalledWith(7, 'commit');
    expect(onChange).toHaveBeenCalledTimes(2);
  });

  it('invalid_text_reverts_without_commit', () => {
    const { onChange, input } = setup();
    fireEvent.change(input, { target: { value: 'abc' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(input.value).toBe('10');
    fireEvent.change(input, { target: { value: '' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('escape_reverts_and_blur_does_not_commit', () => {
    const { onChange, input } = setup();
    input.focus();
    fireEvent.change(input, { target: { value: '99' } });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input.value).toBe('10');
    expect(document.activeElement).not.toBe(input);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('clamps_and_reads_the_suffix', () => {
    const { onChange, input } = setup(50, { min: 0, max: 100, suffix: '%' });
    expect(input.value).toBe('50%');
    fireEvent.change(input, { target: { value: '150%' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).toHaveBeenLastCalledWith(100, 'commit');
  });

  it('mixed_shows_placeholder', () => {
    const { input } = setup(null);
    expect(input.value).toBe('');
    expect(input.placeholder).toBe('Mixed');
  });

  it('scrub_previews_then_commits', () => {
    const { onChange, label } = setup(10, { min: 0 });
    expect(label.style.cursor).toBe('ew-resize');
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    expect(onChange).toHaveBeenLastCalledWith(20, 'preview');
    fireEvent.pointerMove(label, { clientX: 103, pointerId: 1, shiftKey: true, buttons: 1 });
    expect(onChange).toHaveBeenLastCalledWith(40, 'preview');
    fireEvent.pointerUp(label, { clientX: 103, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(40, 'commit');
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 50, pointerId: 1, buttons: 1 });
    expect(onChange).toHaveBeenLastCalledWith(0, 'preview');
  });

  it('click_without_move_calls_nothing', () => {
    const { onChange, onCancel, label } = setup();
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerUp(label, { clientX: 100, pointerId: 1 });
    fireEvent(label, new Event('lostpointercapture'));
    expect(onChange).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it('scrub_cancel_rolls_back', () => {
    const { onChange, onCancel, label } = setup();
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.pointerCancel(label, { pointerId: 1 });
    fireEvent(label, new Event('lostpointercapture'));
    fireEvent.pointerUp(label, { pointerId: 1 });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onChange).not.toHaveBeenCalledWith(expect.anything(), 'commit');
  });

  it('escape_cancels_a_scrub_and_keeps_keys_from_shortcuts', () => {
    const { onChange, onCancel, label } = setup();
    const shortcut = vi.fn();
    window.addEventListener('keydown', shortcut);
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.keyDown(document.body, { key: 'z', metaKey: true });
    fireEvent.keyDown(document.body, { key: 'Escape' });
    fireEvent.pointerUp(label, { pointerId: 1 });
    window.removeEventListener('keydown', shortcut);
    expect(shortcut).not.toHaveBeenCalled();
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onChange).not.toHaveBeenCalledWith(expect.anything(), 'commit');
  });

  it('typing_targets_what_the_field_showed_when_editing_began', () => {
    const first = vi.fn();
    const second = vi.fn();
    const { rerender } = render(<NumberField label="X" value={10} onChange={first} onCancel={() => {}} />);
    const input = screen.getByRole('textbox', { name: 'X' });
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: '300' } });
    rerender(<NumberField label="X" value={50} onChange={second} onCancel={() => {}} />); // another shape got selected
    fireEvent.blur(input);
    expect(first).toHaveBeenCalledWith(300, 'commit');
    expect(second).not.toHaveBeenCalled();
  });

  it('an_unchanged_value_is_not_committed', () => {
    const { onChange, onCancel, input, label } = setup();
    fireEvent.change(input, { target: { value: '10' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.pointerMove(label, { clientX: 100, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label, { clientX: 100, pointerId: 1 });
    expect(onChange).not.toHaveBeenCalledWith(expect.anything(), 'commit');
    expect(onCancel).toHaveBeenCalledOnce(); // the previews roll back
  });

  it('trailing_junk_reverts', () => {
    const { onChange, input } = setup(10, { suffix: '%' });
    fireEvent.change(input, { target: { value: '12px' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).not.toHaveBeenCalled();
    expect(input.value).toBe('10%');
    fireEvent.change(input, { target: { value: ' 12 % ' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).toHaveBeenCalledWith(12, 'commit');
  });

  it('a_lost_button_or_window_blur_cancels_the_scrub', () => {
    const { onChange, onCancel, label } = setup();
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.pointerMove(label, { clientX: 120, pointerId: 1, buttons: 0 }); // released outside the window
    expect(onCancel).toHaveBeenCalledTimes(1);
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.blur(window);
    expect(onCancel).toHaveBeenCalledTimes(2);
    fireEvent.pointerUp(label, { clientX: 110, pointerId: 1 });
    fireEvent.blur(window); // the listener is gone with the scrub
    expect(onCancel).toHaveBeenCalledTimes(2);
    expect(onChange).not.toHaveBeenCalledWith(expect.anything(), 'commit');
  });

  it('another_pointer_does_not_cancel', () => {
    const { onChange, onCancel, label } = setup();
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 110, pointerId: 1, buttons: 1 });
    fireEvent.pointerCancel(label, { pointerId: 2 });
    fireEvent(label, Object.assign(new Event('lostpointercapture'), { pointerId: 2 }));
    fireEvent.pointerUp(label, { clientX: 110, pointerId: 1 });
    expect(onCancel).not.toHaveBeenCalled();
    expect(onChange).toHaveBeenLastCalledWith(20, 'commit');
  });

  it('a_mixed_scrub_reports_a_delta', () => {
    const { onChange, label } = setup(null, { min: 0 });
    fireEvent.pointerDown(label, { clientX: 100, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 90, pointerId: 1, buttons: 1 });
    expect(onChange).toHaveBeenLastCalledWith(-10, 'preview', { delta: -10 }); // unclamped: each object clamps its own
    fireEvent.pointerUp(label, { clientX: 90, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(-10, 'commit', { delta: -10 });
  });
});
