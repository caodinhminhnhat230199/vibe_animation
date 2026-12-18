import { useEffect, useMemo, useState } from 'react';
import type { EditorCore } from '../core/editor-core';
import type { PerfReport, ValidationReport } from '../core/types';

export type BudgetLevel = 'ok' | 'warn' | 'danger';

export interface FpsSource {
  subscribe(listener: (fps: number | null) => void): () => void;
}

/** Rolling 1-second frame-rate meter emitting at most once per 250ms. */
export class FpsMeter implements FpsSource {
  private samples: number[] = [];
  private listeners = new Set<(fps: number | null) => void>();
  private lastEmit = -Infinity;
  private current: number | null = null;

  get fps(): number | null {
    return this.current;
  }

  record(nowMs: number): void {
    if (!Number.isFinite(nowMs)) return;
    this.samples.push(nowMs);
    const cutoff = nowMs - 1000;
    while (this.samples.length > 0 && this.samples[0] < cutoff) {
      this.samples.shift();
    }
    if (nowMs - this.lastEmit < 250 && this.samples.length > 2) return;
    this.lastEmit = nowMs;
    const count = this.samples.length;
    if (count < 2) {
      this.current = null;
    } else {
      const span = nowMs - this.samples[0];
      this.current = span > 0 ? Math.round(((count - 1) * 1000) / span) : null;
    }
    for (const fn of this.listeners) fn(this.current);
  }

  reset(): void {
    this.samples = [];
    this.lastEmit = -Infinity;
    this.current = null;
    for (const fn of this.listeners) fn(null);
  }

  subscribe(listener: (fps: number | null) => void): () => void {
    this.listeners.add(listener);
    listener(this.current);
    return () => {
      this.listeners.delete(listener);
    };
  }
}

export function budgetLevel(value: number, warnAt: number, dangerAt: number): BudgetLevel {
  if (value > dangerAt) return 'danger';
  if (value > warnAt) return 'warn';
  return 'ok';
}

export function fpsLevel(fps: number | null): BudgetLevel {
  if (fps === null) return 'ok';
  if (fps < 30) return 'danger';
  if (fps < 55) return 'warn';
  return 'ok';
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

/** Estimates `.vbie` gzip byte size using `CompressionStream('gzip')` when available. */
export async function estimateGzipBytes(bytes: Uint8Array): Promise<{ bytes: number; gzipped: boolean }> {
  const Ctor = (globalThis as { CompressionStream?: typeof CompressionStream }).CompressionStream;
  if (typeof Ctor !== 'function') {
    return { bytes: bytes.byteLength, gzipped: false };
  }
  try {
    const stream = new Blob([bytes as BlobPart]).stream().pipeThrough(new Ctor('gzip'));
    const reader = stream.getReader();
    let total = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
    }
    return { bytes: total, gzipped: true };
  } catch {
    return { bytes: bytes.byteLength, gzipped: false };
  }
}

export function PerfHud({
  core,
  docRevision,
  visible,
  frameSource,
}: {
  core: Pick<EditorCore, 'perfReport' | 'validate' | 'exportBinary'>;
  docRevision: number;
  visible: boolean;
  frameSource?: FpsSource;
}) {
  const [fps, setFps] = useState<number | null>(null);
  const [sizeInfo, setSizeInfo] = useState<{ bytes: number; gzipped: boolean } | null>(null);

  useEffect(() => {
    if (!visible || !frameSource) {
      setFps(null);
      return;
    }
    return frameSource.subscribe(setFps);
  }, [visible, frameSource]);

  const metrics = useMemo<{ perf: PerfReport | null; val: ValidationReport | null }>(() => {
    if (!visible) return { perf: null, val: null };
    let perf: PerfReport | null = null;
    let val: ValidationReport | null = null;
    try {
      perf = core.perfReport();
    } catch {
      perf = null;
    }
    try {
      val = core.validate();
    } catch {
      val = null;
    }
    return { perf, val };
  }, [core, docRevision, visible]);

  useEffect(() => {
    if (!visible) {
      setSizeInfo(null);
      return;
    }
    let cancelled = false;
    let bytes: Uint8Array;
    try {
      bytes = core.exportBinary();
    } catch {
      setSizeInfo(null);
      return;
    }
    void estimateGzipBytes(bytes).then((info) => {
      if (!cancelled) setSizeInfo(info);
    });
    return () => {
      cancelled = true;
    };
  }, [core, docRevision, visible]);

  if (!visible) return null;

  const { perf, val } = metrics;
  const layers = perf ? perf.saveLayers + perf.masks : 0;
  const warnings = [
    ...(perf?.warnings ?? []),
    ...(val?.issues ?? []),
  ];

  return (
    <div className="perf-hud" role="region" aria-label="Performance HUD">
      <div className="perf-hud-grid">
        <div className="perf-hud-cell" data-level={fpsLevel(fps)}>
          <span className="perf-hud-label">FPS</span>
          <span className="perf-hud-value">{fps === null ? '—' : fps}</span>
        </div>
        <div className="perf-hud-cell" data-level={perf ? budgetLevel(perf.drawCalls, 60, 100) : 'ok'}>
          <span className="perf-hud-label">Draws</span>
          <span className="perf-hud-value">{perf ? perf.drawCalls : '—'}</span>
        </div>
        <div className="perf-hud-cell" data-level={perf ? budgetLevel(layers, 2, 4) : 'ok'}>
          <span className="perf-hud-label">Layers</span>
          <span className="perf-hud-value">{perf ? layers : '—'}</span>
        </div>
        <div className="perf-hud-cell" data-level={sizeInfo ? budgetLevel(sizeInfo.bytes, 100 * 1024, 500 * 1024) : 'ok'}>
          <span className="perf-hud-label">{sizeInfo ? (sizeInfo.gzipped ? 'Size (gz)' : 'Size (bin)') : 'Size'}</span>
          <span className="perf-hud-value">{sizeInfo ? formatBytes(sizeInfo.bytes) : '—'}</span>
        </div>
        <div className="perf-hud-cell" data-level="ok">
          <span className="perf-hud-label">Runtime</span>
          <span className="perf-hud-value">{val ? `v${val.minRuntime.major}.${val.minRuntime.minor}` : '—'}</span>
        </div>
      </div>
      {warnings.length > 0 && (
        <ul className="perf-hud-warnings" aria-label="Budget warnings">
          {warnings.slice(0, 4).map((w, i) => (
            <li key={`${i}-${w}`}>{w}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
