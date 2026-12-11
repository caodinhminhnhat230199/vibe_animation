import { describe, expect, it } from 'vitest';
import type { Command } from '../src/core/types';
import { commitOpen, LiveEdit } from '../src/core/live';
import { EditorError } from '../src/core/types';

function setup() {
  const calls: string[] = [];
  const core = {
    apply: (): number[] => (calls.push('apply'), []),
    begin: () => void calls.push('begin'),
    commit: () => void calls.push('commit'),
    rollback: () => void calls.push('rollback'),
  };
  const build = (): Command[] => (calls.push('build'), []);
  return { calls, live: new LiveEdit(core), build, core };
}

describe('LiveEdit', () => {
  it('preview_rolls_back_then_rebuilds', () => {
    const { calls, live, build } = setup();
    live.change(build, 'preview');
    live.change(build, 'preview');
    expect(live.open).toBe(true);
    live.change(build, 'commit');
    expect(calls).toEqual(['begin', 'build', 'apply', 'rollback', 'begin', 'build', 'apply', 'rollback', 'begin', 'build', 'apply', 'commit']);
    expect(live.open).toBe(false);
  });

  it('commit_without_preview_is_one_apply', () => {
    const { calls, live, build } = setup();
    live.change(build, 'commit');
    expect(calls).toEqual(['build', 'apply']);
  });

  it('cancel_rolls_back_only_when_open', () => {
    const { calls, live, build } = setup();
    live.cancel();
    expect(calls).toEqual([]);
    live.change(build, 'preview');
    calls.length = 0;
    live.cancel();
    expect(calls).toEqual(['rollback']);
    expect(live.open).toBe(false);
  });

  it('a_failing_apply_leaves_no_transaction_open', () => {
    const { calls, live, core } = setup();
    const bad = (): Command[] => {
      throw new Error('bad');
    };
    expect(() => live.change(bad, 'preview')).toThrow('bad');
    expect(live.open).toBe(false);
    expect(calls).toEqual(['begin', 'rollback']);
    live.change(() => [], 'preview');
    calls.length = 0;
    core.apply = () => {
      throw new Error('rejected');
    };
    expect(() => live.change(() => [], 'commit')).toThrow('rejected');
    expect(calls).toEqual(['rollback', 'begin', 'rollback']);
    expect(live.open).toBe(false);
  });

  it('drag_keeps_the_last_valid_batch', () => {
    const { calls, live, core } = setup();
    const ok: Command[] = [{ op: 'delete', id: 1 }];
    const bad: Command[] = [{ op: 'delete', id: 2 }];
    core.apply = (...args: Command[][]) => {
      if (args[0] === bad) throw new EditorError('unknownId', 'x');
      calls.push('apply');
      return [];
    };
    live.drag(bad); // nothing valid yet: closed at the start state
    expect(live.open).toBe(false);
    live.drag(ok);
    live.drag(bad);
    expect(live.open).toBe(true);
    live.commit();
    expect(calls).toEqual(['begin', 'rollback', 'begin', 'apply', 'rollback', 'begin', 'apply', 'commit']);
  });

  it('commit_open_commits_all_but_the_kept_one', () => {
    const a = setup();
    const b = setup();
    a.live.change(a.build, 'preview');
    b.live.change(b.build, 'preview');
    commitOpen(b.live);
    expect([a.live.open, b.live.open]).toEqual([false, true]);
    expect(a.calls.at(-1)).toBe('commit');
    b.live.cancel();
  });
});
