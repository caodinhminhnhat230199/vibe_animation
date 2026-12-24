import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { canvas, h, size } from './player-harness';

vi.mock('../src/bridge/wasm', async () => (await import('./player-harness')).wasmMock);
vi.mock('../src/player/ticker', async () => (await import('./player-harness')).tickerMock);
vi.mock('../src/render/decode', async () => (await import('./player-harness')).decodeMock);
vi.mock('../src/render/replay', async () => (await import('./player-harness')).replayMock);

import { VbiePlayer } from '../src/api/player';

const encoded = new Blob(['png']);
beforeEach(() => {
  Object.assign(h, { drawSizes: [], layerReleases: 0, imagesReady: Promise.resolve() });
  Object.assign(size, { w: 100, h: 50 });
  vi.stubGlobal('window', { devicePixelRatio: 1 });
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('IntersectionObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('getComputedStyle', () => ({ touchAction: 'auto' }));
  vi.stubGlobal('document', {
    createElement: () => Object.assign(canvas(), { toBlob: (done: (b: Blob) => void) => done(encoded) }),
  });
});
afterEach(() => vi.unstubAllGlobals());

const make = () => VbiePlayer.create({ canvas: canvas(), bytes: new Uint8Array([1]) });

it('draws_at_the_asked_size_after_images_decode_and_restores_the_screen_view', async () => {
  let ready!: () => void;
  h.imagesReady = new Promise((r) => (ready = r));
  const p = await make();
  const blob = p.toBlob(1080, 1920);
  await Promise.resolve();
  expect(h.drawSizes).toEqual([[1080, 1920], [100, 50]]);
  ready();
  expect(await blob).toBe(encoded);
  expect(h.drawSizes).toEqual([[1080, 1920], [100, 50], [1080, 1920], [100, 50]]);
  expect(h.layerReleases).toBe(0);
  p.destroy();
});

it('works_on_a_detached_canvas', async () => {
  Object.assign(size, { w: 0, h: 0 });
  const p = await make();
  expect(await p.toBlob(10, 20)).toBe(encoded);
  expect(h.drawSizes).toEqual([[10, 20], [10, 20]]);
  expect(h.layerReleases).toBe(2);
  p.destroy();
});

it('refuses_bad_sizes_and_a_player_destroyed_meanwhile', async () => {
  const p = await make();
  for (const [w, hh] of [[0, 10], [10, 8193], [1.5, 2], [Number.NaN, 2]]) await expect(p.toBlob(w, hh)).rejects.toThrow(RangeError);
  const late = p.toBlob(10, 10);
  p.destroy();
  await expect(late).rejects.toThrow('destroyed');
});
