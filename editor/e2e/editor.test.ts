import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build, preview, type PreviewServer } from 'vite';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest';

// The production build in the installed Chrome: what jsdom cannot cover (layout, pointer capture, the clipboard,
// file handles, IndexedDB). The native file dialogs stay a manual check: a page cannot drive them, so the pickers
// here return real handles from the origin's private file system.
const root = join(import.meta.dirname, '..');
const mac = process.platform === 'darwin';
const mod = mac ? 'Meta' : 'Control';
let outDir: string;
let server: PreviewServer;
let browser: Browser;
let page: Page;
let errors: string[];

beforeAll(async () => {
  outDir = mkdtempSync(join(tmpdir(), 'vbie-e2e-'));
  await build({ root, logLevel: 'error', build: { outDir, emptyOutDir: true, chunkSizeWarningLimit: 5000 } });
  server = await preview({ root, logLevel: 'error', build: { outDir }, preview: { host: '127.0.0.1', port: 0 } });
  browser = await chromium.launch({ channel: 'chrome' });
});

afterAll(async () => {
  await browser?.close();
  await server?.close();
  if (outDir) rmSync(outDir, { recursive: true, force: true });
});

beforeEach(async () => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  await context.addInitScript(() => {
    const handle = async () => (await navigator.storage.getDirectory()).getFileHandle('picked.vbie.json', { create: true });
    Object.assign(window, { showSaveFilePicker: handle, showOpenFilePicker: async () => [await handle()] });
  });
  page = await context.newPage();
  errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('dialog', (d) => void d.accept());
  await page.goto(server.resolvedUrls!.local[0]!);
  await page.getByRole('tree').waitFor();
});

afterEach(async () => {
  await page.context().close();
  expect(errors).toEqual([]);
});

const layers = () => page.getByRole('treeitem').filter({ hasNotText: 'Artboard' });
const field = (name: string) => page.locator('.design-fields').getByRole('textbox', { name, exact: true });
const button = (name: string) => page.getByRole('button', { name, exact: true });

/** Drags on the canvas between two points given from its centre. */
async function drag(from: [number, number], to: [number, number]) {
  const box = (await page.locator('canvas.viewport').boundingBox())!;
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(cx + from[0], cy + from[1]);
  await page.mouse.down();
  await page.mouse.move(cx + to[0], cy + to[1], { steps: 8 });
  await page.mouse.up();
}

async function drawRect() {
  await page.keyboard.press('r');
  await drag([-60, -60], [0, 0]);
  await expect.poll(() => layers().count()).toBe(1);
}

