export interface DraftChecklist {
  parts: string;
  timeline: string;
  states: string;
  checks: Array<{ label: string; status: 'pending' | 'met' | 'unmet' | 'unverified' }>;
}

const text = (value: unknown, limit: number): value is string =>
  typeof value === 'string' && value.length <= limit && value.trim().length > 0;

export function isDraftChecklist(value: unknown): value is DraftChecklist {
  if (!value || typeof value !== 'object') return false;
  const { parts, timeline, states, checks } = value as Partial<DraftChecklist>;
  return text(parts, 240) && text(timeline, 240) && text(states, 240)
    && Array.isArray(checks) && checks.length >= 1 && checks.length <= 12
    && checks.every((check) => check && text(check.label, 160)
      && ['pending', 'met', 'unmet', 'unverified'].includes(check.status));
}
