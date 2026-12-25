import type { EditorCore } from '../core/editor-core';
import type { AnimationInfo, ConditionInfo, ConditionOp, InputInfo, LayerInfo, StateInfo, StateMachineInfo, TransitionInfo } from '../core/types';

/** Seconds the last pose of a state or an animation stays before the next one starts. */
export const REST = 0.4;
/** How long a transition may take to fire once its inputs are set. */
const PATIENCE = 0.5;
/** Times one transition is taken without anything new to see, before the tour gives up on it. */
const MAX_TRIES = 3;
/** Transitions held back for one goal; more would cost a hostile file's reader too much time. */
const MAX_RIVALS = 100;

/** One full pass of an animation; a state machine has no length of its own. */
export function passSeconds(animation: Pick<AnimationInfo, 'duration' | 'speed' | 'loop'> | undefined): number {
  if (!animation) return 5;
  const pass = animation.duration / (Math.abs(animation.speed) || 1);
  return Math.round(pass * (animation.loop === 'pingPong' ? 2 : 1) * 100) / 100 || 1;
}

/** How long an animation has in a row of them: a one-shot also rests on its last pose. */
export const turnSeconds = (a: Pick<AnimationInfo, 'duration' | 'speed' | 'loop'>) => passSeconds(a) + (a.loop === 'oneShot' ? REST : 0);

/** Whether a tour has anything to show: a machine starts with only its entry, any and exit states. */
export const hasStates = (machine: StateMachineInfo) => machine.layers.some((l) => l.states.some((s) => playable(s)));
const playable = (s: StateInfo | null | undefined) => s?.kind === 'animation' || s?.kind === 'blend1D';

interface Limit { op: ConditionOp; value: number }
const OPPOSITE: Record<ConditionOp, ConditionOp> = {
  equal: 'notEqual', notEqual: 'equal', less: 'greaterOrEqual', greaterOrEqual: 'less', greater: 'lessOrEqual', lessOrEqual: 'greater',
};

/** What a condition asks of its input; a bool reads as 1 or 0 against 1, as in the core. */
const limitOf = (c: ConditionInfo): Limit | undefined => (c.type === 'trigger' ? undefined : { op: c.op, value: c.type === 'number' ? c.value : 1 });

function meets(a: number, { op, value }: Limit): boolean {
  switch (op) {
    case 'equal': return a === value;
    case 'notEqual': return a !== value;
    case 'less': return a < value;
    case 'lessOrEqual': return a <= value;
    case 'greater': return a > value;
    case 'greaterOrEqual': return a >= value;
  }
}

/** A value within all `limits`, `current` if it is; undefined when there is none. */
function valueWithin(limits: Limit[], bool: boolean, current: number): number | undefined {
  const values = limits.map((l) => l.value).sort((a, b) => a - b);
  const tries = bool ? [current, 0, 1]
    : [current, ...values, ...values.slice(1).map((v, i) => (v + values[i]!) / 2), ...values.flatMap((v) => [v - 1, v + 1])];
  return tries.find((v) => limits.every((l) => meets(v, l)));
}

interface Setting { input: InputInfo; value: number }
interface Goal { layer: number; edge: TransitionInfo; until: number; settings: Setting[]; /** The inputs as they were. */ before: Setting[] }

/**
 * Leads a playing state machine through every state its transitions can reach, layer by layer: it sets the inputs a
 * transition waits for, and the core does the rest. A branch without a way back starts the machine again.
 * The same steps always give the same tour.
 */
// ponytail: a blend state counts as one state and shows the value its input has; sweep the input if authors ask.
export class StateTour {
  done = false;
  /** Seconds until the last new state has played. */
  end = 0;
  private now = 0;
  /** When each state that was entered has played once. */
  private seen = new Map<number, number>();
  private at: (number | null)[] = [];
  /** When the fade into the state of each layer is over: the core may take no transition before. */
  private fadeEnd: number[] = [];
  private goal: Goal | null = null;
  /** The goal that led each layer to where it is. */
  private ledBy: (Goal | null)[] = [];
  private tries = new Map<number, number>();
  /** Transitions that did not fire, or not first, although their inputs were set. */
  private stuck = new Set<number>();
  private restUntil = 0;
  private seenAtStart = -1;
  private states = new Map<number, StateInfo>();
  private animations: Map<number, AnimationInfo>;
  private inputs: Map<number, InputInfo>;
  /** By the state they leave: the transitions that some inputs let through, in the order the core tries them. */
  private leaving = new Map<number, TransitionInfo[]>();
  /** The longest fade into each state. */
  private fades = new Map<number, number>();
  private any: (number | undefined)[];

