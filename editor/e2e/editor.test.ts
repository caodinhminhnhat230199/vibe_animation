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
});
