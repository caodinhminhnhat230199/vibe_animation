import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { Edit } from '../app/edit';
import { bytesToBase64 } from '../core/default-font';
import type { EditorCore } from '../core/editor-core';
import type { LiveEdit, Phase } from '../core/live';
import type { Command, FontInfo, JsonValue, TextInfo, TextRunInfo } from '../core/types';
import { ColorField } from './ColorField';
import { diamond, Keyed, type Keying } from './KeyToggle';
import { NumberField } from './NumberField';
import { pathOptions } from './constraints';
import { liveChange, Select } from './PaintSection';

export type TextCore = Pick<EditorCore, 'fonts' | 'tree' | 'geometryShapes' | 'apply' | 'begin' | 'commit' | 'rollback'>;

export const MAX_FONT_BYTES = 16 * 1024 * 1024;
const ALIGNS: [string, string][] = [['left', 'Left'], ['center', 'Center'], ['right', 'Right']];
const WRAPS: [string, string][] = [['noWrap', 'No wrap'], ['wrap', 'Wrap']];
const OVERFLOWS: [string, string][] = [['visible', 'Visible'], ['clip', 'Clip']];

const set = (id: number, key: string, value: JsonValue): Command[] => [{ op: 'set', id, key, value }];

function nextRunName(runs: TextRunInfo[]): string {
  const taken = new Set(runs.map((r) => r.name));
  for (let i = 1; ; i++) {
    const name = `run${i}`;
    if (!taken.has(name)) return name;
  }
}

/** Single-line text or multiline textarea field synced to a TextRun prop; Enter on single-line commits, Esc reverts. */
function RunTextControl({ runId, value, label, multiline, onChange, onCommit, onCancel }: {
  runId: number; value: string; label: string; multiline?: boolean;
  onChange?: (v: string) => void; onCommit: (v: string) => void; onCancel?: () => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const start = useRef(value);
  const latched = useRef<{ value: string; onCommit: (v: string) => void; onCancel?: () => void } | null>(null);
  const reverted = useRef(false);
  const finished = useRef(false);
  const cleanupRef = useRef<{ open: boolean; onCancel?: () => void }>({ open: false, onCancel });
  cleanupRef.current = { open: draft !== null, onCancel };
  if (draft === null) start.current = value;

  useEffect(() => {
    setDraft(null);
    latched.current = null;
    finished.current = false;
    reverted.current = false;
    return () => {
      if (cleanupRef.current.open) {
        cleanupRef.current.open = false;
        cleanupRef.current.onCancel?.();
      }
    };
  }, [runId]);

  const finish = (v: string) => {
    if (reverted.current || finished.current) {
      reverted.current = false;
      return;
    }
    finished.current = true;
    const target = latched.current ?? { value: start.current, onCommit, onCancel };
    latched.current = null;
    setDraft(null);
    if (v !== target.value) target.onCommit(v);
    else target.onCancel?.();
  };
  const onFocus = () => {
    reverted.current = false;
    finished.current = false;
    start.current = value;
    latched.current = { value, onCommit, onCancel };
    setDraft(value);
  };
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    if (!multiline && e.key === 'Enter') {
      e.preventDefault();
      finish(e.currentTarget.value);
      e.currentTarget.blur();
    } else if (e.key === 'Escape') {
      reverted.current = true;
      finished.current = true;
      const target = latched.current ?? { onCancel };
      latched.current = null;
      setDraft(null);
      target.onCancel?.();
      e.currentTarget.blur();
    }
  };
  const shown = draft ?? value;
  return multiline ? (
    <textarea
      aria-label={label}
      rows={3}
      value={shown}
      onFocus={onFocus}
      onChange={(e) => {
        reverted.current = false;
        finished.current = false;
        const v = e.currentTarget.value;
        setDraft(v);
        onChange?.(v);
      }}
      onBlur={(e) => finish(e.currentTarget.value)}
      onKeyDown={onKeyDown}
    />
  ) : (
    <input
      aria-label={label}
      value={shown}
      onFocus={onFocus}
      onChange={(e) => {
        reverted.current = false;
        finished.current = false;
        setDraft(e.currentTarget.value);
      }}
      onBlur={(e) => finish(e.currentTarget.value)}
      onKeyDown={onKeyDown}
    />
  );
}

