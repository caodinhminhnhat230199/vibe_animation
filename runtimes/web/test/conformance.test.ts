import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createCanvas, loadImage, Path2D } from '@napi-rs/canvas';
import { describe, expect, it } from 'vitest';
import { decode, type Command } from '../src/render/decode';
import { Replayer, type Ctx2D, type ReplayHost } from '../src/render/replay';
import { countBeyond, DEFAULT_TOLERANCE, overrides, passes, tolerance } from './pixels';

(globalThis as unknown as { Path2D: unknown }).Path2D = Path2D;

const fixtures = new URL('../../../fixtures/', import.meta.url);
const goldenImg = new URL('golden-img/', fixtures);

const host: ReplayHost = {
  createLayer: (w, h) => createCanvas(w, h).getContext('2d') as unknown as Ctx2D,
  decodeImage: (b) => loadImage(Buffer.from(b)) as unknown as Promise<CanvasImageSource>,
};

describe('pixels', () => {
  const px = (...v: number[]) => new Uint8ClampedArray(v);
  it('pixels_count_beyond', () => {
    const base = px(10, 20, 30, 255, 0, 0, 0, 0);
    expect(countBeyond(base, px(...base), 8)).toBe(0);
    expect(countBeyond(base, px(18, 20, 30, 255, 0, 0, 0, 0), 8)).toBe(0);
    expect(countBeyond(base, px(19, 20, 30, 255, 0, 0, 0, 0), 8)).toBe(1);
    expect(countBeyond(px(255, 0, 0, 0), px(0, 0, 0, 0), 8)).toBe(0);
    expect(countBeyond(px(255, 0, 0, 128), px(0, 0, 0, 128), 8)).toBe(1);
  });
  it('tolerance_rejects_bad_overrides', () => {
    const ok = { maxChannelDiff: 8, maxBeyondPermille: 9, reason: 'r' };
    expect(tolerance('x', { x: ok })).toEqual({ maxChannelDiff: 8, maxBeyondPermille: 9 });
    expect(tolerance('y', { x: ok })).toEqual(DEFAULT_TOLERANCE);
    expect(() => tolerance('x', { x: { maxChannelDiff: 8, maxBeyondPermile: 9 } })).toThrow();
    expect(() => tolerance('x', { x: { maxBeyondPermille: 9 } })).toThrow();
    expect(() => tolerance('x', { x: { maxChannelDiff: 8, maxBeyondPermille: 'a' } })).toThrow();
    expect(() => tolerance('x', { x: { maxChannelDiff: undefined, maxBeyondPermille: NaN } })).toThrow();
  });
  it('pixels_passes', () => {
    expect(passes(200, 200, 200, DEFAULT_TOLERANCE)).toBe(true);
    expect(passes(201, 200, 200, DEFAULT_TOLERANCE)).toBe(false);
  });
});

const cases = readdirSync(goldenImg, { withFileTypes: true })
  .filter((e) => e.isDirectory())
  .flatMap((e) =>
    readdirSync(new URL(`${e.name}/`, goldenImg))
      .filter((f) => f.endsWith('.png'))
      .map((f) => [e.name, f.slice(0, -4)] as const),
  );

/** Replays `golden/<dir>/<t>.bin` (filtered by `keep`) per the render protocol and compares it with its image golden. */
async function compare(dir: string, t: string, keep: (c: Command) => boolean = () => true) {
  const golden = await loadImage(readFileSync(new URL(`${dir}/${t}.png`, goldenImg)));
  const { width, height } = golden;
  const canvas = createCanvas(width, height);
  const ctx = canvas.getContext('2d');
  const cmds = decode(new Uint8Array(readFileSync(new URL(`golden/${dir}/${t}.bin`, fixtures)))).filter(keep);
  const replayer = new Replayer(host);
  const rctx = ctx as unknown as Ctx2D;
  replayer.replay(rctx, cmds); // defines paths, starts image decodes
  await replayer.imagesReady();
  ctx.clearRect(0, 0, width, height);
  replayer.replay(rctx, cmds);
  const got = ctx.getImageData(0, 0, width, height).data;

  const ref = createCanvas(width, height).getContext('2d');
  ref.drawImage(golden, 0, 0);
  const want = ref.getImageData(0, 0, width, height).data;

  const tol = tolerance(dir);
  const beyond = countBeyond(got, want, tol.maxChannelDiff);
  return { beyond, ok: passes(beyond, width, height, tol), png: () => canvas.toBuffer('image/png') };
}

describe('conformance', () => {
  it('has_48_cases_and_valid_override_keys', () => {
    expect(cases).toHaveLength(48);
    const dirs = new Set(cases.map(([d]) => d));
    for (const k of Object.keys(overrides())) expect(dirs.has(k), k).toBe(true);
  });

  it.each(cases)('%s %s matches the reference', async (dir, t) => {
    const { beyond, ok, png } = await compare(dir, t);
    if (!ok) {
      const out = new URL('../test-output/', import.meta.url);
      mkdirSync(out, { recursive: true });
      writeFileSync(new URL(`${dir}-${t}.png`, out), png());
    }
    expect(ok, `${beyond} pixels beyond`).toBe(true);
  });

  it('a_missing_image_fails_the_images_tolerance', async () => {
    const without = (id?: number) => (c: Command) => !(c.op === 'image' && (id === undefined || c.id === id));
    // Every IMAGE dropped, then only IMAGE 2 (the 40 x 40 JPEG, the smallest).
    for (const id of [undefined, 2]) expect((await compare('images', 't0000', without(id))).ok, `${id}`).toBe(false);
  });

  it('a_missing_stroke_fails_the_loading_success_tolerance', async () => {
    // t0000 draws only the short spinner arc (one STROKE); a blank frame must not pass.
    expect((await compare('loading-success', 't0000', (c) => c.op !== 'stroke')).ok).toBe(false);
  });
});

describe('overrides', () => {
  it('overrides_are_documented', () => {
    const keys = Object.keys(JSON.parse(readFileSync(new URL('golden-img/overrides.json', fixtures), 'utf8')));
    const readme = readFileSync(new URL('README.md', fixtures), 'utf8');
    const section = readme.split('## Image tolerance overrides')[1]?.split(/\n## /)[0] ?? '';
    for (const k of keys) expect(section, k).toMatch(new RegExp(`^- \`${k}\``, 'm'));
  });
});
