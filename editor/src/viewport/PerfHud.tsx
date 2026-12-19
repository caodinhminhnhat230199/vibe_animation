import type { Command } from '@vbie/web/render';
import { useEffect, useMemo, useState } from 'react';
import type { EditorCore } from '../core/editor-core';
import type { PerfReport, ValidationReport } from '../core/types';

export type BudgetLevel = 'ok' | 'warn' | 'danger';

export interface FpsSource {
  subscribe(listener: FrameListener): () => void;
}

interface FrameCounts { draws: number; layers: number; warnings: string[] }
type FrameListener = (fps: number | null, counts: FrameCounts | null) => void;

/** Counts and warns like the core `perfReport` (`inspect_draw_list`); a test keeps the two equal. */
export function countFrame(commands: readonly Command[]): FrameCounts {
  let draws = 0;
  let masks = 0;
  let layers = 0;
  let depth = 0;
  let maxDepth = 0;
  for (const { op } of commands) {
    switch (op) {
      case 'fill': case 'stroke': case 'image': draws++; break;
      case 'maskBegin': masks++; break;
      case 'layerBegin': case 'effectBegin': case 'effectStackBegin':
        layers++;
        maxDepth = Math.max(maxDepth, ++depth);
        break;
      case 'layerEnd': depth = Math.max(0, depth - 1); break;
    }
  }
  const warnings = [
    draws > 100 && 'drawCalls > 100',
    layers > 4 && 'saveLayers > 4',
    maxDepth > 8 && 'maxLayerDepth > 8',
    masks > 4 && 'masks > 4',
  ].filter((w): w is string => w !== false);
  return { draws, layers: layers + masks, warnings };
}

/** Rolling 1-second frame-rate meter emitting at most once per 250ms. */
export class FpsMeter implements FpsSource {
  private samples: number[] = [];
  private listeners = new Set<FrameListener>();
  private lastEmit = -Infinity;
  private current: number | null = null;
  private lastCommands: readonly Command[] | null = null;
  private counts: FrameCounts | null = null;

  get fps(): number | null {
    return this.current;
  }

  record(nowMs: number, commands?: readonly Command[]): void {
    if (!Number.isFinite(nowMs)) return;
    let countsChanged = false;
    if (commands && commands !== this.lastCommands) {
      const counts = countFrame(commands);
      countsChanged = counts.draws !== this.counts?.draws || counts.layers !== this.counts?.layers
        || counts.warnings.join() !== this.counts?.warnings.join();
      if (countsChanged) this.counts = counts;
      this.lastCommands = commands;
    }
    this.samples.push(nowMs);
    const cutoff = nowMs - 1000;
    while (this.samples.length > 0 && this.samples[0] < cutoff) {
      this.samples.shift();
    }
    if (nowMs - this.lastEmit < 250 && this.samples.length > 2) {
      if (countsChanged) this.emit();
      return;
    }
    this.lastEmit = nowMs;
    const count = this.samples.length;
    if (count < 2) {
      this.current = null;
    } else {
      const span = nowMs - this.samples[0];
      this.current = span > 0 ? Math.round(((count - 1) * 1000) / span) : null;
    }
    this.emit();
  }

  private emit(): void {
    for (const fn of this.listeners) fn(this.current, this.counts);
  }

  reset(): void {
    this.samples = [];
    this.lastEmit = -Infinity;
    this.current = null;
    this.lastCommands = null;
    this.counts = null;
    this.emit();
  }

  subscribe(listener: FrameListener): () => void {
    this.listeners.add(listener);
    listener(this.current, this.counts);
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
  const [frameCounts, setFrameCounts] = useState<FrameCounts | null>(null);
  const [sizeInfo, setSizeInfo] = useState<{ bytes: number; gzipped: boolean } | null>(null);

  useEffect(() => {
    if (!visible || !frameSource) {
      setFps(null);
      setFrameCounts(null);
      return;
    }
    return frameSource.subscribe((nextFps, counts) => {
      setFps(nextFps);
      setFrameCounts(counts);
    });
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
  const draws = frameCounts?.draws ?? perf?.drawCalls;
  const layers = frameCounts?.layers ?? (perf ? perf.saveLayers + perf.masks : undefined);
  const warnings = [
    ...(frameCounts?.warnings ?? perf?.warnings ?? []),
    ...(val?.issues ?? []),
  ];

  return (
    <div className="perf-hud" role="region" aria-label="Performance HUD">
      <div className="perf-hud-grid">
        <div className="perf-hud-cell" data-level={fpsLevel(fps)}>
          <span className="perf-hud-label">FPS</span>
          <span className="perf-hud-value">{fps === null ? '—' : fps}</span>
        </div>
        <div className="perf-hud-cell" data-level={budgetLevel(draws ?? 0, 60, 100)}>
          <span className="perf-hud-label">Draws</span>
          <span className="perf-hud-value">{draws ?? '—'}</span>
        </div>
        <div className="perf-hud-cell" data-level={budgetLevel(layers ?? 0, 2, 4)}>
          <span className="perf-hud-label">Layers</span>
          <span className="perf-hud-value">{layers ?? '—'}</span>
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