describe('editor in Chrome', () => {
  it('draws_moves_and_undoes_with_the_mouse', async () => {
    await drawRect();
    expect(await button('Undo').isEnabled()).toBe(true);
    const x = Number(await field('X').inputValue());
    await drag([-30, -30], [40, -30]);
    await expect.poll(async () => Number(await field('X').inputValue())).toBeGreaterThan(x);
    await button('Undo').click();
    await expect.poll(async () => Number(await field('X').inputValue())).toBe(x);
    await button('Undo').click();
    await expect.poll(() => layers().count()).toBe(0);
    expect(await button('Undo').isEnabled()).toBe(false);
  });

  it('drops_a_large_photo_and_picks_its_color_for_a_shape', async () => {
    await drawRect();
    await page.evaluate(async () => {
      const photo = new OffscreenCanvas(3000, 2000); // six megapixels: more than the core takes
      const ctx = photo.getContext('2d')!;
      ctx.fillStyle = '#ff0000';
      ctx.fillRect(0, 0, 3000, 2000);
      const file = new File([await photo.convertToBlob({ type: 'image/jpeg' })], 'photo.jpg', { type: 'image/jpeg' });
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(file);
      const canvas = document.querySelector('canvas.viewport')!;
      const box = canvas.getBoundingClientRect();
      canvas.dispatchEvent(new DragEvent('drop', {
        bubbles: true, cancelable: true, dataTransfer, clientX: box.x + box.width / 2, clientY: box.y + box.height / 2,
      }));
    });
    await expect.poll(() => layers().count(), { timeout: 10_000 }).toBe(2); // decoding takes about a second
    const [w, h] = [Number(await field('W').inputValue()), Number(await field('H').inputValue())];
    expect(w / h).toBeCloseTo(1.5, 1);
    await page.keyboard.press('['); // behind the rectangle
    await expect.poll(() => layers().allTextContents()).toEqual([expect.stringContaining('Rectangle'), expect.stringContaining('photo')]);
    await layers().first().click();
    await page.keyboard.press('i');
    const box = (await page.locator('canvas.viewport').boundingBox())!;
    await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2 + 40);
    await expect.poll(() => page.locator('canvas.viewport').evaluate((c) => (c as HTMLElement).style.cursor)).toMatch(/F[DEF]0[0-3]0[0-3]/);
    await page.mouse.click(box.x + box.width / 2 + 40, box.y + box.height / 2 + 40);
    await expect.poll(() => page.getByRole('textbox', { name: 'Hex' }).first().inputValue()).toMatch(/^F[DEF]0[0-3]0[0-3]$/);
  });

  it('draws_an_arrow_flips_it_and_copies_its_style', async () => {
    await page.keyboard.press('Shift+L');
    await drag([-60, -40], [60, 20]);
    await expect.poll(() => layers().count()).toBe(1);
    const x = await field('X').inputValue();
    await page.keyboard.press('Shift+H');
    await page.keyboard.press('Shift+H');
    expect(await field('X').inputValue()).toBe(x);
    await page.keyboard.press(`Alt+${mod}+c`);
    await page.getByText('Style copied').waitFor();
    await page.keyboard.press('r');
    await drag([-60, 60], [0, 90]);
    await expect.poll(() => layers().count()).toBe(2);
    expect(await page.getByRole('group', { name: 'Stroke 1' }).count()).toBe(0);
    await page.keyboard.press(`Alt+${mod}+v`);
    await expect.poll(() => page.getByRole('group', { name: 'Stroke 1' }).count()).toBe(1);
    if (process.env.VBIE_E2E_SHOT) await page.screenshot({ path: process.env.VBIE_E2E_SHOT });
    await page.keyboard.press(`${mod}+a`);
    await page.keyboard.press('Delete');
    await expect.poll(() => layers().count()).toBe(0);
  });

  it('draws_by_hand_places_an_icon_and_runs_text_along_a_shape', async () => {
    await page.keyboard.press('Shift+P');
    await drag([-120, 90], [60, 120]);
    await expect.poll(() => page.getByRole('treeitem', { name: 'Brush' }).count()).toBe(1);
    await page.getByRole('menuitem', { name: 'Insert', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Icons and shapes…' }).click();
    await page.getByRole('button', { name: 'Heart', exact: true }).click();
    await expect.poll(() => page.getByRole('treeitem', { name: 'Heart' }).count()).toBe(1);
    // The icon, a Group, is still selected: a new shape goes on the artboard, not into it.
    await page.keyboard.press('o');
    await drag([20, -110], [120, -10]);
    await page.keyboard.press('t');
    await drag([-100, -80], [-20, -50]);
    const path = page.getByRole('combobox', { name: 'On path' });
    await path.selectOption('Ellipse 1');
    await expect.poll(() => field('X').inputValue()).not.toBe('');
    expect(await page.getByRole('textbox', { name: 'Path offset' }).inputValue()).toBe('0');
  });

  it('imports_psd_layers_from_the_insert_menu', async () => {
    const psd = readFileSync(join(root, '../core/crates/vbie-editor-core/tests/psd/character.psd')).toString('base64');
    await page.evaluate(async (base64) => {
      const handle = await (await navigator.storage.getDirectory()).getFileHandle('hero.psd', { create: true });
      const writable = await handle.createWritable();
      await writable.write(Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)));
      await writable.close();
      Object.assign(window, { showOpenFilePicker: async () => [handle] });
    }, psd);
    await page.getByRole('menuitem', { name: 'Insert', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Import PSD layers…' }).click();
    await page.getByText('Imported 5 layers').waitFor();
    if (process.env.VBIE_E2E_SHOT) await page.screenshot({ path: process.env.VBIE_E2E_SHOT });
    await button('Undo').click();
    await expect.poll(() => layers().count()).toBe(0);
  });

  // On a Mac, Chrome writes the user's own clipboard: opt in there with VBIE_E2E_CLIPBOARD=1.
  it.skipIf(mac && process.env.VBIE_E2E_CLIPBOARD !== '1')('copies_and_pastes_through_the_system_clipboard', async () => {
    await drawRect();
    await page.keyboard.press(`${mod}+c`);
    await page.keyboard.press(`${mod}+v`);
    await expect.poll(() => layers().count()).toBe(2);
  });

  it('saves_to_a_file_handle_and_opens_it_again', async () => {
    await drawRect();
    await page.keyboard.press(`${mod}+s`);
    await page.getByText('Saved picked.vbie.json').waitFor();
    await page.keyboard.press('Delete');
    await expect.poll(() => layers().count()).toBe(0);
    await page.keyboard.press(`${mod}+o`);
    await expect.poll(() => layers().count()).toBe(1);
  });

  it('a_reload_restores_the_document_and_a_hidden_layers_opacity', async () => {
    await drawRect();
    await field('Opacity').fill('40');
    await field('Opacity').press('Enter');
    await layers().first().hover();
    await button('Hide layer').click();
    await expect.poll(() => field('Opacity').inputValue()).toBe('0%');
    await page.waitForTimeout(1200); // the session snapshot is saved 800 ms after a change
    await page.reload();
    await layers().first().click();
    await button('Show layer').click();
    await expect.poll(() => field('Opacity').inputValue()).toBe('40%');
  });

  it('the_toolbar_groups_do_not_overlap_in_a_narrow_window', async () => {
    await page.setViewportSize({ width: 860, height: 700 });
    const redo = (await button('Redo').boundingBox())!;
    const design = (await button('Design').boundingBox())!;
    expect(redo.x + redo.width).toBeLessThanOrEqual(design.x);
  });

  it('dragging_1000_imported_layers_keeps_up', async () => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400">${Array.from({ length: 1000 }, (_, i) =>
      `<rect x="${(i % 40) * 10}" y="${Math.floor(i / 40) * 10}" width="8" height="8"/>`).join('')}</svg>`;
    await page.evaluate((text) => {
      const data = new DataTransfer();
      data.setData('text/plain', text);
      window.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    }, svg);
    await expect.poll(() => layers().count()).toBeGreaterThan(1000);
    const x = await field('X').inputValue();
    // The time from a pointer move to the end of React's work for it: the median of 30 moves.
    const median = await page.evaluate(async () => {
      const canvas = document.querySelector('canvas.viewport')!;
      const r = canvas.getBoundingClientRect();
      canvas.setPointerCapture = () => {};
      const send = (type: string, dx: number, buttons: number) => canvas.dispatchEvent(new PointerEvent(type, {
        bubbles: true, isPrimary: true, pointerId: 1, buttons, button: type === 'pointermove' ? -1 : 0,
        clientX: r.left + r.width / 2 + dx, clientY: r.top + r.height / 2,
      }));
      send('pointerdown', 0, 1);
      const times: number[] = [];
      for (let i = 1; i <= 30; i++) {
        const start = performance.now();
        send('pointermove', 5 + i, 1);
        await null; await null; await null;
        times.push(performance.now() - start);
        await new Promise(requestAnimationFrame);
      }
      send('pointerup', 40, 0);
      return times.sort((a, b) => a - b)[15]!;
    });
    await expect.poll(() => field('X').inputValue()).not.toBe(x); // the drag did move them
    console.log(`drag with 1000 layers: ${median.toFixed(1)} ms per move`);
    expect(median).toBeLessThan(40); // about 2 ms on a laptop; it was 100 ms when a panel queried every layer
  });

  it('shares_a_video_a_gif_and_a_link', async () => {
    page.setDefaultTimeout(5000); // name the step that hangs, not the whole test
    await drawRect();
    await button('Animate').click();
    await page.getByRole('menuitem', { name: 'File' }).click();
    await page.getByRole('menuitem', { name: /^Share as/ }).click();
    const dialog = page.getByRole('dialog', { name: 'Share animation' });
    const exportAs = async (format: string) => {
      await dialog.getByRole('radio', { name: format }).check();
      const [download] = await Promise.all([page.waitForEvent('download'), dialog.getByRole('button', { name: 'Export' }).click()]);
      const path = join(outDir, download.suggestedFilename());
      await download.saveAs(path);
      return path;
    };
    const inPage = (path: string, mime: string) => [readFileSync(path).toString('base64'), mime];

    const video = await page.evaluate(async ([data, mime]) => {
      const el = Object.assign(document.createElement('video'), { muted: true, preload: 'auto' });
      el.src = `data:${mime};base64,${data}`;
      await new Promise((resolve, reject) => { el.onloadeddata = resolve; el.onerror = () => reject(new Error(el.error?.message)); });
      return [el.videoWidth, el.videoHeight, el.duration];
    }, inPage(await exportAs('MP4 video'), 'video/mp4'));
    expect(Math.max(video[0]!, video[1]!)).toBe(1080);
    expect(video[2]).toBeCloseTo(1, 1);

    // One loud moment at 0.5 s of an otherwise silent 3 s sound lands at 0.5 s of the 1 s video.
    const wav = Buffer.alloc(44 + 3 * 48000 * 2);
    wav.write('RIFF', 0); wav.writeUInt32LE(wav.length - 8, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16);
    wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22); wav.writeUInt32LE(48000, 24); wav.writeUInt32LE(96000, 28);
    wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(wav.length - 44, 40);
    for (let i = 0; i < 480; i++) wav.writeInt16LE(Math.round(Math.sin(i / 4) * 30000), 44 + (24000 + i) * 2);
    await dialog.getByLabel(/^Sound/).setInputFiles({ name: 'beep.wav', mimeType: 'audio/wav', buffer: wav });
    const heard = await page.evaluate(async ([data]) => {
      const bytes = Uint8Array.from(atob(data!), (c) => c.charCodeAt(0));
      const el = Object.assign(document.createElement('video'), { muted: true, preload: 'auto' });
      el.src = URL.createObjectURL(new Blob([bytes], { type: 'video/mp4' }));
      await new Promise((resolve, reject) => { el.onloadeddata = resolve; el.onerror = () => reject(new Error(el.error?.message)); });
      const sound = await new OfflineAudioContext(2, 1, 48000).decodeAudioData(bytes.buffer);
      const at = sound.getChannelData(0).findIndex((v) => Math.abs(v) > 0.3);
      return { video: el.duration, sound: sound.duration, at: at / 48000 };
    }, inPage(await exportAs('MP4 video'), 'video/mp4'));
    console.log(`sound in the video: ${JSON.stringify(heard)}`);
    expect(heard.video).toBeCloseTo(1, 1);
    expect(Math.abs(heard.at - 0.5)).toBeLessThan(0.02);

    const gif = await page.evaluate(async ([data, mime]) => {
      const el = new Image();
      el.src = `data:${mime};base64,${data}`;
      await el.decode();
      return Math.max(el.naturalWidth, el.naturalHeight);
    }, inPage(await exportAs('GIF'), 'image/gif'));
    expect(gif).toBe(480);

    // The shape is drawn: more than the empty, transparent page.
    const drawn = (viewer: Page) => expect.poll(() => viewer.evaluate(() => {
      const canvas = document.querySelector('canvas')!;
      if (canvas.hidden || canvas.width === 0) return document.getElementById('message')!.textContent;
      const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
      return new Set(new Uint32Array(data.buffer)).size > 1;
    })).toBe(true);
    const viewer = await page.context().newPage();
    viewer.on('pageerror', (e) => errors.push(e.message));

    await dialog.getByRole('radio', { name: 'Link' }).check();
    await dialog.getByRole('button', { name: 'Create link' }).click();
    const link = await dialog.getByRole('textbox', { name: 'Link' }).inputValue();
    await viewer.goto(link);
    await drawn(viewer);
    // Only the part after # changes; the page reloads itself.
    await viewer.goto(`${link.slice(0, link.indexOf('d='))}d=broken`);
    await expect.poll(() => viewer.locator('#message').textContent()).toContain('damaged');
  });

  it('shares_every_state_of_a_button_that_nobody_taps', async () => {
    page.setDefaultTimeout(5000);
    await button('Start from a template').click();
    await page.getByRole('button', { name: /^Like button/ }).click();
    await expect.poll(() => page.getByRole('tab', { name: 'Like button' }).count()).toBe(1);
    await page.getByRole('menuitem', { name: 'File' }).click();
    await page.getByRole('menuitem', { name: /^Share as/ }).click();
    const dialog = page.getByRole('dialog', { name: 'Share animation' });
    const [download] = await Promise.all([
      page.waitForEvent('download', { timeout: 30_000 }), dialog.getByRole('button', { name: 'Export' }).click(),
    ]);
    const path = join(outDir, download.suggestedFilename());
    await download.saveAs(path);
    expect(await dialog.getByRole('status').textContent()).toMatch(/MB\)\.$/);
    const { duration, middles } = await page.evaluate(async (data) => {
      const el = Object.assign(document.createElement('video'), { muted: true, preload: 'auto' });
      el.src = `data:video/mp4;base64,${data}`;
      await new Promise((resolve, reject) => { el.onloadeddata = resolve; el.onerror = () => reject(new Error(el.error?.message)); });
      const canvas = Object.assign(document.createElement('canvas'), { width: el.videoWidth, height: el.videoHeight });
      const ctx = canvas.getContext('2d')!;
      const found: number[][] = [];
      for (const at of [1, 2.4, 3.2]) { // at rest, liked, unliked
        el.currentTime = at;
        await new Promise((resolve) => { el.onseeked = resolve; });
        ctx.drawImage(el, 0, 0);
        found.push([...ctx.getImageData(canvas.width / 2, canvas.height / 2, 1, 1).data]);
      }
      return { duration: el.duration, middles: found };
    }, readFileSync(path).toString('base64'));
    expect(duration).toBeCloseTo(3.33, 1);
    const apart = (a: number[], b: number[]) => Math.max(...a.map((v, i) => Math.abs(v - b[i]!)));
    expect(apart(middles[0]!, middles[1]!)).toBeGreaterThan(40);
    expect(apart(middles[0]!, middles[2]!)).toBeLessThan(10);
  });

  it('starts_from_a_template_that_the_picker_draws', async () => {
    await button('Start from a template').click();
    const card = page.getByRole('button', { name: /^Cat/ });
    const colours = () => card.locator('canvas').evaluate((el: HTMLCanvasElement) => (el.width === 0 ? 0
      : new Set(new Uint32Array(el.getContext('2d')!.getImageData(0, 0, el.width, el.height).data.buffer)).size));
    await expect.poll(colours).toBeGreaterThan(20);
    await card.click();
    await expect.poll(() => page.getByRole('tab', { name: 'Cat' }).count()).toBe(1);
    await expect.poll(() => page.getByRole('treeitem', { name: /Heart/ }).count()).toBe(1);
    expect(await button('Preview').isEnabled()).toBe(true);
  });
});
