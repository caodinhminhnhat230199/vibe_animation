import './agent-settings.css';
import { useEffect, useId, useRef, useState } from 'react';
import type { EditorCore } from '../core/editor-core';
import { ClipPlayer, type ClipSource } from '../export/clip';
import { hasStates, passSeconds, turnSeconds } from '../export/tour';
import { canEncodeMp4, GIF_FPS, renderVideo } from '../export/video';
import { previewLink, webPage } from '../export/web-page';
import { browserEnv, displayName, isAbort } from '../io/files';
import { useDialog } from './use-dialog';

type Format = 'mp4' | 'gif' | 'html' | 'link';
const FORMATS: [Format, string][] = [['mp4', 'MP4 video'], ['gif', 'GIF'], ['html', 'Web page file'], ['link', 'Link']];
const HELP: Record<Format, string> = {
  mp4: 'Plays everywhere: chats, slides, social apps. Nobody can tap it.',
  gif: 'Loops by itself in chats and documents. Up to 256 colours a frame.',
  html: 'Plays in a browser on a computer, offline too. Taps and hovers work. Chat previews and many phones only show a picture: send a video or GIF there.',
  link: 'Opens this animation in a browser. The document travels inside the link; nothing is uploaded.',
};
const SIZES = { mp4: [720, 1080, 1920], gif: [320, 480, 720] };
const MAX_SECONDS = { mp4: 60, gif: 20 };

/** A player finds an artboard or state machine by name and takes the first match, so the name must lead to this one. */
function ownName(list: readonly { name: string }[], index: number, what: string): string {
  const name = list[index]?.name;
  if (!name || list.findIndex((item) => item.name === name) !== index) {
    throw new Error(`Give this ${what} a name that no other one has, then share it again.`);
  }
  return name;
}

const isLocal = () => ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname);

