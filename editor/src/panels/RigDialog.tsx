import './agent-settings.css';
import './drawing-dialogs.css';
import { useEffect, useId, useRef, useState, type PointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { imageDimensions } from '../core/reference-dimensions';
import type { Pt2 } from '../core/types';
import { imageBytes, IMAGE_TOO_BIG, isImage, MAX_IMAGE_FILE_BYTES } from '../io/image';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { MAX_PARTS, outlineOf, PART_NAMES, removePart, rigArgs, type Part } from './rig-parts';
import { useDialog } from './use-dialog';

interface Picture { bytes: Uint8Array; type: string; size: Pt2 }
let kept: { picture: Picture; parts: Part[] } | null = null; // unfinished work, so closing the dialog does not lose it
const COLORS = ['#ff6b6b', '#4dabf7', '#51cf66', '#fcc419', '#cc5de8', '#ff922b', '#22b8cf', '#f06595'];
const path = (points: readonly Pt2[]) => points.map((p) => p.join()).join(' ');

/** Cuts a picture into parts the user outlines and joins them with bones, as one undo step. */
export function RigDialog({ core, ui, edit, onClose }: { core: EditorCore; ui: Store<UiState>; edit: Edit; onClose: () => void }) {
  const id = useId();
  const dialog = useDialog(() => {
    if (drawing.length === 0 && joining === null) return onClose();
    setDrawing([]);
    setJoining(null);
  });
  const [picture, setPicture] = useState<Picture | null>(() => kept?.picture ?? null);
  const [parts, setParts] = useState<Part[]>(() => kept?.parts ?? []);
  const [drawing, setDrawing] = useState<Pt2[]>([]);
  const [joining, setJoining] = useState<number | null>(null); // the part whose joint the next press sets
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const nextKey = useRef(Math.max(-1, ...parts.map((p) => p.key)) + 1);
  const loads = useRef(0); // only the last file chosen counts
  const [url, setUrl] = useState('');
  useEffect(() => { kept = picture && { picture, parts }; }, [picture, parts]);
  useEffect(() => {
    if (!picture) return;
    const made = URL.createObjectURL(new Blob([picture.bytes as BlobPart], { type: picture.type }));
    setUrl(made);
    return () => URL.revokeObjectURL(made);
  }, [picture]);

  const fail = (e: unknown) => setError(e instanceof Error ? e.message : String(e));
  const open = async (file: File | undefined) => {
    if (!file) return;
    const load = ++loads.current;
    setError('');
    try {
      if (!isImage(file)) throw new Error('Choose a PNG or JPEG picture.');
      if (file.size > MAX_IMAGE_FILE_BYTES) throw new Error(IMAGE_TOO_BIG);
      const bytes = await imageBytes(file);
      if (load !== loads.current) return;
      const type = bytes[0] === 0x89 ? 'image/png' : 'image/jpeg';
      const size = imageDimensions(new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), type);
      setPicture({ bytes, size, type });
      setParts([]);
      setJoining(null);
    } catch (e) {
      if (load === loads.current) fail(e);
    }
  };
  const change = (key: number, next: Partial<Part>) => setParts((list) => list.map((p) => (p.key === key ? { ...p, ...next } : p)));

  const at = (e: PointerEvent<SVGSVGElement>): Pt2 => {
    const r = e.currentTarget.getBoundingClientRect();
    const [w, h] = picture!.size;
    return [((e.clientX - r.left) / (r.width || w)) * w, ((e.clientY - r.top) / (r.height || h)) * h];
  };
  const down = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    setError('');
    if (joining !== null) {
      change(joining, { joint: at(e) });
      return setJoining(null);
    }
    if (parts.length >= MAX_PARTS) return setError(`A character has at most ${MAX_PARTS} parts.`);
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setDrawing([at(e)]);
  };
  const move = (e: PointerEvent<SVGSVGElement>) => {
    if (drawing.length > 0 && (e.buttons & 1) !== 0) {
      const p = at(e);
      setDrawing((d) => [...d, p]);
    }
  };
  const up = () => {
    if (drawing.length === 0 || !picture) return;
    const outline = outlineOf(drawing, picture.size);
    setDrawing([]);
    if (!outline) return setError('Draw a loop around the part.');
    const used = new Set(parts.map((p) => p.name));
    setParts([...parts, {
      key: nextKey.current++, outline, joint: null, parent: parts[0]?.key ?? null,
      name: PART_NAMES.find((n) => !used.has(n)) ?? `Part ${parts.length + 1}`,
    }]);
  };
  const create = async () => {
    const board = core.artboard();
    if (!board || !picture) return;
    setBusy(true);
    setError('');
    await new Promise((done) => setTimeout(done, 30)); // show the busy button before the core blocks the page
    edit(() => {
      try {
        const out = core.referenceTool('rig_character', rigArgs(parts, picture.size, [board.width / 2, board.height / 2]), picture.bytes);
        if (out.kind !== 'json') return;
        const made = out.value as { id: number; warning?: string };
        ui.set({ selection: [made.id], tool: 'select', status: made.warning ?? '' });
        kept = null;
        onClose();
      } catch (e) {
        fail(e);
      }
    });
    setBusy(false);
  };
  const line = picture ? Math.max(...picture.size) / 300 : 1;

  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialog} className="ai-settings-dialog rig-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <div>
            <h2 id={`${id}-title`}>Rig a picture</h2>
            <p className="ai-settings-sub">Draw a loop around each part, the body first. Each part gets a bone you can turn and animate.</p>
          </div>
          <button type="button" className="ai-settings-close" aria-label="Close" onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          <label className="draw-row">Picture
            <input type="file" aria-label="Picture" accept="image/png,image/jpeg" onChange={(e) => void open(e.currentTarget.files?.[0])} />
          </label>
          {picture && (
            <div className="rig-main">
              <svg className="rig-picture" viewBox={`0 0 ${picture.size.join(' ')}`} role="application" aria-label="Picture to outline" data-joining={joining !== null || undefined}
                onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={() => setDrawing([])}>
                <image href={url || undefined} width={picture.size[0]} height={picture.size[1]} />
                {parts.map((p, i) => (
                  <g key={p.key} stroke={COLORS[i % COLORS.length]} strokeWidth={line}>
                    <polygon points={path(p.outline)} fill={COLORS[i % COLORS.length]} fillOpacity={0.25} />
                    {p.joint && <circle cx={p.joint[0]} cy={p.joint[1]} r={line * 3} fill="#fff" />}
                  </g>
                ))}
                {drawing.length > 1 && <polyline points={path(drawing)} fill="none" stroke="#0d99ff" strokeWidth={line} />}
              </svg>
              <ol className="rig-parts" aria-label="Parts">
                {parts.map((p, i) => (
                  <li key={p.key}>
                    <span className="rig-swatch" style={{ background: COLORS[i % COLORS.length] }} />
                    <input type="text" aria-label={`Name of part ${i + 1}`} list={`${id}-names`} maxLength={40} value={p.name} onChange={(e) => change(p.key, { name: e.currentTarget.value })} />
                    <button type="button" aria-label={`Delete ${p.name}`} onClick={() => { setParts(removePart(parts, p.key)); setJoining(null); }}>×</button>
                    {i > 0 && (
                      <select aria-label={`${p.name} is joined to`} value={p.parent ?? ''} onChange={(e) => change(p.key, { parent: e.currentTarget.value === '' ? null : Number(e.currentTarget.value) })}>
                        <option value="">Not joined</option>
                        {parts.slice(0, i).map((q) => <option key={q.key} value={q.key}>Joined to {q.name}</option>)}
                      </select>
                    )}
                    <button type="button" className="rig-joint" aria-pressed={joining === p.key} title="Where the part turns; without one it is found from the outlines" onClick={() => setJoining(joining === p.key ? null : p.key)}>
                      {joining === p.key ? 'Press on the picture' : p.joint ? 'Move joint' : 'Set joint'}
                    </button>
                  </li>
                ))}
                {parts.length === 0 && <li className="ai-settings-help">No parts yet.</li>}
              </ol>
              <datalist id={`${id}-names`}>{PART_NAMES.map((n) => <option key={n} value={n} />)}</datalist>
            </div>
          )}
          {picture && <p className="ai-settings-help">Long parts, and parts named like an arm, a leg, a tail or hair, also bend in the middle. A plain background is removed.</p>}
          {error && <p className="share-notice" role="alert" data-bad>{error}</p>}
          <div className="draw-row end">
            <button type="button" className="ai-settings-primary" disabled={busy || parts.length === 0} onClick={() => void create()}>{busy ? 'Working…' : 'Create character'}</button>
          </div>
        </div>
      </div>
    </div>
  );
}
