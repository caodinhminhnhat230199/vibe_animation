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
  const viewModel = {
    properties: () => [],
    setNumber: rec('vm.setNumber'),
    getNumber: () => 0.5,
    setBool: rec('vm.setBool'),
    getBool: () => true,
    setString: rec('vm.setString'),
    getString: () => 'hello',
    setColor: rec('vm.setColor'),
    getColor: () => 0xff123456,
    fireTrigger: rec('vm.fireTrigger'),
  };
  let speed = 1;
  return {
    viewModel: () => viewModel,
    calls,
    get speed() {
      return speed;
    },
    set speed(value: number) {
      speed = value;
    },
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
    toBlob: async (width: number, height: number) => new Blob([`${width}x${height}`]),
    getText: (name: string) => (name === 'label' ? 'Hello' : undefined),
  };
}

export type FakePlayer = ReturnType<typeof fakePlayer>;
