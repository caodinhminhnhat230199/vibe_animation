import type { ReactElement } from 'react';
import type { AlignOp } from './align';

const S = { width: 13, height: 13, viewBox: '0 0 14 14', fill: 'none', stroke: 'currentColor', strokeWidth: 1.3, 'aria-hidden': true as const };

const BUTTONS: { op: AlignOp; label: string; minCount: number; icon: ReactElement }[] = [
  { op: 'left', label: 'Align left', minCount: 1, icon: <svg {...S}><path d="M2 1.5v11" /><rect x="4" y="3" width="7" height="3" fill="currentColor" stroke="none" /><rect x="4" y="8" width="4.5" height="3" fill="currentColor" stroke="none" /></svg> },
  { op: 'centerH', label: 'Align horizontal center', minCount: 1, icon: <svg {...S}><path d="M7 1.5v11" /><rect x="3" y="3" width="8" height="3" fill="currentColor" stroke="none" /><rect x="4.5" y="8" width="5" height="3" fill="currentColor" stroke="none" /></svg> },
  { op: 'right', label: 'Align right', minCount: 1, icon: <svg {...S}><path d="M12 1.5v11" /><rect x="3" y="3" width="7" height="3" fill="currentColor" stroke="none" /><rect x="5.5" y="8" width="4.5" height="3" fill="currentColor" stroke="none" /></svg> },
  { op: 'top', label: 'Align top', minCount: 1, icon: <svg {...S}><path d="M1.5 2h11" /><rect x="3" y="4" width="3" height="7" fill="currentColor" stroke="none" /><rect x="8" y="4" width="3" height="4.5" fill="currentColor" stroke="none" /></svg> },
  { op: 'centerV', label: 'Align vertical center', minCount: 1, icon: <svg {...S}><path d="M1.5 7h11" /><rect x="3" y="3" width="3" height="8" fill="currentColor" stroke="none" /><rect x="8" y="4.5" width="3" height="5" fill="currentColor" stroke="none" /></svg> },
  { op: 'bottom', label: 'Align bottom', minCount: 1, icon: <svg {...S}><path d="M1.5 12h11" /><rect x="3" y="3" width="3" height="7" fill="currentColor" stroke="none" /><rect x="8" y="5.5" width="3" height="4.5" fill="currentColor" stroke="none" /></svg> },
  { op: 'distributeH', label: 'Distribute horizontal', minCount: 3, icon: <svg {...S}><path d="M2 2v10M12 2v10" /><rect x="5.5" y="3.5" width="3" height="7" fill="currentColor" stroke="none" /></svg> },
  { op: 'distributeV', label: 'Distribute vertical', minCount: 3, icon: <svg {...S}><path d="M2 2h10M2 12h10" /><rect x="3.5" y="5.5" width="7" height="3" fill="currentColor" stroke="none" /></svg> },
];

export function AlignBar({ count, onAlign }: { count: number; onAlign(op: AlignOp): void }) {
  return (
    <div className="align-bar" role="toolbar" aria-label="Align and distribute">
      {BUTTONS.map(({ op, label, minCount, icon }) => (
        <button
          key={op}
          type="button"
          aria-label={label}
          title={label}
          disabled={count < minCount}
          onClick={() => onAlign(op)}
        >
          {icon}
        </button>
      ))}
    </div>
  );
}
