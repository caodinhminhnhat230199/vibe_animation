import { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { AgentReference, ReferenceFrame } from '../core/agent-reference';

/** The sharpest copy of a frame: its lossless PNG when it has one, else the model's JPEG. */
function frameUrl(frame: ReferenceFrame): { url: string; revoke?: () => void } {
  if (frame.source && frame.source[0] === 0x89 && frame.source[1] === 0x50) {
    const url = URL.createObjectURL(new Blob([frame.source as Uint8Array<ArrayBuffer>], { type: 'image/png' }));
    return { url, revoke: () => URL.revokeObjectURL(url) };
  }
  return { url: frame.image };
}

/**
 * A full-size view of an attached reference: one image, or a video's frames with Previous and Next (also the arrow
 * keys). Escape, the close button or a click outside the image closes it.
 */
export function ReferenceViewer({ reference, onClose }: { reference: AgentReference; onClose: () => void }) {
  const [index, setIndex] = useState(0);
  const count = reference.frames.length;
  const frame = reference.frames[Math.min(index, count - 1)];
  const shown = useMemo(() => (frame ? frameUrl(frame) : undefined), [frame]);
  useEffect(() => () => shown?.revoke?.(), [shown]);
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    close.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
      else if (event.key === 'ArrowRight') setIndex((value) => Math.min(count - 1, value + 1));
      else if (event.key === 'ArrowLeft') setIndex((value) => Math.max(0, value - 1));
      else return;
      event.preventDefault();
      event.stopPropagation();
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      opener?.focus();
    };
  }, [count, onClose]);
  if (!frame || !shown) return null;
  const caption = frame.time !== undefined ? `${reference.name} · ${frame.time.toFixed(2)} s` : reference.name;
  // On the body: the inspector's panes would otherwise stack it beneath the canvas.
  return createPortal(
    <div className="agent-viewer" role="dialog" aria-modal="true" aria-label={`Reference ${reference.name}`}
      onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <figure>
        <img src={shown.url} alt={caption} />
        <figcaption>
          <span title={caption}>{caption}</span>
          {count > 1 && <span className="agent-viewer-nav">
            <button type="button" aria-label="Previous frame" disabled={index === 0} onClick={() => setIndex(index - 1)}>‹</button>
            {index + 1}/{count}
            <button type="button" aria-label="Next frame" disabled={index >= count - 1} onClick={() => setIndex(index + 1)}>›</button>
          </span>}
          <button ref={close} type="button" aria-label="Close preview" onClick={onClose}>×</button>
        </figcaption>
      </figure>
    </div>,
    document.body,
  );
}
