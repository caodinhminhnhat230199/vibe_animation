import { useEffect, useRef, useState } from 'react';
import type { DraftLogEntry } from '../app/agent-draft';
import type { ChatTurn } from '../core/agent-history';
import { formatUsageTelemetry, MODEL_LABELS } from '../core/agent-settings';

const STATUS_LABEL = {
  running: 'Working',
  ready: 'Draft ready',
  applied: 'Applied',
  discarded: 'Discarded',
  error: 'Failed',
} as const;
const CHECK_LABEL = { pending: 'Pending', met: 'Met', unmet: 'Unmet', unverified: 'Unverified' } as const;

function StepItems({ entries, message }: { entries: readonly DraftLogEntry[]; message?: string }) {
  return (
    <>
      {entries.map((entry) => (
        <li key={entry.id} data-status={entry.status}>
          <span className="agent-log-step">{entry.step !== undefined ? `#${entry.step}` : '•'}</span>
          <div className="agent-log-body">
            <div className="agent-log-top">
              <span className="agent-log-label">{entry.label}</span>
              <span className="agent-log-time">{(entry.elapsedMs / 1000).toFixed(1)}s</span>
            </div>
            {entry.detail && entry.detail !== message && <div className="agent-log-detail">{entry.detail}</div>}
          </div>
        </li>
      ))}
    </>
  );
}

export function ChatTurnCard({
  turn,
  isLatest,
  active,
  onAccept,
  onCancel,
  onRestore,
}: {
  turn: ChatTurn;
  isLatest: boolean;
  active: boolean;
  onAccept: () => void;
  onCancel: () => void;
  onRestore?: () => void;
}) {
  const logList = useRef<HTMLOListElement>(null);
  const [showBefore, setShowBefore] = useState(false);
  const running = turn.status === 'running';
  const live = isLatest && running;
  useEffect(() => {
    if (live && logList.current) logList.current.scrollTop = logList.current.scrollHeight;
  }, [live, turn.log.length]);

  const phase = turn.status === 'error' ? 'error' : turn.status === 'ready' ? 'ready' : 'idle';
  const elapsed = turn.log.at(-1)?.elapsedMs;
  const steps = turn.log.filter((entry) => entry.step !== undefined).length;
  const stepSummary = [
    steps > 0 ? `${steps} ${steps === 1 ? 'step' : 'steps'}` : `${turn.log.length} events`,
    elapsed !== undefined ? `${(elapsed / 1000).toFixed(1)}s` : '',
  ].filter(Boolean).join(' · ');
  return (
    <article className="agent-turn">
      <div className="agent-user-bubble">
        <div>{turn.prompt}</div>
        {turn.attachments.length > 0 && (
          <ul className="agent-user-files" aria-label="Attached references">
            {turn.attachments.map((name) => <li key={name}>{name}</li>)}
          </ul>
        )}
      </div>
      <section className="agent-reply" data-status={turn.status} aria-label={isLatest ? 'Draft review' : 'Past draft'}>
        <div className="agent-reply-head">
          <span className="agent-reply-dot" aria-hidden="true" />
          <span className="agent-turn-badge">{STATUS_LABEL[turn.status]}</span>
          <span className="agent-turn-model">{MODEL_LABELS[turn.model] ?? turn.model}</span>
        </div>
        {turn.message && (
          <p
            className="agent-status"
            data-phase={phase}
            role={isLatest ? (turn.status === 'error' ? 'alert' : 'status') : undefined}
          >
            {turn.message}
          </p>
        )}
        {live && turn.streamText && (
          <pre className="agent-stream" aria-label="Live reasoning stream">{turn.streamText}</pre>
        )}
        {turn.checklist && (
          <details className="agent-disclosure" open={isLatest}>
            <summary>Draft checklist</summary>
            <dl>
              <dt>Parts</dt><dd>{turn.checklist.parts}</dd>
              <dt>Timeline</dt><dd>{turn.checklist.timeline}</dd>
              <dt>States</dt><dd>{turn.checklist.states}</dd>
            </dl>
            <ul className="agent-edits" aria-label="Prompt checks">
              {turn.checklist.checks.map(({ label, status }, index) => (
                <li key={index}>{label} · {CHECK_LABEL[status]}</li>
              ))}
            </ul>
          </details>
        )}
        {turn.log.length > 0 && (live || (isLatest && turn.status === 'error') ? (
          <ol ref={logList} className="agent-log" aria-label="Step history">
            <StepItems entries={turn.log} message={turn.message} />
          </ol>
        ) : (
          <details className="agent-disclosure">
            <summary>{stepSummary}</summary>
            <ol className="agent-log" aria-label={isLatest ? 'Step history' : 'Past step history'}>
              <StepItems entries={turn.log} />
            </ol>
          </details>
        ))}
        {turn.preview && (
          <figure className="agent-preview-wrap">
            <img
              className="agent-preview"
              src={showBefore && turn.beforePreview ? turn.beforePreview : turn.preview}
              alt={showBefore && turn.beforePreview ? 'Before draft preview' : 'Draft preview'}
            />
            {turn.beforePreview && (
              <button
                type="button"
                className="agent-chip agent-compare-toggle"
                aria-pressed={showBefore}
                onClick={() => setShowBefore((v) => !v)}
              >
                {showBefore ? 'Showing Before' : 'Compare Before'}
              </button>
            )}
          </figure>
        )}
        {turn.edits.length > 0 && (
          <details className="agent-disclosure">
            <summary>{turn.edits.length} {turn.edits.length === 1 ? 'change' : 'changes'}</summary>
            <ul className="agent-edits">{turn.edits.map((edit, index) => <li key={index}>{edit}</li>)}</ul>
          </details>
        )}
        {turn.usage && (
          <div className="agent-usage" aria-label="Token usage telemetry">
            {formatUsageTelemetry(turn.model, turn.usage)}
          </div>
        )}
        {isLatest && active && (
          <div className="agent-actions">
            {turn.status === 'ready' && (
              <button type="button" className="agent-primary" onClick={onAccept}>Accept</button>
            )}
            <button type="button" onClick={onCancel}>
              {turn.status === 'ready' ? 'Reject' : 'Cancel draft'}
            </button>
          </div>
        )}
        {!active && turn.status === 'applied' && onRestore && (
          <div className="agent-actions">
            <button type="button" className="agent-chip" onClick={onRestore}>Restore before turn</button>
          </div>
        )}
      </section>
    </article>
  );
}
