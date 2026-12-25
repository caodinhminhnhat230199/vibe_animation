// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import type { Command, ConditionOp, InputType } from '../src/core/types';
import { ClipPlayer } from '../src/export/clip';
import { passSeconds, StateTour } from '../src/export/tour';
import { loadTemplate, TEMPLATES } from '../src/templates';

let core: EditorCore;
let blank: Uint8Array;
beforeAll(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
  blank = core.exportBinary();
});

/** Runs a tour to its end and lists the animation of each state a layer enters, in order. */
function route(limit = 60): { played: string[]; tour: StateTour } {
  const machine = core.stateMachines()[0]!;
  const names = new Map(core.animations().map((a) => [a.id, a.name]));
  const tour = new StateTour(core, machine);
  const played: string[] = [];
  let before: (number | null)[] = [];
  const note = () => {
    const now = core.playCurrentStates();
    now.forEach((id, layer) => {
      const state = machine.layers[layer]!.states.find((s) => s.id === id)!;
      if (id !== before[layer]) played.push(names.get(state.animationId ?? -1) ?? state.kind);
    });
    before = now;
  };
  note();
  for (let i = 0; i < limit * 30 && !tour.done; i++) {
    tour.advance(1 / 30);
    note();
  }
  core.playStop();
  return { played, tour };
}

type Edge = [string, string, { input: string; operator?: ConditionOp; value?: number }[]?, { exitTime?: number; duration?: number }?];

/** A one-layer machine over 0.5 s animations: `states` by name, `edges` as [from, to, condition?]. */
function build(states: string[], inputs: [string, InputType][], edges: Edge[]) {
  core.open(blank);
  const one = (command: Command) => core.apply([command])[0]!;
  const shape = one({ op: 'addShape', parentId: core.artboards()[0]!.id, kind: 'rect', rect: [0, 0, 50, 50] });
  const machine = one({ op: 'addStateMachine', name: 'M' });
  const layer = core.stateMachines()[0]!.layers[0]!;
  const ids = new Map<string, number>([['entry', layer.states.find((s) => s.kind === 'entry')!.id], ['any', layer.states.find((s) => s.kind === 'any')!.id]]);
  states.forEach((name, i) => {
    const animationId = one({ op: 'addAnimation', name, duration: 0.5, loop: 'oneShot' });
    for (const time of [0, 0.5]) one({ op: 'setKeyframe', animationId, id: shape, key: 'x', time, value: 100 * (i + time) });
    ids.set(name, one({ op: 'addState', layerId: layer.id, kind: 'animation', x: 0, y: 0, animationId }));
  });
  const inputIds = new Map(inputs.map(([name, kind]) => [name, one({ op: 'addInput', stateMachineId: machine, kind, name })]));
  for (const t of core.stateMachines()[0]!.layers[0]!.transitions) one({ op: 'delete', id: t.id });
  for (const [from, to, conditions = [], more] of edges) {
    const transitionId = one({ op: 'addTransition', fromId: ids.get(from)!, toId: ids.get(to)!, ...more });
    for (const { input, ...rest } of conditions) one({ op: 'addCondition', transitionId, inputId: inputIds.get(input)!, ...rest });
  }
}

