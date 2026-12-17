import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';
import { prepareReference, type AgentModel, type AgentReference } from '../core/agent-reference';

const KEY_STORAGE = 'vbie.deepseek.key';
const MODEL_STORAGE = 'vbie.ai.model';

function stored(key: string): string {
  try { return localStorage.getItem(key) ?? ''; } catch { return ''; }
}

function store(key: string, value: string): void {
  if (value) localStorage.setItem(key, value);
  else localStorage.removeItem(key);
}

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
  const [model, setModel] = useState<AgentModel>(() => {
    const saved = stored(MODEL_STORAGE);
    return saved === 'deepseek-flash' || saved === 'deepseek-v4-pro' ? saved : 'mock';
  });
  const [apiKey, setApiKey] = useState(() => stored(KEY_STORAGE));
  const [references, setReferences] = useState<AgentReference[]>([]);
  const [preparing, setPreparing] = useState(false);
  const [notice, setNotice] = useState('');
  const media = useRef<AbortController | null>(null);
  useEffect(() => () => media.current?.abort(), []);

  function selectModel(next: AgentModel) {
    setModel(next);
    try { store(MODEL_STORAGE, next); } catch { setNotice('Could not save the model on this browser.'); }
  }
  function saveKey() {
    try {
      store(KEY_STORAGE, apiKey.trim());
      setNotice(apiKey.trim() ? 'Key saved in this browser.' : 'Saved key removed.');
    } catch {
      setNotice('Could not save the key on this browser.');
    }
  }
  async function attach(files: File[]) {
    const next = new AbortController();
    media.current?.abort();
    media.current = next;
    setNotice('');
    const videos = files.filter(({ type }) => type.startsWith('video/')).length;
    if (videos > 1 || files.length - videos > 1) {
      setPreparing(false);
      setNotice('Choose up to one image and one video.');
      return;
    }
    setPreparing(true);
    try {
      const ready: AgentReference[] = [];
      for (const file of files) ready.push(await prepareReference(file, next.signal));
      if (!next.signal.aborted) {
        setReferences((current) => [
          ...current.filter((reference) => !ready.some(({ frames }) =>
            (frames[0]?.time === undefined) === (reference.frames[0]?.time === undefined))),
          ...ready,
        ]);
      }
    } catch (error) {
      if (!next.signal.aborted) setNotice(error instanceof Error ? error.message : 'Could not read the reference.');
    } finally {
      if (!next.signal.aborted) setPreparing(false);
    }
  }
  const referenceMismatch = model !== 'deepseek-flash' && references.length > 0;
  const canGenerate = !!prompt.trim() && !preparing && !referenceMismatch && (model === 'mock' || !!apiKey.trim());
  const id = useId();
  const { draft } = agent;
  const preview = useMemo(() => draft.image ? `data:image/png;base64,${pngBase64(draft.image)}` : null, [draft.image]);
  return <section className="agent-panel" aria-label="AI draft">
    <form className="agent-prompt" onSubmit={(event) => {
      event.preventDefault();
      if (!canGenerate || agent.active) return;
      agent.start(prompt, model === 'mock' ? undefined : {
        model, apiKey: apiKey.trim(), references: references.flatMap(({ frames }) => frames),
      });
    }}>
      <label>AI model
        <select value={model} disabled={agent.active} onChange={(event) => {
          selectModel(event.currentTarget.value as AgentModel);
          event.currentTarget.blur();
        }}>
          <option value="mock">Offline demo</option>
          <option value="deepseek-flash">DeepSeek Flash · image and video frames</option>
          <option value="deepseek-v4-pro">DeepSeek V4 Pro · text</option>
        </select>
      </label>
      {model !== 'mock' && <>
        <label>DeepSeek API key
          <input type="password" autoComplete="off" spellCheck={false} maxLength={256} value={apiKey}
            disabled={agent.active} onChange={(event) => setApiKey(event.target.value)} />
        </label>
        <button type="button" disabled={agent.active} onClick={saveKey}>
          {apiKey.trim() ? 'Save key on this browser' : 'Remove saved key'}
        </button>
      </>}
      {model === 'deepseek-flash' && <label>Reference image or video
        <input type="file" multiple accept="image/jpeg,image/png,video/*"
          disabled={agent.active || preparing} onChange={(event) => {
            const files = Array.from(event.currentTarget.files ?? []);
            event.currentTarget.value = '';
            if (files.length) void attach(files);
          }} />
      </label>}
      {references.length > 0 && <ul className="agent-references">
        {references.map((reference, index) => <li key={reference.frames[0]?.time === undefined ? 'image' : 'video'}>
          <img src={reference.frames[0]?.image} alt="" />
          <span title={reference.name}>{reference.name} · {reference.frames.length} {reference.frames.length === 1 ? 'frame' : 'frames'}</span>
          <button type="button" aria-label={`Remove ${reference.name}`} disabled={agent.active || preparing}
            onClick={() => setReferences(references.filter((_, i) => i !== index))}>×</button>
        </li>)}
      </ul>}
      {(preparing || notice || referenceMismatch) && <div role="status">
        {preparing ? 'Preparing reference…' : referenceMismatch ? 'Select DeepSeek Flash to use the attached references.' : notice}
      </div>}
      <label htmlFor={id}>Describe an edit</label>
      <textarea id={id} rows={4} maxLength={8192} placeholder="Animate a bouncing ball"
        value={prompt} readOnly={agent.active} onChange={(event) => setPrompt(event.target.value)} />
      {!agent.active && <button type="submit" disabled={!canGenerate}>Generate draft</button>}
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
