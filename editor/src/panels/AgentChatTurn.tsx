import { useEffect, useRef, useState } from 'react';
import type { DraftLogEntry } from '../app/agent-draft';
import type { ChatTurn } from '../core/agent-history';
import { formatUsageTelemetry, MODEL_LABELS } from '../core/agent-settings';

const STATUS_BADGE = {
  running: 'Running',
  ready: 'Ready',
  applied: 'Applied',
  discarded: 'Discarded',
  error: 'Failed',
} as const;

function StepItems({ entries }: { entries: readonly DraftLogEntry[] }) {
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
            {entry.detail && <div className="agent-log-detail">{entry.detail}</div>}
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
  useEffect(() => {
    if (isLatest && turn.status === 'running' && logList.current) {
      logList.current.scrollTop = logList.current.scrollHeight;
    }
  }, [isLatest, turn.status, turn.log.length]);

  const phase = turn.status === 'error' ? 'error' : turn.status === 'ready' ? 'ready' : 'idle';
  return (
    <article className="agent-turn">
      <div className="agent-user-bubble">
        <div>{turn.prompt}</div>
        {turn.attachments.length > 0 && (
          <div className="agent-user-files">{turn.attachments.join(', ')}</div>
        )}
      </div>
      <section className="agent-review" aria-label={isLatest ? 'Draft review' : 'Past draft'}>
        <div className="agent-turn-meta">
          <span className="agent-turn-badge" data-status={turn.status}>{STATUS_BADGE[turn.status]}</span>
          <span className="agent-turn-model">
            {MODEL_LABELS[turn.model] ?? turn.model}
          </span>
        </div>
        {turn.usage && (
          <div className="agent-usage" aria-label="Token usage telemetry">
            {formatUsageTelemetry(turn.model, turn.usage)}
          </div>
        )}
        {turn.message && (
          <p
            className="agent-status"
            data-phase={phase}
            role={isLatest ? (turn.status === 'error' ? 'alert' : 'status') : undefined}
          >
            {turn.message}
          </p>
        )}
        {isLatest && turn.status === 'running' && turn.streamText && (
          <pre className="agent-stream" aria-label="Live reasoning stream">{turn.streamText}</pre>
        )}
        {turn.preview && (
          <div className="agent-preview-wrap">
            <img
              className="agent-preview"
              src={showBefore && turn.beforePreview ? turn.beforePreview : turn.preview}
              alt={showBefore && turn.beforePreview ? 'Before draft preview' : 'Draft preview'}
            />
            {turn.beforePreview && (
              <button
                type="button"
                className="agent-compare-toggle"
                aria-pressed={showBefore}
                onClick={() => setShowBefore((v) => !v)}
              >
                {showBefore ? 'Showing Before' : 'Compare Before'}
              </button>
            )}
          </div>
        )}
        {turn.log.length > 0 && (isLatest ? (
          <div className="agent-log-box">
            <div className="agent-log-header">
              <span>Step history ({turn.log.length})</span>
            </div>
            <ol ref={logList} className="agent-log" aria-label="Step history">
              <StepItems entries={turn.log} />
            </ol>
          </div>
        ) : (
          <details className="agent-changes">
            <summary>Step history <span>{turn.log.length}</span></summary>
            <ol className="agent-log" aria-label="Past step history">
              <StepItems entries={turn.log} />
            </ol>
          </details>
        ))}
        {turn.edits.length > 0 && (
          <details className="agent-changes">
            <summary>Changes <span>{turn.edits.length}</span></summary>
            <ul>{turn.edits.map((edit, index) => <li key={index}>{edit}</li>)}</ul>
          </details>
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
            <button type="button" onClick={onRestore}>Restore before turn</button>
          </div>
        )}
      </section>
    </article>
  );
}
