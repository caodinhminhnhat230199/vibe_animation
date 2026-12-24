// File System Access pickers are not in lib.dom: declared here, used when the browser has them.
export interface FileEnv {
  showOpenFilePicker?: (o?: object) => Promise<FileSystemFileHandle[]>;
  showSaveFilePicker?: (o?: object) => Promise<FileSystemFileHandle>;
  pickFile(accept: string): Promise<File | null>; // <input type=file accept=…>
  download(blob: Blob, name: string): void; // <a download>
}

type Pickers = Pick<FileEnv, 'showOpenFilePicker' | 'showSaveFilePicker'>;
const pickers = () => globalThis as unknown as Pickers;

export const browserEnv: FileEnv = {
  get showOpenFilePicker() {
    return pickers().showOpenFilePicker?.bind(globalThis);
  },
  get showSaveFilePicker() {
    return pickers().showSaveFilePicker?.bind(globalThis);
  },
  pickFile: (accept) =>
    new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = accept;
      input.onchange = () => resolve(input.files?.[0] ?? null);
      input.oncancel = () => resolve(null);
      input.click();
    }),
  download(blob, name) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = name;
    document.body.append(a); // some browsers ignore clicks on detached anchors
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000); // the download may start after the click returns
  },
};

export interface OpenedFile { name: string; bytes: Uint8Array; handle?: FileSystemFileHandle }

export const isAbort = (e: unknown) => e instanceof DOMException && e.name === 'AbortError';

/** The picked file is over `openFile`'s `maxBytes`; it was not read. */
export class FileTooLarge extends Error {}

const OPEN = {
  vbie: { accept: '.vbie,.json', types: [{ description: 'vbie file', accept: { 'application/json': ['.json'], 'application/octet-stream': ['.vbie'] } }] },
  svg: { accept: '.svg', types: [{ description: 'SVG', accept: { 'image/svg+xml': ['.svg'] } }] },
  figma: { accept: '.json', types: [{ description: 'Figma JSON', accept: { 'application/json': ['.json'] } }] },
  psd: { accept: '.psd', types: [{ description: 'Photoshop document', accept: { 'image/vnd.adobe.photoshop': ['.psd'] } }] },
  raster: { accept: '.png,.jpg,.jpeg', types: [{ description: 'Artwork', accept: { 'image/png': ['.png'], 'image/jpeg': ['.jpg', '.jpeg'] } }] },
};

/** The picker when present, else a file input. A dismissed picker is null; a file over `maxBytes` throws FileTooLarge unread. */
export async function openFile(env: FileEnv = browserEnv, kind: keyof typeof OPEN = 'vbie', maxBytes = Infinity): Promise<OpenedFile | null> {
  const read = async (file: File) => {
    if (file.size > maxBytes) throw new FileTooLarge(file.name);
    return new Uint8Array(await file.arrayBuffer());
  };
  if (env.showOpenFilePicker) {
    let handle: FileSystemFileHandle;
    try {
      [handle] = await env.showOpenFilePicker({ types: OPEN[kind].types });
    } catch (e) {
      if (isAbort(e)) return null;
      throw e;
    }
    const file = await handle.getFile();
    return { name: file.name, bytes: await read(file), handle };
  }
  const file = await env.pickFile(OPEN[kind].accept);
  return file && { name: file.name, bytes: await read(file) };
}

export const SOURCE_TYPES = [{ description: 'vbie source', accept: { 'application/json': ['.vbie.json'] } }];

/** Writes through `handle`, else a save picker (its handle is returned), else a download. `types` filters the picker. */
export async function saveFile(
  data: BlobPart, name: string, handle: FileSystemFileHandle | undefined, env: FileEnv = browserEnv, types?: object[],
): Promise<FileSystemFileHandle | undefined> {
  const target = handle ?? (await env.showSaveFilePicker?.({ suggestedName: name, ...(types && { types }) }));
  if (!target) {
    env.download(new Blob([data]), name);
    return undefined;
  }
  const w = await target.createWritable();
  await w.write(data);
  await w.close();
  return target;
}

export const displayName = (fileName: string) => fileName.replace(/(\.vbie\.json|\.vbie|\.json)$/, '');
export const saveName = (fileName: string) => `${displayName(fileName)}.vbie.json`;
export const exportName = (fileName: string) => `${displayName(fileName)}.vbie`;