function RunCard({ run, index, total, fonts, core, edit, change, cancel, k, onError, onClearError }: {
  run: TextRunInfo; index: number; total: number; fonts: FontInfo[]; core: TextCore; edit: Edit;
  change: (build: () => Command[], phase: Phase) => void; cancel(): void; k: Keying | null;
  onError: (msg: string) => void; onClearError: () => void;
}) {
  const fileRef = useRef<HTMLInputElement>(null);
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const fontOptions: [string, string][] = fonts.map((f) => [String(f.id), f.name || `Font ${f.id}`]);

  const onImportFont = async (file: File | undefined) => {
    if (!file) return;
    onClearError();
    if (file.size > MAX_FONT_BYTES) return onError('Font file exceeds 16 MB limit');
    let failed: string | null = null;
    try {
      const buf = await file.arrayBuffer();
      const bytes = bytesToBase64(new Uint8Array(buf));
      const name = file.name.replace(/\.(ttf|otf)$/i, '') || 'Font';
      edit(() => {
        core.begin();
        try {
          const [fontId] = core.apply([{ op: 'addFont', name, bytes }]);
          core.apply([{ op: 'set', id: run.id, key: 'fontId', value: fontId }]);
          core.commit();
        } catch (err) {
          core.rollback();
          failed = err instanceof Error ? err.message : String(err);
          throw err;
        }
      });
    } catch (err) {
      failed ??= err instanceof Error ? err.message : String(err);
    }
    if (failed !== null) onError(failed);
  };

  return (
    <div role="group" aria-label={`Run ${index + 1}`} className="text-run">
      <div className="text-run-head">
        <RunTextControl
          runId={run.id} value={run.name} label="Run name"
          onCommit={(v) => commit(set(run.id, 'name', v))}
        />
        <button
          type="button" aria-label="Remove run" className="remove" disabled={total <= 1}
          onClick={() => commit([{ op: 'delete', id: run.id }])}
        >
          −
        </button>
      </div>
      <RunTextControl
        runId={run.id} value={run.text} label="Run text" multiline
        onChange={(v) => change(() => set(run.id, 'text', v), 'preview')}
        onCommit={(v) => commit(set(run.id, 'text', v))}
        onCancel={cancel}
      />
      <div className="text-font-row">
        <Select
          label="Font" empty="No font" value={run.fontId === null ? '' : String(run.fontId)}
          options={fontOptions} pick={(v) => commit(set(run.id, 'fontId', Number(v)))}
        />
        <button type="button" onClick={() => fileRef.current?.click()}>+ Font</button>
        <input
          ref={fileRef} type="file" accept=".ttf,.otf" aria-label="Import font" hidden
          onChange={(e) => {
            const f = e.currentTarget.files?.[0];
            e.currentTarget.value = '';
            void onImportFont(f);
          }}
        />
      </div>
      <Keyed toggle={diamond(k, [run.id], 'fontSize', 'Font size')}>
        <NumberField
          label="Size" value={run.fontSize} min={1} onCancel={cancel}
          onChange={(v, phase) => change(() => set(run.id, 'fontSize', v), phase)}
        />
      </Keyed>
      <Keyed toggle={diamond(k, [run.id], 'color', 'Color')}>
        <ColorField color={run.color} onCancel={cancel} onChange={(argb, phase) => change(() => set(run.id, 'color', argb), phase)} />
      </Keyed>
    </div>
  );
}

