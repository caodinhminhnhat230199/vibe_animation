import { useState } from 'react';
import { VbiePlayer } from '@vbie/react';
import { FpsMeter } from './FpsMeter';

const COUNTS = [1, 10, 50] as const;

export function App() {
  const [count, setCount] = useState<number>(1);
  return (
    <div style={{ fontFamily: 'system-ui, sans-serif', padding: 16 }}>
      <FpsMeter />
      <p>
        Players:{' '}
        {COUNTS.map((n) => (
          <button key={n} onClick={() => setCount(n)} disabled={n === count} style={{ marginRight: 8 }}>
            {n}
          </button>
        ))}
      </p>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(120px, 1fr))', gap: 8 }}>
        {Array.from({ length: count }, (_, i) => (
          <VbiePlayer key={i} src="/bounce.vbie.json" style={{ width: '100%', aspectRatio: '1', background: '#f1f3f5' }} />
        ))}
      </div>
    </div>
  );
}
