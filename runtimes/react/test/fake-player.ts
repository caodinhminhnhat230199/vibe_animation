import { vi } from 'vitest';
import type { VbieEvent } from '@vbie/web';

/** A stand-in for the `@vbie/web` player: records calls in order and lets a test emit events. */
export function fakePlayer() {
  const listeners = new Set<(e: VbieEvent) => void>();
  const calls: unknown[][] = [];
  const rec =
    (name: string) =>
    (...args: unknown[]) => {
      calls.push([name, ...args]);
    };
  return {
    calls,
    emit: (e: VbieEvent) => listeners.forEach((l) => l(e)),
    destroy: vi.fn(),
    on: (_type: 'event', l: (e: VbieEvent) => void) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    play: rec('play'),
    pause: rec('pause'),
    reset: rec('reset'),
    setBool: rec('setBool'),
    setNumber: rec('setNumber'),
    fireTrigger: rec('fireTrigger'),
    getBool: () => true,
    getNumber: () => 0.5,
    inputs: () => [{ name: 'hover', type: 'bool', value: true }],
    setText: rec('setText'),
    getText: (name: string) => (name === 'label' ? 'Hello' : undefined),
  };
}

export type FakePlayer = ReturnType<typeof fakePlayer>;
