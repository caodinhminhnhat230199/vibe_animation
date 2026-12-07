import { useEffect, useState } from 'react';

interface Stats {
  avg: number;
  min: number;
  frameMs: number;
}

/** Samples requestAnimationFrame deltas and reports stats once per second. */
export function FpsMeter() {
  const [stats, setStats] = useState<Stats>({ avg: 0, min: 0, frameMs: 0 });

  useEffect(() => {
    let handle = 0;
    let last = performance.now();
    let windowStart = last;
    let deltas: number[] = [];
    const frame = (t: number) => {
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
    handle = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(handle);
  }, []);

  return (
    <div style={{ fontFamily: 'monospace', fontSize: 16 }}>
      avg {stats.avg.toFixed(1)} fps | min {stats.min.toFixed(1)} fps | frame {stats.frameMs.toFixed(2)} ms
    </div>
  );
}