  constructor(private core: EditorCore, private machine: StateMachineInfo) {
    this.animations = new Map(core.animations().map((a) => [a.id, a]));
    this.inputs = new Map(machine.inputs.map((i) => [i.id, i]));
    for (const { states, transitions } of machine.layers) {
      for (const s of states) if (s) this.states.set(s.id, s); // null: a kind the editor does not know
      for (const t of transitions) {
        this.fades.set(t.to, Math.max(this.fades.get(t.to) ?? 0, t.duration));
        if (!this.limitsOf(t)) continue;
        const list = this.leaving.get(t.from);
        if (list) list.push(t);
        else this.leaving.set(t.from, [t]);
      }
    }
    this.any = machine.layers.map((l) => l.states.find((s) => s?.kind === 'any')?.id);
    this.start();
  }

  /** The states that have not played by `limit` seconds, by the name of their animation. */
  missed(limit = Infinity): string[] {
    return [...this.states.values()].filter((s) => this.isNew(s.id) || (this.seen.get(s.id) ?? 0) > limit + 1e-6)
      .map((s) => this.animations.get(s.animationId ?? -1)?.name || (s.kind === 'blend1D' ? 'Blend state' : 'State without an animation'));
  }

  advance(dt: number): void {
    if (!this.done && this.now >= this.restUntil) this.done = !this.steer();
    this.core.playAdvance(dt);
    this.now += dt;
    this.observe();
  }

  private isNew(id: number): boolean {
    return playable(this.states.get(id)) && !this.seen.has(id);
  }

  private entries(): (number | null)[] {
    return this.machine.layers.map((l: LayerInfo) => l.states.find((s) => s?.kind === 'entry')?.id ?? null);
  }

  private start(): void {
    this.core.playStart(this.machine.id);
    this.at = this.entries();
    this.fadeEnd = this.at.map(() => 0);
    this.ledBy = this.at.map(() => null);
    this.goal = null;
    this.tries.clear();
    this.seenAtStart = this.seen.size;
    this.restUntil = this.now + REST;
    this.observe(); // the core leaves the entry state at once when it can
  }

  private observe(): void {
    this.core.playCurrentStates().forEach((id, layer) => {
      if (id === this.at[layer]) return;
      this.at[layer] = id;
      const led = this.goal?.layer === layer ? this.goal : null;
      if (led) {
        // Another transition took these inputs, although `settle` tried to hold it back.
        if (led.edge.to !== id) this.stuck.add(led.edge.id);
        this.goal = null;
      } else if (this.ledBy[layer]) this.set(this.ledBy[layer].before); // or the same inputs lead there again
      this.ledBy[layer] = led;
      if (id === null) return;
      const fade = this.fades.get(id) ?? 0;
      this.fadeEnd[layer] = this.now + fade;
      if (this.isNew(id)) {
        const played = this.now + fade + this.stateSeconds(id);
        this.seen.set(id, played);
        this.tries.clear();
        this.end = Math.max(this.end, played + REST);
        this.restUntil = Math.max(this.restUntil, played + REST);
      } else if (led && !this.leaving.get(id)?.some((t) => t.conditions.length === 0)) {
        // Only where the layer was led and stays: one that changes by itself must not hold up the others, or be missed.
        this.restUntil = Math.max(this.restUntil, this.now + fade + REST);
      }
    });
  }

  /** One pass of the animations of a state, 0 when it plays none. */
  private stateSeconds(id: number): number {
    const state = this.states.get(id);
    const ids = state?.blend?.map((b) => b.animationId) ?? [state?.animationId ?? -1];
    return ids.reduce((longest, a) => {
      const animation = this.animations.get(a);
      return animation ? Math.max(longest, passSeconds({ ...animation, speed: animation.speed * (state?.speed ?? 1) })) : longest;
    }, 0);
  }

  /** Works towards the next new state; false when there is none left to reach. */
  private steer(): boolean {
    if (this.goal && this.now >= this.goal.until) {
      this.stuck.add(this.goal.edge.id);
      this.goal = null;
    }
    if (!this.goal) {
      const next = this.next(this.at);
      if (!next) {
        this.tries.clear();
        if (this.seen.size === this.seenAtStart || !this.next(this.entries())) return false;
        this.start();
        return true;
      }
      const { layer, edge } = next;
      this.tries.set(edge.id, (this.tries.get(edge.id) ?? 0) + 1);
      const wait = Math.max(0, edge.exitTime) * this.stateSeconds(this.at[layer]!);
      this.goal = { ...next, until: Math.max(this.now, this.fadeEnd[layer]!) + wait + PATIENCE, ...this.settle(layer, edge) };
    }
    this.set(this.goal.settings);
    return true;
  }

