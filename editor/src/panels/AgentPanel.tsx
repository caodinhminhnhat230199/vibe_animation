import { useId, useMemo, useState, type ReactNode } from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';

type Agent = ReturnType<typeof useAgentDraft>;
const TABS = ['Design', 'AI Agent'] as const;

export function InspectorTabs({ inspector, agent, preview }: { inspector: ReactNode; agent: Agent; preview: boolean }) {
  const [tab, setTab] = useState(0);
  const id = useId();
  const select = (index: number) => {
    if (preview) return;
    if (index === 0) agent.cancel();
    setTab(index);
  };
  return <div className="design" inert={preview || undefined}>
    <div className="bottom-tabs inspector-tabs" role="tablist" aria-label="Inspector">
      {TABS.map((label, index) => <button
        type="button" key={label} id={`${id}-tab-${index}`} role="tab" aria-selected={tab === index}
        aria-controls={`${id}-panel-${index}`} tabIndex={tab === index ? 0 : -1} onClick={() => select(index)}
        onKeyDown={(event) => {
          if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
          event.preventDefault();
          event.stopPropagation();
          const next = event.key === 'Home' ? 0 : event.key === 'End' ? 1 : 1 - index;
          select(next);
          document.getElementById(`${id}-tab-${next}`)?.focus();
        }}
      >{label}</button>)}
    </div>
    {TABS.map((label, index) => <div key={label} id={`${id}-panel-${index}`} role="tabpanel" hidden={index !== tab}
      aria-labelledby={`${id}-tab-${index}`} tabIndex={index === 0 && index === tab ? 0 : undefined}>
      {index === tab && (index === 0 ? inspector : <AgentPanel agent={agent} />)}
    </div>)}
  </div>;
}

function AgentPanel({ agent }: { agent: Agent }) {
  const [prompt, setPrompt] = useState('');
  const id = useId();
  const { draft } = agent;
  const preview = useMemo(() => draft.image ? `data:image/png;base64,${pngBase64(draft.image)}` : null, [draft.image]);
  return <section className="agent-panel" aria-label="AI draft">
    <form className="agent-prompt" onSubmit={(event) => { event.preventDefault(); agent.start(prompt); }}>
      <label htmlFor={id}>Describe an edit</label>
      <textarea id={id} rows={4} maxLength={8192} placeholder="Animate a bouncing ball"
        value={prompt} readOnly={agent.active} onChange={(event) => setPrompt(event.target.value)} />
      {!agent.active && <button type="submit" disabled={!prompt.trim()}>Generate draft</button>}
    </form>
    <p className="agent-status" role={draft.phase === 'error' ? 'alert' : 'status'}>{draft.message}</p>
    {preview && <img className="agent-preview" src={preview} alt="Draft preview" />}
    {draft.edits.length > 0 && <div>
      <h2>Changes</h2>
      <ul>{draft.edits.map((edit, index) => <li key={index}>{edit}</li>)}</ul>
    </div>}
    {agent.active && <div className="agent-actions">
      {draft.phase === 'ready' && <button type="button" onClick={agent.accept}>Accept</button>}
      <button type="button" onClick={agent.cancel}>{draft.phase === 'ready' ? 'Reject' : 'Cancel draft'}</button>
    </div>}
  </section>;
}
