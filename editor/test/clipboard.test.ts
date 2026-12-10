import { describe, expect, it } from 'vitest';
import { clipText, importMessage, readClip } from '../src/io/clipboard';

describe('clipboard', () => {
  it('read_clip_kinds', () => {
    expect(readClip('  <svg xmlns="http://www.w3.org/2000/svg"></svg>')).toEqual({ kind: 'svg', svg: '  <svg xmlns="http://www.w3.org/2000/svg"></svg>' });
    expect(readClip('<?xml version="1.0"?><svg/>')).toEqual({ kind: 'svg', svg: '<?xml version="1.0"?><svg/>' });
    const text = clipText({ vbie: 'nodes', version: 1, source: 'doc-1', objects: [{ type: 'Shape', id: 2 }] });
    expect(readClip(text)).toEqual({ kind: 'nodes', source: 'doc-1', objects: [{ type: 'Shape', id: 2 }] });
    expect(readClip('{"vbie":"nodes","version":1,"objects":[]}')).toEqual({ kind: 'nodes', objects: [] }); // no source: refs dangle
    for (const bad of ['{"vbie":"nodes","version":2,"objects":[]}', '{"vbie":"nodes","version":1,"objects":{}}', 'hello', '{', 'null', '']) {
      expect([bad, readClip(bad)]).toEqual([bad, null]);
    }
  });

  it('import_message', () => {
    expect(importMessage({ width: 1, height: 1, paths: 3, skipped: {} })).toBe('Imported 3 paths');
    expect(importMessage({ width: 1, height: 1, paths: 1, skipped: { filter: 2, mask: 1 } })).toBe('Imported 1 path; skipped 2 filters, 1 mask');
    expect(importMessage({ width: 1, height: 1, paths: 0, skipped: { image: 1 } })).toBe('Imported 0 paths; skipped 1 image');
  });
});