/** Makes a video, a GIF, a web page file or a link of the open artboard. Mounted only while open. */
export function ShareDialog({ core, fileName, onClose }: { core: EditorCore; fileName: string; onClose: () => void }) {
  const id = useId();
  const animations = core.animations();
  const machines = core.stateMachines();
  const [format, setFormat] = useState<Format>(canEncodeMp4() ? 'mp4' : 'gif');
  const [chosen, setChosen] = useState('');
  const [sizes, setSizes] = useState({ mp4: 1080, gif: 480 });
  const [fps, setFps] = useState(60);
  const [sound, setSound] = useState<File | null>(null);
  const [typedSeconds, setTypedSeconds] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [notice, setNotice] = useState<{ text: string; bad?: boolean } | null>(null);
  const [link, setLink] = useState('');
  const running = useRef<AbortController | null>(null);
  const soundInput = useRef<HTMLInputElement>(null);

  const video = format === 'mp4' || format === 'gif';
  const single = animations.map((a, i): [string, string] => [`animation:${i}`, a.name]);
  // The first one is what a new export plays: in a video nobody can tap, so it shows everything there is. A page or a
  // link picks a state machine by name, or else plays the first animation.
  const plays: [string, string][] = video ? [
    ...machines.flatMap((m, i): [string, string][] => (hasStates(m) ? [[`states:${i}`, `${m.name} (every state)`]] : [])),
    ...(animations.length > 1 ? [['animations:0', 'All animations, one after another'] as [string, string]] : []),
    ...single,
    ...machines.map((m, i): [string, string] => [`machine:${i}`, `${m.name} (as it starts, no taps)`]),
  ] : [
    ...machines.map((m, i): [string, string] => [`machine:${i}`, `${m.name} (state machine)`]),
    ...single.slice(0, 1),
  ];
  const source = plays.some(([key]) => key === chosen) ? chosen : plays[0]?.[0] ?? 'animation:0';
  const [kind, index] = source.split(':') as [ClipSource['kind'], string];
  const limit = video ? MAX_SECONDS[format] : 0;
  const whole = kind === 'animations' ? Math.round(animations.reduce((sum, a) => sum + turnSeconds(a), 0) * 100) / 100
    : passSeconds(kind === 'animation' ? animations[Number(index)] : undefined);
  const natural = Math.min(limit, whole);
  const seconds = typedSeconds === null ? natural : Number(typedSeconds);
  const tour = video && kind === 'states'; // its length is known once it has run
  const badSeconds = video && !tour && !(seconds >= 0.1 && seconds <= limit);
  const busy = progress !== null;

  const close = () => {
    running.current?.abort();
    onClose();
  };
  const dialog = useDialog(close);
  useEffect(() => () => running.current?.abort(), []);

  const run = async () => {
    const abort = new AbortController();
    running.current = abort;
    setNotice(null);
    setLink('');
    setProgress(0);
    const title = displayName(fileName);
    try {
      const bytes = core.exportBinary();
      const board = Math.max(0, core.artboards().findIndex((a) => a.active));
      if (video) {
        const clip = await ClipPlayer.open(bytes, board, { kind, index: Number(index) });
        try {
          const measured = tour ? await clip.measure(format === 'gif' ? GIF_FPS : fps, limit, abort.signal) : undefined;
          const blob = await renderVideo(clip, { format, longSide: sizes[format], seconds: measured?.seconds ?? seconds, fps, sound: sound ?? undefined, signal: abort.signal, onProgress: setProgress });
          browserEnv.download(blob, `${title}.${format}`);
          const missed = measured?.missed.length ? ` Not shown in full, out of reach or past ${limit} s: ${measured.missed.join(', ')}.` : '';
          setNotice({ text: `Downloaded ${title}.${format} (${(blob.size / 1e6).toFixed(1)} MB).${missed}` });
        } finally {
          clip.close();
        }
        return;
      }
      const payload = {
        bytes, title, artboard: board > 0 ? ownName(core.artboards(), board, 'artboard') : undefined,
        machine: kind === 'machine' ? ownName(machines, Number(index), 'state machine') : undefined,
      };
      if (format === 'html') {
        const clip = await ClipPlayer.open(bytes, board, { kind, index: Number(index) });
        let still: string;
        try {
          still = await clip.still(720);
        } finally {
          clip.close();
        }
        const blob = await webPage(payload, still);
        abort.signal.throwIfAborted();
        browserEnv.download(blob, `${title}.html`);
        setNotice({ text: `Downloaded ${title}.html (${(blob.size / 1e6).toFixed(1)} MB).` });
      } else {
        const url = await previewLink(payload, location.href);
        abort.signal.throwIfAborted();
        setLink(url);
      }
    } catch (e) {
      if (!isAbort(e)) setNotice({ text: e instanceof Error ? e.message : String(e), bad: true });
    } finally {
      if (running.current === abort) running.current = null;
      setProgress(null);
    }
  };
  const copy = () => navigator.clipboard.writeText(link).then(
    () => setNotice({ text: 'Link copied.' }),
    () => setNotice({ text: 'The browser blocked the clipboard. Select the link and copy it.', bad: true }),
  );

  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget && !busy) close(); }}>
      <div ref={dialog} className="ai-settings-dialog share-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <h2 id={`${id}-title`}>Share animation</h2>
          <button type="button" className="ai-settings-close" aria-label="Close" onClick={close}>×</button>
        </div>
        <div className="ai-settings-body">
          <fieldset className="share-formats" disabled={busy}>
            <legend>Format</legend>
            {FORMATS.map(([value, label]) => (
              <label key={value}>
                <input
                  type="radio" name={`${id}-format`} checked={format === value} autoFocus={format === value}
                  disabled={value === 'mp4' && !canEncodeMp4()}
                  onChange={() => { setFormat(value); setSound(null); setNotice(null); setLink(''); setTypedSeconds(null); }}
                />
                <span>{label}</span>
              </label>
            ))}
          </fieldset>
          <p className="ai-settings-help">{HELP[format]}</p>
          {plays.length === 0 && <p className="ai-settings-banner">This artboard has no animation yet, so the result will not move.</p>}
          <div className="share-fields">
            {plays.length > 0 && (
              <div className="ai-settings-field">
                <label htmlFor={`${id}-source`}>Plays</label>
                <select id={`${id}-source`} value={source} disabled={busy}
                  onChange={(e) => { setChosen(e.target.value); setTypedSeconds(null); setLink(''); }}>
                  {plays.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
                </select>
              </div>
            )}
            {video && (
              <>
                <div className="ai-settings-field">
                  <label htmlFor={`${id}-size`}>Longer side</label>
                  <select id={`${id}-size`} value={sizes[format]} disabled={busy}
                    onChange={(e) => setSizes({ ...sizes, [format]: Number(e.target.value) })}>
                    {SIZES[format].map((v) => <option key={v} value={v}>{v} px</option>)}
                  </select>
                </div>
                {!tour && <div className="ai-settings-field">
                  <label htmlFor={`${id}-seconds`}>Seconds (up to {limit})</label>
                  <input id={`${id}-seconds`} type="number" min={0.1} max={limit} step="any" disabled={busy}
                    aria-invalid={badSeconds} value={typedSeconds ?? natural} onChange={(e) => setTypedSeconds(e.target.value)} />
                </div>}
              </>
            )}
            {format === 'mp4' && (
              <>
                <div className="ai-settings-field">
                  <label htmlFor={`${id}-fps`}>Frames a second</label>
                  <select id={`${id}-fps`} value={fps} disabled={busy} onChange={(e) => setFps(Number(e.target.value))}>
                    <option value={60}>60</option>
                    <option value={30}>30</option>
                  </select>
                </div>
                <div className="ai-settings-field share-sound">
                  <label htmlFor={`${id}-sound`}>Sound (optional, from the start; cut where the video ends)</label>
                  <div className="ai-settings-input-row">
                    <input ref={soundInput} id={`${id}-sound`} type="file" accept="audio/*" disabled={busy}
                      onChange={(e) => { setSound(e.target.files?.[0] ?? null); setNotice(null); }} />
                    {sound && (
                      <button type="button" disabled={busy}
                        onClick={() => { setSound(null); if (soundInput.current) soundInput.current.value = ''; }}>
                        Remove sound
                      </button>
                    )}
                  </div>
                </div>
              </>
            )}
          </div>
          {tour && <p className="ai-settings-help">Sets the inputs by itself so every state plays once, up to {limit} seconds.</p>}
          {video && !tour && whole > limit && (
            <p className="ai-settings-banner">All of it takes {whole} seconds. This format stops at {limit}.</p>
          )}
          {format === 'link' && isLocal() && (
            <p className="ai-settings-banner">
              This editor runs on your computer, so its links open only on this computer. Send other people a video, a GIF or a web page file.
            </p>
          )}
          {link && (
            <div className="ai-settings-field">
              <label htmlFor={`${id}-link`}>Link</label>
              <div className="ai-settings-input-row">
                <input id={`${id}-link`} type="text" readOnly value={link} onFocus={(e) => e.currentTarget.select()} />
                <button type="button" onClick={() => void copy()}>Copy link</button>
              </div>
            </div>
          )}
          {busy && video && <progress aria-label="Export progress" max={1} value={progress} />}
          <p className="share-notice" role="status" data-bad={notice?.bad || undefined}>{notice?.text ?? ''}</p>
        </div>
        <div className="ai-settings-foot">
          <span />
          <div className="ai-settings-actions">
            {busy
              ? <button key="cancel" type="button" onClick={() => running.current?.abort()}>Cancel</button>
              : <button key="export" type="button" className="ai-settings-primary" disabled={badSeconds} onClick={() => void run()}>
                {format === 'link' ? 'Create link' : 'Export'}
              </button>}
          </div>
        </div>
      </div>
    </div>
  );
}
