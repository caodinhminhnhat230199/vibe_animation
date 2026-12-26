import type { ToolName } from '../store/ui';

const S = { width: 14, height: 14, viewBox: '0 0 16 16', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true as const };

export function ToolIcon({ name }: { name: ToolName }) {
  switch (name) {
    case 'select':
      return <svg {...S}><path d="M3.5 2.5l9 5.5-4.2 1.2L7 13.5z" /></svg>;
    case 'rect':
      return <svg {...S}><rect x="2.5" y="3.5" width="11" height="9" rx="1" /></svg>;
    case 'ellipse':
      return <svg {...S}><ellipse cx="8" cy="8" rx="5.5" ry="5" /></svg>;
    case 'line':
      return <svg {...S}><path d="M3 13L13 3" /></svg>;
    case 'arrow':
      return <svg {...S}><path d="M3 13L13 3M7 3h6v6" /></svg>;
    case 'pen':
      return <svg {...S}><path d="M9.5 2.5l4 4-6.5 6.5-4.5 1 1-4.5z" /><path d="M8 4l4 4" /></svg>;
    case 'brush':
      return <svg {...S}><path d="M13.5 2.5c-3 1-5.500 3.500-6.500 6l1.500 1.500c2.500-1 4.500-4.500 5-7.500zM6.500 9c-2 0-2.500 1.500-2.500 2.500S3 13 2.500 13c3 1 5.500 0 5.500-2.500" /></svg>;
    case 'text':
      return <svg {...S}><path d="M3 3.5h10M8 3.5v9M5.5 12.5h5" /></svg>;
    case 'bone':
      return <svg {...S}><circle cx="4" cy="12" r="1.8" /><path d="M5.4 10.6L13 3l-2.4 9z" /></svg>;
    case 'eyedropper':
      return <svg {...S}><path d="M9.5 4.5l2-2 2 2-2 2zM10.5 5.5l-6 6-2 .8.8-2 6-6M8 3l5 5" /></svg>;
    case 'hand':
      return <svg {...S}><path d="M6 8V3.5a1 1 0 0 1 2 0V7m0-2.5a1 1 0 0 1 2 0V7.5m0-1.5a1 1 0 0 1 2 0V10a4 4 0 0 1-4 4H7a3.5 3.5 0 0 1-3.2-2.1L2.5 8.8a1 1 0 0 1 1.7-1L6 9.5" /></svg>;
    default:
      return <svg {...S}><path d="M8 2.5l5 3.8-1.9 6.2H4.9L3 6.3z" /></svg>;
  }
}

export function UndoIcon() {
  return <svg {...S}><path d="M4 6H10a3.5 3.5 0 1 1 0 7H7" /><path d="M6.5 3.5L4 6l2.5 2.5" /></svg>;
}

export function RedoIcon() {
  return <svg {...S}><path d="M12 6H6a3.5 3.5 0 1 0 0 7h3" /><path d="M9.5 3.5L12 6 9.5 8.5" /></svg>;
}

export function ViewIcon() {
  return <svg {...S}><path d="M1.5 8c1.5-3 3.8-4.5 6.5-4.5S13 5 14.5 8c-1.5 3-3.8 4.5-6.5 4.5S3 11 1.5 8z" /><circle cx="8" cy="8" r="2" /></svg>;
}
