/** Shared mocks and fakes for player.test.ts (vi.mock factories load them lazily). */
export const h = {
  ticks: [] as ((dt: number) => void)[],
  starts: 0,
  stops: 0,
  adds: 0,
  freed: 0,
  drawCalls: 0,
  replays: [] as unknown[][],
  decoded: undefined as undefined | (() => void),
  cleared: 0,
  decodeError: undefined as undefined | Error,
  resized: [] as (() => void)[],
  layoutReads: 0,
  calls: [] as unknown[][],
  events: [] as string[],
  number: undefined as number | undefined,
  textValues: new Map<string, string>(),
  inputsJson: '[]',
  imagesReady: Promise.resolve(),
  layerReleases: 0,
  drawSizes: [] as number[][],
  dom: new Map<string, (e: unknown) => void>(),
};

export const wasmMock = {
  ensureWasm: async () => undefined,
  WasmFile: { load: () => ({ free: () => h.freed++ }) },
  drawListView: (_i: unknown, w: number, h2: number) => {
    h.drawSizes.push([w, h2]);
    h.drawCalls++;
    h.calls.push(['draw']);
    return new Uint8Array();
  },
  WasmInstance: class {
    advance(dt: number) {
      h.calls.push(['advance', dt]);
      return false;
    }
    events() {
      h.calls.push(['events']);
      return h.events.shift() ?? '[]';
    }
    pointer(...a: number[]) {
      h.calls.push(['pointer', ...a]);
      return true;
    }
    set_bool(name: string, value: boolean) {
      h.calls.push(['set_bool', name, value]);
      return name !== 'nope';
    }
    set_number(name: string, value: number) {
      h.calls.push(['set_number', name, value]);
      return name !== 'nope';
    }
    fire_trigger(name: string) {
      h.calls.push(['fire_trigger', name]);
      return name !== 'nope';
    }
    get_bool() {
      return undefined;
    }
    get_number() {
      return h.number;
    }
    inputs() {
      return h.inputsJson;
    }
    set_text(name: string, value: string) {
      h.calls.push(['set_text', name, value]);
      if (name === 'nope') return false;
      h.textValues.set(name, value);
      return true;
    }
    get_text(name: string) {
      return h.textValues.get(name);
    }
    reset() {
      h.calls.push(['reset']);
    }
    free() {
      h.freed++;
    }
  },
};
export const tickerMock = {
  sharedTicker: {
    add: (tick: (dt: number) => void) => {
      h.adds++;
      h.starts++;
      h.ticks.push(tick);
      return () => h.stops++;
    },
  },
};
export const decodeMock = (() => {
  class DecodeError extends Error {
    commands = [{ op: 'save' }];
  }
  return {
    DecodeError,
    decode: () => {
      if (h.decodeError) throw h.decodeError;
      return [];
    },
  };
})();
export const replayMock = {
  Replayer: class {
    constructor(_host: unknown, decoded: () => void) {
      h.decoded = decoded;
    }
    replay(_ctx: unknown, cmds: unknown[]) {
      h.replays.push(cmds);
    }
    releaseLayers() {
      h.layerReleases++;
    }
    imagesReady() {
      return h.imagesReady;
    }
    clear() {
      h.cleared++;
    }
  },
};

export const size = { w: 100, h: 50 };

/** `computedTouchAction` is what the stubbed `getComputedStyle` reports (a class or stylesheet rule). */
export function canvas(style: { touchAction?: string } = {}, computedTouchAction = style.touchAction ?? 'auto') {
  const ctx = { setTransform() {}, clearRect() {} };
  return {
    style,
    computedTouchAction,
    getContext: () => ctx,
    get clientWidth() {
      h.layoutReads++;
      return size.w;
    },
    get clientHeight() {
      return size.h;
    },
    width: 0,
    height: 0,
    addEventListener: (type: string, fn: (e: unknown) => void) => h.dom.set(type, fn),
    removeEventListener: (type: string, fn: (e: unknown) => void) => {
      if (h.dom.get(type) === fn) h.dom.delete(type);
    },
  } as unknown as HTMLCanvasElement;
}