  private set(settings: Setting[]): void {
    for (const { input: { name, type }, value } of settings) {
      if (type === 'trigger') this.core.playFireTrigger(name);
      else if (type === 'bool') this.core.playSetBool(name, value === 1);
      else this.core.playSetNumber(name, value);
    }
  }

  /** The first transition on the shortest way from `at` to a new state, in the first layer that has one. */
  private next(at: (number | null)[]): { layer: number; edge: TransitionInfo } | undefined {
    for (const [layer, from] of at.entries()) {
      if (from === null || this.states.get(from)?.kind === 'exit') continue;
      const visited = new Set([from]);
      const queue: { id: number; edge?: TransitionInfo }[] = [{ id: from }];
      const visit = (state: number | undefined, first?: TransitionInfo) => {
        for (const t of this.leaving.get(state ?? -1) ?? []) {
          if (visited.has(t.to) || this.stuck.has(t.id) || (this.tries.get(t.id) ?? 0) >= MAX_TRIES) continue;
          visited.add(t.to);
          queue.push({ id: t.to, edge: first ?? t });
        }
      };
      for (const { id, edge } of queue) {
        if (edge && this.isNew(id)) return { layer, edge };
        visit(id, edge);
        // Any state leads to the same places from everywhere, so the first time is enough.
        if (!edge) visit(this.any[layer]);
      }
    }
    return undefined;
  }

  /** What `edge` asks of each input (a trigger: nothing but to fire); undefined when no inputs let it through. */
  private limitsOf(edge: TransitionInfo): Map<number, Limit[]> | undefined {
    const limits = new Map<number, Limit[]>();
    for (const c of edge.conditions) {
      const limit = limitOf(c);
      const list = limits.get(c.inputId) ?? [];
      if (limit) list.push(limit);
      limits.set(c.inputId, list);
    }
    for (const [id, list] of limits) {
      const input = this.inputs.get(id);
      if (!input || valueWithin(list, input.type === 'bool', 0) === undefined) return undefined;
    }
    return limits;
  }

  /** The inputs that let `edge` through and, where they can, hold back what would fire before it or right after it. */
  private settle(layer: number, edge: TransitionInfo): { settings: Setting[]; before: Setting[] } {
    const live = new Map(this.core.playInputs().map((l) => [l.name, Number(l.value ?? 0)]));
    const now = (id: number) => live.get(this.inputs.get(id)?.name ?? '') ?? 0;
    const limits = this.limitsOf(edge) ?? new Map<number, Limit[]>();
    const values = new Map<number, number>();
    const pick = (id: number, list: Limit[]) => valueWithin(list, this.inputs.get(id)?.type === 'bool', now(id));
    for (const [id, list] of limits) values.set(id, pick(id, list) ?? 0);

    const siblings = edge.from === this.any[layer] ? [] : this.leaving.get(edge.from) ?? [];
    const rivals = [
      ...(this.leaving.get(this.any[layer] ?? -1) ?? []).filter((t) => t.to !== edge.to),
      ...siblings.slice(0, Math.max(0, siblings.indexOf(edge))),
    ].slice(0, MAX_RIVALS);
    for (const rival of rivals) {
      const passes = rival.conditions.every((c) => {
        const limit = limitOf(c);
        return limit ? meets(values.get(c.inputId) ?? now(c.inputId), limit) : limits.has(c.inputId);
      });
      if (!passes) continue;
      for (const c of rival.conditions) {
        const limit = limitOf(c);
        if (!limit) continue;
        const list = [...(limits.get(c.inputId) ?? []), { ...limit, op: OPPOSITE[limit.op] }];
        const value = pick(c.inputId, list);
        if (value === undefined) continue;
        limits.set(c.inputId, list);
        values.set(c.inputId, value);
        break;
      }
    }
    const settings = [...values].flatMap(([id, value]) => (this.inputs.has(id) ? [{ input: this.inputs.get(id)!, value }] : []));
    const before = settings.filter((s) => s.input.type !== 'trigger').map((s) => ({ ...s, value: now(s.input.id) }));
    return { settings, before };
  }
}
