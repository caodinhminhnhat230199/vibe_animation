import { describe, expect, it, vi } from 'vitest';
import { displayName, exportName, FileTooLarge, openFile, saveFile, saveName, SOURCE_TYPES, type FileEnv } from '../src/io/files';

/** A handle whose writable records every call. */
function fakeHandle(file?: File) {
  const calls: unknown[][] = [];
  const handle = {
    getFile: async () => file,
    createWritable: async () => ({
      write: async (d: unknown) => void calls.push(['write', d]),
      close: async () => void calls.push(['close']),
    }),
  } as unknown as FileSystemFileHandle;
  return { handle, calls };
}

const env = (over: Partial<FileEnv> = {}): FileEnv => ({ pickFile: vi.fn(async () => null), download: vi.fn(), ...over });

describe('file names', () => {
  it('save_export_and_display_names', () => {
    expect(saveName('Untitled')).toBe('Untitled.vbie.json');
    expect(saveName('a.vbie')).toBe('a.vbie.json');
    expect(saveName('a.vbie.json')).toBe('a.vbie.json');
    expect(exportName('a.vbie.json')).toBe('a.vbie');
    expect(exportName('Untitled')).toBe('Untitled.vbie');
    expect(displayName('a.vbie.json')).toBe('a');
    expect(displayName('a.vbie')).toBe('a');
  });
});

describe('saveFile', () => {
  it('saveFile_writes_through_an_existing_handle', async () => {
    const { handle, calls } = fakeHandle();
    const picker = vi.fn();
    const e = env({ showSaveFilePicker: picker });
    expect(await saveFile('{}', 'a.vbie.json', handle, e)).toBe(handle);
    expect(calls).toEqual([['write', '{}'], ['close']]);
    expect(picker).not.toHaveBeenCalled();
    expect(e.download).not.toHaveBeenCalled();
  });

  it('saveFile_uses_the_picker_then_download', async () => {
    const { handle, calls } = fakeHandle();
    const picker = vi.fn(async () => handle);
    expect(await saveFile('{}', 'a.vbie.json', undefined, env({ showSaveFilePicker: picker }))).toBe(handle);
    expect(picker).toHaveBeenCalledWith({ suggestedName: 'a.vbie.json' });
    expect(calls).toEqual([['write', '{}'], ['close']]);
    await saveFile('{}', 'a.vbie.json', undefined, env({ showSaveFilePicker: picker }), SOURCE_TYPES);
    expect(picker).toHaveBeenLastCalledWith({ suggestedName: 'a.vbie.json', types: SOURCE_TYPES });

    const plain = env();
    expect(await saveFile('{}', 'a.vbie', undefined, plain)).toBeUndefined();
    expect(plain.download).toHaveBeenCalledWith(expect.any(Blob), 'a.vbie');
  });
});

describe('openFile', () => {
  it('openFile_reads_picker_or_input', async () => {
    const file = new File([new Uint8Array([1, 2, 3])], 'g.vbie.json');
    const { handle } = fakeHandle(file);
    expect(await openFile(env({ showOpenFilePicker: async () => [handle] }))).toEqual({ name: 'g.vbie.json', bytes: new Uint8Array([1, 2, 3]), handle });

    const input = env({ pickFile: async () => file });
    expect(await openFile(input)).toEqual({ name: 'g.vbie.json', bytes: new Uint8Array([1, 2, 3]) });

    const aborted = env({ showOpenFilePicker: async () => Promise.reject(new DOMException('', 'AbortError')) });
    expect(await openFile(aborted)).toBeNull();
    expect(await openFile(env())).toBeNull(); // the input was dismissed
  });

  it('open_svg_uses_svg_accept', async () => {
    const input = env();
    await openFile(input, 'svg');
    expect(input.pickFile).toHaveBeenCalledWith('.svg');
    await openFile(input);
    expect(input.pickFile).toHaveBeenLastCalledWith('.vbie,.json');
    const picker = vi.fn(async () => Promise.reject(new DOMException('', 'AbortError')));
    await openFile(env({ showOpenFilePicker: picker }), 'svg');
    expect(picker).toHaveBeenCalledWith({ types: [{ description: 'SVG', accept: { 'image/svg+xml': ['.svg'] } }] });
  });

  it('open_checks_max_bytes_before_reading', async () => {
    const file = new File(['12345'], 'big.svg');
    const read = vi.spyOn(file, 'arrayBuffer');
    const { handle } = fakeHandle(file);
    await expect(openFile(env({ pickFile: async () => file }), 'svg', 4)).rejects.toBeInstanceOf(FileTooLarge);
    await expect(openFile(env({ showOpenFilePicker: async () => [handle] }), 'svg', 4)).rejects.toBeInstanceOf(FileTooLarge);
    expect(read).not.toHaveBeenCalled();
    expect(await openFile(env({ pickFile: async () => file }), 'svg', 5)).toEqual({ name: 'big.svg', bytes: new TextEncoder().encode('12345') });
  });
});
