import { useEffect, useRef, useState } from 'react';
import type { DraftLogEntry } from '../app/agent-draft';
import type { ChatTurn } from '../core/agent-history';
import { formatUsageTelemetry, MODEL_LABELS } from '../core/agent-settings';

const STATUS_LABEL = {
  running: 'Working',
  ready: 'Draft ready',
  applied: 'Applied',
  discarded: 'Discarded',
  answered: 'Replied',
  error: 'Failed',
} as const;
const CHECK_LABEL = { pending: 'Pending', met: 'Met', unmet: 'Unmet', unverified: 'Unverified' } as const;

function StepItems({ entries, message }: { entries: readonly DraftLogEntry[]; message?: string }) {
  return (
    <>
      {entries.map((entry) => entry.said ? <li key={entry.id} className="agent-said">{entry.label}</li> : (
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

/** What the agent is saying or thinking right now, and how long it has worked. */
function LiveLine({ text, since }: { text?: string; since: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return (
    <div className="agent-live" aria-label="Live progress">
      <span className="agent-reply-dot" aria-hidden="true" />
      <div className="agent-live-text"><div>{text?.trim() || 'Working…'}</div></div>
      <span className="agent-log-time">{Math.max(0, Math.round((now - since) / 1000))}s</span>
    </div>
  );
}

export function ChatTurnCard({
  turn,
  isLatest,
  active,
  onAccept,
  onCancel,
  onPick,
  onAnswer,
  onRetry,
  onRestore,
  onViewAttachment,
}: {
  turn: ChatTurn;
  isLatest: boolean;
  active: boolean;
  onAccept: () => void;
  onCancel: () => void;
  /** Puts one of the variants on the canvas. */
  onPick: (index: number) => void;
  /** Answers the question the agent is waiting on. */
  onAnswer: (text: string) => void;
  /** Sends this prompt again; absent while a draft runs. */
  onRetry?: () => void;
  onRestore?: () => void;
  /** Opens attachment `index` full size; absent once the references are gone (after a reload). */
  onViewAttachment?: (index: number) => void;
}) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(timer);
  }, [copied]);
  const copy = () => {
    void navigator.clipboard?.writeText(turn.prompt).then(() => setCopied(true), () => {});
  };
  const logList = useRef<HTMLOListElement>(null);
  const [showBefore, setShowBefore] = useState(false);
  const running = turn.status === 'running';
  const live = isLatest && running;
  const asked = turn.questions?.at(-1);
  const asking = live && asked !== undefined && asked.answer === undefined;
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
            {turn.attachments.map((name, index) => <li key={name}>
              {onViewAttachment ? <button type="button" aria-label={`View ${name}`} title="View full size"
                onClick={() => onViewAttachment(index)}>{name}</button> : name}
            </li>)}
          </ul>
        )}
      </div>
      <div className="agent-user-actions">
        <button type="button" className="agent-icon-button" aria-label={copied ? 'Copied' : 'Copy prompt'} title={copied ? 'Copied' : 'Copy prompt'} onClick={copy}>
          <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
            {copied
              ? <path d="M3.5 8.5 6.5 11.5 12.5 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
              : <path d="M5.5 5.5V4A1.5 1.5 0 0 1 7 2.5h5A1.5 1.5 0 0 1 13.5 4v5A1.5 1.5 0 0 1 12 10.5h-1.5M4 5.5h5A1.5 1.5 0 0 1 10.5 7v5A1.5 1.5 0 0 1 9 13.5H4A1.5 1.5 0 0 1 2.5 12V7A1.5 1.5 0 0 1 4 5.5Z"
                fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinejoin="round" />}
          </svg>
        </button>
        {onRetry && (
          <button type="button" className="agent-icon-button" aria-label="Retry prompt" title="Send this prompt again" onClick={onRetry}>
            <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
              <path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </button>
        )}
      </div>
      <section className="agent-reply" data-status={turn.status} aria-label={isLatest ? 'Draft review' : 'Past draft'}>
        <div className="agent-reply-head">
          <span className="agent-reply-dot" aria-hidden="true" />
          <span className="agent-turn-badge">{asking ? 'Needs your answer' : STATUS_LABEL[turn.status]}</span>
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
        {turn.questions?.map(({ question, options, answer }, index) => (
          <div key={index} className="agent-question">
            <p role={live ? 'status' : undefined}>{question}</p>
            {answer !== undefined
              ? <div className={answer === null ? 'agent-no-answer' : 'agent-user-bubble'}>{answer ?? 'No answer'}</div>
              : live && options.length > 0 && <div className="agent-options" role="group" aria-label="Suggested answers">
                {options.map((option) => (
                  <button key={option} type="button" onClick={() => onAnswer(option)}>{option}</button>
                ))}
              </div>}
          </div>
        ))}
        {turn.notes?.map((note, index) => <div key={index} className="agent-user-bubble agent-note">{note}</div>)}
        {turn.reply && <p className="agent-answer">{turn.reply}</p>}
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
        {live && !asking && <LiveLine text={turn.streamText} since={turn.createdAt} />}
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
        {turn.usage && (
          <div className="agent-usage" aria-label="Token usage telemetry">
            {formatUsageTelemetry(turn.model, turn.usage)}
          </div>
        )}
        {isLatest && active && turn.status === 'ready' && turn.variants && (
          <div className="agent-variants" role="group" aria-label="Variants">
            {turn.variants.map(({ title, preview }, index) => (
              <button key={index} type="button" aria-pressed={turn.variant === index} onClick={() => onPick(index)}>
                <img src={preview} alt="" />
                <span>{title}</span>
              </button>
            ))}
          </div>
        )}
        {isLatest && active && turn.status === 'ready' && (
          <div className="agent-actions">
            <button type="button" className="agent-primary" onClick={onAccept}>{turn.variants ? 'Accept this variant' : 'Accept'}</button>
            <button type="button" onClick={onCancel}>Reject</button>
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
