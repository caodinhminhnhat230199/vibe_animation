import { useEffect, useState } from 'react';

interface Stats {
  avg: number;
  min: number;
  frameMs: number;
}

const WARM_UP_MS = 2000;
const SAMPLE_MS = 10000;

function summarize(deltas: number[]) {
  const mean = deltas.reduce((sum, delta) => sum + delta, 0) / deltas.length;
  const sorted = [...deltas].sort((a, b) => a - b);
  return { avg: 1000 / mean, min: 1000 / sorted[sorted.length - 1], frameMs: mean, p90: sorted[Math.ceil(sorted.length * 0.9) - 1], frames: sorted.length };
}

/** Samples requestAnimationFrame deltas and reports stats once per second. */
export function FpsMeter({ benchmark = false }: { benchmark?: boolean }) {
  const [stats, setStats] = useState<Stats>({ avg: 0, min: 0, frameMs: 0 });
  const [result, setResult] = useState<ReturnType<typeof summarize> | null>(null);

  useEffect(() => {
    let handle = 0;
    let last = performance.now();
    let windowStart = last;
    let deltas: number[] = [];
    let sampleStart = 0;
    const frame = (t: number) => {
      if (benchmark) {
        if (document.hidden) {
          windowStart = t;
          sampleStart = 0;
          deltas = [];
        } else if (t - windowStart >= WARM_UP_MS) {
          if (sampleStart === 0) sampleStart = t;
          else deltas.push(t - last);
          if (t - sampleStart >= SAMPLE_MS && deltas.length > 0) {
            setResult(summarize(deltas));
            return;
          }
        }
        last = t;
        handle = requestAnimationFrame(frame);
        return;
      }
      deltas.push(t - last);
      last = t;
      if (t - windowStart >= 1000 && deltas.length > 0) {
        const mean = deltas.reduce((a, b) => a + b, 0) / deltas.length;
        setStats({ avg: 1000 / mean, min: 1000 / Math.max(...deltas), frameMs: mean });
        deltas = [];
        windowStart = t;
      }
      handle = requestAnimationFrame(frame);
    };
    const resetWindow = () => {
      windowStart = performance.now();
      sampleStart = 0;
      deltas = [];
    };
    if (benchmark) document.addEventListener('visibilitychange', resetWindow);
    handle = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(handle);
      document.removeEventListener('visibilitychange', resetWindow);
    };
  }, [benchmark]);

  if (benchmark) {
    return <output data-benchmark-result={result ? JSON.stringify(result) : undefined}>
      {result ? `${result.avg.toFixed(1)} fps · p90 ${result.p90.toFixed(2)} ms · ${result.frames} intervals` : 'Measuring after warm-up. Keep this page visible.'}
    </output>;
  }

  return (
    <div style={{ fontFamily: 'monospace', fontSize: 16 }}>
      avg {stats.avg.toFixed(1)} fps | min {stats.min.toFixed(1)} fps | frame {stats.frameMs.toFixed(2)} ms
    </div>
  );
}