describe('StateTour', () => {
  it.each(TEMPLATES.map((t) => t.id))('plays every state of %s', async (id) => {
    core.open(await loadTemplate(id));
    if (core.stateMachines().length === 0) return;
    const { tour } = route(120);
    // The story takes its best category from the user's own numbers, so only one of the three answers can be right.
    expect(tour.missed()).toEqual(id === 'year-recap' ? ['2 Ride right', '2 Shopping right', '2 Coffee wrong'] : []);
    expect(tour.done).toBe(true);
  });

  it('starts again for a branch that has no way back', () => {
    build(['Loading', 'Success', 'Failure'], [['ok', 'trigger'], ['bad', 'trigger']], [
      ['entry', 'Loading'], ['Loading', 'Success', [{ input: 'ok' }]], ['Loading', 'Failure', [{ input: 'bad' }]],
    ]);
    const { played, tour } = route();
    expect(played).toEqual(['Loading', 'Success', 'Loading', 'Failure']);
    expect(tour.missed()).toEqual([]);
  });

  it('finds a number between two limits', () => {
    build(['Low', 'Middle'], [['level', 'number']], [
      ['entry', 'Low'],
      ['Low', 'Middle', [{ input: 'level', operator: 'greater', value: 0.2 }, { input: 'level', operator: 'less', value: 0.4 }]],
    ]);
    expect(route().played).toEqual(['Low', 'Middle']);
  });

  it('names what no transition can reach, and does not make the video longer for it', () => {
    build(['A', 'B', 'Lost', 'Never'], [['n', 'number']], [
      ['entry', 'A'], ['A', 'B', [{ input: 'n', operator: 'equal', value: 1 }]],
      ['A', 'Never', [{ input: 'n', operator: 'greater', value: 3 }, { input: 'n', operator: 'less', value: 2 }]],
    ]);
    const { tour } = route();
    expect(tour.missed()).toEqual(['Lost', 'Never']);
    expect(tour.done).toBe(true);
    expect(tour.end).toBeLessThan(2.1); // two states of 0.5 s, each with its rest
  });

  const bools: [string, InputType][] = [['p', 'bool'], ['q', 'bool'], ['r', 'bool']];

  it('turns off what led to the last state, so Any state does not pull the layer back', () => {
    build(['Idle', 'B', 'C', 'D'], bools, [
      ['entry', 'Idle'], ['any', 'B', [{ input: 'p' }]], ['any', 'C', [{ input: 'q' }]], ['any', 'D', [{ input: 'r' }]],
    ]);
    expect(route().played).toEqual(['Idle', 'B', 'C', 'D']);
  });

  it('takes each branch of a hub once when the branches come back by themselves', () => {
    build(['Idle', 'B', 'C', 'D'], bools, [
      ['entry', 'Idle'], ...(['B', 'C', 'D'] as const).flatMap((to, i): Edge[] => [['Idle', to, [{ input: bools[i]![0] }]], [to, 'Idle', [], { exitTime: 1 }]]),
    ]);
    const { played, tour } = route();
    expect(played).toEqual(['Idle', 'B', 'Idle', 'C', 'Idle', 'D', 'Idle']);
    expect(tour.missed()).toEqual([]);
  });

  it('waits for a long fade that blocks the next transition', () => {
    build(['A', 'B', 'C', 'D'], [['n', 'number']], [
      ['entry', 'A'], ['A', 'B', [{ input: 'n', value: 1 }]], ['B', 'A', [], { exitTime: 1, duration: 1.5 }],
      ['A', 'C', [{ input: 'n', value: 2 }]], ['A', 'D', [{ input: 'n', value: 3 }]],
    ]);
    expect(route().tour.missed()).toEqual([]);
  });

  it('catches an idle state that soon moves on', () => {
    build(['Idle', 'Blink', 'Wave'], [['go', 'trigger']], [
      ['entry', 'Idle'], ['Idle', 'Blink', [], { exitTime: 1 }], ['Blink', 'Idle', [], { exitTime: 1 }], ['Idle', 'Wave', [{ input: 'go' }]],
    ]);
    expect(route().tour.missed()).toEqual([]);
  });

  it('stays quick with thousands of transitions and inputs', () => {
    const many = Array.from({ length: 1000 }, (_, i): [string, InputType] => [`i${i}`, 'bool']);
    const names = Array.from({ length: 12 }, (_, i) => `S${i}`);
    build(names, many, [['entry', 'S0'], ...many.map(([input], i): Edge => [names[i % 12]!, names[(i * 7 + 1) % 12]!, [{ input }]])]);
    const from = performance.now();
    route();
    expect(performance.now() - from).toBeLessThan(2000); // it took half a minute when every step read every input
  });

  it('ends when states bounce back before the tour can move on', () => {
    build(['A', 'B', 'C'], [['go', 'trigger'], ['on', 'trigger']], [
      ['entry', 'A'], ['A', 'B', [{ input: 'go' }]], ['B', 'A'], ['B', 'C', [{ input: 'on' }]],
    ]);
    const { tour } = route();
    expect(tour.done).toBe(true);
    expect(tour.missed()).toEqual(['C']);
  });
});

describe('ClipPlayer', () => {
  it('measures a tour of the states, then plays that same tour', async () => {
    core.open(await loadTemplate('like-button'));
    const clip = await ClipPlayer.open(core.exportBinary(), 0, { kind: 'states', index: 0 });
    const { seconds, missed } = await clip.measure(30, 60);
    // Rest 1 s, Like 0.7 s, Unlike 0.25 s, each with its rest of 0.4 s and a 0.05 s fade into the last two.
    expect(seconds).toBeGreaterThan(3);
    expect(seconds).toBeLessThan(3.5);
    expect(missed).toEqual([]);
    expect(await clip.measure(30, 1)).toEqual({ seconds: 1, missed: ['Like', 'Unlike'] });
    clip.close();
  });

  it('refuses a machine whose states cannot play', async () => {
    build(['Lost'], [], []);
    const clip = await ClipPlayer.open(core.exportBinary(), 0, { kind: 'states', index: 0 });
    await expect(clip.measure(30, 60)).rejects.toThrow('No state of this state machine can play');
    clip.close();
  });

  it('plays every animation to its end, one after another', async () => {
    build(['One', 'Two', 'Three'], [], []);
    const clip = await ClipPlayer.open(core.exportBinary(), 0, { kind: 'animations', index: 0 });
    const names: string[] = [];
    for (let i = 0; i < 90; i++) {
      names.push(`${clip.playing}`);
      clip.advance(1 / 30);
    }
    expect([...new Set(names)]).toEqual(['One', 'Two', 'Three']);
    expect(names.filter((n) => n === 'One')).toHaveLength(27); // 0.5 s and 0.4 s of rest
    expect(names.filter((n) => n === 'Two')).toHaveLength(27);
    clip.close();
  });
});

describe('passSeconds', () => {
  it('counts one pass, there and back for ping-pong', () => {
    expect(passSeconds({ duration: 2, speed: -2, loop: 'loop' })).toBe(1);
    expect(passSeconds({ duration: 2, speed: 1, loop: 'pingPong' })).toBe(4);
    expect(passSeconds(undefined)).toBe(5);
  });
});