/** Text layout properties (align, wrap, overflow, lineHeight, letterSpacing) and styled runs of one Text node. */
export function TextSection({ live, edit, core, info, keying: k = null, onError }: {
  live: LiveEdit; edit: Edit; core: TextCore; info: TextInfo; keying?: Keying | null; onError?: (e: unknown) => void;
}) {
  const [fontError, setFontError] = useState('');
  useEffect(() => { setFontError(''); }, [info.id]);
  const change = liveChange(edit, live);
  const cancel = () => live.cancel();
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const fonts = core.fonts();
  const report = (msg: string) => {
    setFontError(msg);
    onError?.(new Error(msg));
  };

  const addRun = () => {
    const last = info.runs.at(-1);
    const fontId = last?.fontId ?? fonts[0]?.id ?? null;
    commit([{
      op: 'create',
      object: {
        type: 'TextRun',
        parentId: info.id,
        props: {
          name: nextRunName(info.runs),
          text: 'Text',
          ...(fontId !== null ? { fontId } : {}),
          fontSize: last?.fontSize ?? 24,
          color: last?.color ?? '#FF111827',
        },
      },
    }]);
  };

  return (
    <div className="paint text-section">
      <header>
        Text
        <button type="button" aria-label="Add run" onClick={addRun}>+ Run</button>
      </header>
      <div className="text-layout">
        <label className="field">
          <span>Align</span>
          <Select label="Align" value={info.align} options={ALIGNS} pick={(v) => commit(set(info.id, 'align', v))} />
        </label>
        <label className="field">
          <span>Wrap</span>
          <Select label="Wrap" value={info.wrap} options={WRAPS} pick={(v) => commit(set(info.id, 'wrap', v))} />
        </label>
        <label className="field">
          <span>Overflow</span>
          <Select label="Overflow" value={info.overflow} options={OVERFLOWS} pick={(v) => commit(set(info.id, 'overflow', v))} />
        </label>
        <Keyed toggle={diamond(k, [info.id], 'lineHeight', 'Line height')}>
          <NumberField
            label="Line height" value={info.lineHeight} min={0.1} step={0.1} onCancel={cancel}
            onChange={(v, phase) => change(() => set(info.id, 'lineHeight', v), phase)}
          />
        </Keyed>
        <Keyed toggle={diamond(k, [info.id], 'letterSpacing', 'Letter spacing')}>
          <NumberField
            label="Letter spacing" value={info.letterSpacing} step={0.5} onCancel={cancel}
            onChange={(v, phase) => change(() => set(info.id, 'letterSpacing', v), phase)}
          />
        </Keyed>
        <label className="field">
          <span>On path</span>
          <Select
            label="On path" value={String(info.textPathId ?? 0)}
            options={[['0', 'None'], ...pathOptions(core, info.id).map((o): [string, string] => [String(o.id), o.label])]}
            pick={(v) => commit(v === '0' ? [{ op: 'unset', id: info.id, key: 'textPathId' }] : set(info.id, 'textPathId', Number(v)))}
          />
        </label>
        {info.textPathId !== null && (
          <>
            <Keyed toggle={diamond(k, [info.id], 'textPathOffset', 'Path offset')}>
              <NumberField
                label="Path offset" value={info.textPathOffset} step={0.05} onCancel={cancel}
                onChange={(v, phase) => change(() => set(info.id, 'textPathOffset', v), phase)}
              />
            </Keyed>
            <p className="text-hint">Move or reshape the shape to move the text. Offset 1 is once along the path.</p>
          </>
        )}
      </div>
      {fontError && <div className="text-error" role="alert">{fontError}</div>}
      {info.runs.map((r, i) => (
        <RunCard
          key={r.id} run={r} index={i} total={info.runs.length} fonts={fonts}
          core={core} edit={edit} change={change} cancel={cancel} k={k}
          onError={report} onClearError={() => setFontError('')}
        />
      ))}
    </div>
  );
}
