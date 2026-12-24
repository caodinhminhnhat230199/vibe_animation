import './agent-settings.css';
import './template-dialog.css';
import { useEffect, useId, useRef, useState } from 'react';
import { ClipPlayer } from '../export/clip';
import { loadTemplate, TEMPLATES, type Template } from '../templates';

const WIDTH = 176;
const HEIGHT = 132;

/** Plays a template like a viewer would: `playTo` runs the clip up to a time, making the listed taps on the way. */
async function openPreview(template: Template) {
  const bytes = await loadTemplate(template.id);
  const clip = await ClipPlayer.open(bytes, 0);
  let now = 0;
  return {
    clip,
    playTo(time: number) {
      while (now < time) {
        const step = Math.min(1 / 60, time - now);
        for (const [at, x, y] of template.taps ?? []) if (at >= now && at < now + step) clip.tap(x, y);
        clip.advance(step);
        now += step;
      }
    },
  };
}

/** A still picture that plays while hovered or focused. */
function TemplateCard({ template, onPick }: { template: Template; onPick: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [playing, setPlaying] = useState(false);
  const [broken, setBroken] = useState(false);
  useEffect(() => {
    const ctx = canvas.current?.getContext('2d');
    if (!ctx) return;
    let stopped = false;
    const run = async () => {
      do {
        const { clip, playTo } = await openPreview(template);
        try {
          const scale = Math.min(WIDTH / clip.width, HEIGHT / clip.height);
          const [w, h] = [Math.round(clip.width * scale), Math.round(clip.height * scale)];
          const draw = () => clip.draw(ctx, w * 2, h * 2);
          if (stopped) return;
          if (!playing) {
            Object.assign(ctx.canvas, { width: w * 2, height: h * 2 });
            Object.assign(ctx.canvas.style, { width: `${w}px`, height: `${h}px` });
            playTo(template.poster);
            await draw();
            return;
          }
          const start = performance.now();
          for (let now = start; !stopped && now - start < template.seconds * 1000;) {
            playTo((now - start) / 1000);
            await draw();
            now = await new Promise<number>(requestAnimationFrame);
          }
        } finally {
          clip.close();
        }
      } while (!stopped);
    };
    run().catch((e: unknown) => {
      console.error(e);
      if (!stopped) setBroken(true);
    });
    return () => { stopped = true; };
  }, [template, playing]);
  return (
    <button
      type="button" className="template-card" onClick={onPick}
      onPointerEnter={() => setPlaying(true)} onPointerLeave={() => setPlaying(false)}
      onFocus={() => setPlaying(true)} onBlur={() => setPlaying(false)}
    >
      <span className="template-stage">
        {broken ? <span>No preview</span> : <canvas ref={canvas} width={0} height={0} aria-hidden="true" />}
      </span>
      <strong>{template.title}</strong>
      <span className="template-about">{template.about}</span>
    </button>
  );
}

const GROUPS = [...new Set(TEMPLATES.map((t) => t.group))];

/** Picks a document to start from. `onPick` opens it; a rejection is shown here. */
export function TemplateDialog({ onPick, onClose }: { onPick: (template: Template) => Promise<void>; onClose: () => void }) {
  const id = useId();
  const [error, setError] = useState('');
  const close = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    close.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      e.stopPropagation(); // the editor behind keeps its shortcuts to itself
      if (e.key !== 'Escape') return;
      e.preventDefault();
      onCloseRef.current();
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      opener?.focus();
    };
  }, []);
  const pick = (template: Template) => {
    setError('');
    onPick(template).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  };
  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="ai-settings-dialog template-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <div>
            <h2 id={`${id}-title`}>Start from a template</h2>
            <p className="ai-settings-sub">Everything in it can be edited. The AI Agent can change the colours, the words or the motion for you.</p>
          </div>
          <button type="button" className="ai-settings-close" aria-label="Close" ref={close} onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          {error && <p className="ai-settings-banner" role="alert">{error}</p>}
          {GROUPS.map((group) => (
            <section key={group} aria-label={group}>
              <h3 className="template-group">{group}</h3>
              <div className="template-grid">
                {TEMPLATES.filter((t) => t.group === group).map((t) => <TemplateCard key={t.id} template={t} onPick={() => pick(t)} />)}
              </div>
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}
