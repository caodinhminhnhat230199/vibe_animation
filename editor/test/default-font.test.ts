import { describe, expect, it, vi } from 'vitest';
import { bytesToBase64, DefaultFontLoader } from '../src/core/default-font';

describe('DefaultFontLoader', () => {
  it('encodes_bytes_in_chunks_and_reads_inline_data_uri', () => {
    const sample = new Uint8Array(70_000);
    for (let i = 0; i < sample.length; i++) sample[i] = i & 0xff;
    const b64 = bytesToBase64(sample);
    const loader = new DefaultFontLoader(`data:font/ttf;base64,${b64}`);
    expect(loader.preload()).toBeNull();
    expect(loader.read()).toBe(b64);
  });

  it('preloads_from_url_and_handles_http_or_network_failures_without_throwing', async () => {
    const bytes = new Uint8Array([1, 2, 3, 4]);
    const okFetch = vi.fn(async () => ({ ok: true, arrayBuffer: async () => bytes.buffer }) as Response);
    const loader = new DefaultFontLoader('/assets/Roboto.ttf', okFetch);
    expect(() => loader.read()).toThrow('still loading');
    const pending = loader.preload();
    expect(pending).not.toBeNull();
    expect(loader.preload()).toBe(pending); // deduplicated in-flight fetch
    await expect(pending).resolves.toBe(bytesToBase64(bytes));
    expect(loader.read()).toBe(bytesToBase64(bytes));
    expect(okFetch).toHaveBeenCalledTimes(1);

    const httpErr = new DefaultFontLoader('/bad.ttf', async () => ({ ok: false, status: 404 }) as Response);
    await expect(httpErr.preload()).resolves.toBeNull();
    expect(() => httpErr.read()).toThrow('Failed to load default font (404)');

    const netErr = new DefaultFontLoader('/offline.ttf', async () => { throw new Error('network down'); });
    await expect(netErr.preload()).resolves.toBeNull();
    expect(() => netErr.read()).toThrow('network down');
  });
});
