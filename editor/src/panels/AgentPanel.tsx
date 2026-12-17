import './agent-panel.css';
import { useEffect, useId, useMemo, useRef, useState, type ClipboardEvent, type ReactNode } from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';
import { prepareReference, type AgentModel, type AgentReference } from '../core/agent-reference';

const KEY_STORAGE = 'vbie.deepseek.key';
const MODEL_STORAGE = 'vbie.ai.model';
const AUTO_STORAGE = 'vbie.ai.auto-reference';

function stored(key: string): string {
  try { return localStorage.getItem(key) ?? ''; } catch { return ''; }
}

function store(key: string, value: string): void {
  if (value) localStorage.setItem(key, value);
  else localStorage.removeItem(key);
}

function pastedPromptText(text: string, files: File[]): string {
  const trimmed = text.trim();
  if (!trimmed) return '';
  if (files.length === 0) return text;
  const names = new Set(files.map((file) => file.name.trim()).filter(Boolean));
  const lines = trimmed.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  return lines.length > 0 && lines.every((line) => names.has(line)) ? '' : text;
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
  const [showKey, setShowKey] = useState(() => !stored(KEY_STORAGE));
  const picker = useRef<HTMLInputElement>(null);
  const [autoApply, setAutoApply] = useState(() => stored(AUTO_STORAGE) !== 'off');
  const autoPending = useRef(false);
  const autoRef = useRef(autoApply);
  const keyRef = useRef(apiKey);
  const promptRef = useRef(prompt);
  useEffect(() => {
    autoRef.current = autoApply;
    keyRef.current = apiKey;
    promptRef.current = prompt;
  }, [autoApply, apiKey, prompt]);
  const [references, setReferences] = useState<AgentReference[]>([]);
  const [preparing, setPreparing] = useState(false);
  const [notice, setNotice] = useState('');
  const media = useRef<AbortController | null>(null);
  useEffect(() => () => media.current?.abort(), []);

  function setAuto(value: boolean) {
    autoPending.current = false;
    autoRef.current = value;
    setAutoApply(value);
    try { store(AUTO_STORAGE, value ? 'on' : 'off'); } catch { setNotice('Could not save the automatic-run setting.'); }
  }
  function selectModel(next: AgentModel) {
    setModel(next);
    try { store(MODEL_STORAGE, next); } catch { setNotice('Could not save the model on this browser.'); }
  }
  function saveKey() {
    try {
      store(KEY_STORAGE, apiKey.trim());
      setNotice(apiKey.trim() ? 'Key saved in this browser.' : 'Saved key removed.');
      if (apiKey.trim()) setShowKey(false);
    } catch {
      setNotice('Could not save the key on this browser.');
    }
  }
  async function attach(files: File[], text = prompt) {
    if (media.current) return;
    const videos = files.filter(({ type }) => type.startsWith('video/')).length;
    if (videos > 1 || files.length - videos > 1) {
      setNotice('Choose up to one image and one video.');
      return;
    }
    const next = new AbortController();
    media.current = next;
    setNotice('');
    setPreparing(true);
    try {
      const ready: AgentReference[] = [];
      for (const file of files) ready.push(await prepareReference(file, next.signal));
      if (!next.signal.aborted) {
        if (model !== 'deepseek-flash') selectModel('deepseek-flash');
        const hasPrompt = !!(text.trim() || promptRef.current.trim());
        autoPending.current ||= autoRef.current && !!keyRef.current.trim() && hasPrompt;
        setReferences((current) => [
          ...current.filter((reference) => !ready.some(({ frames }) =>
            (frames[0]?.time === undefined) === (reference.frames[0]?.time === undefined))),
          ...ready,
        ]);
      }
    } catch (error) {
      if (!next.signal.aborted) {
        autoPending.current = false;
        setNotice(error instanceof Error ? error.message : 'Could not read the reference.');
      }
    } finally {
      media.current = null;
      if (!next.signal.aborted) setPreparing(false);
    }
  }

  const referenceMismatch = model !== 'deepseek-flash' && references.length > 0;
  const canGenerate = !!prompt.trim() && !preparing && !referenceMismatch && (model === 'mock' || !!apiKey.trim());
  const start = agent.start;
  const active = agent.active;
  useEffect(() => {
    if (!autoPending.current || !autoApply || !canGenerate || active || model !== 'deepseek-flash' || references.length === 0) return;
    autoPending.current = false;
    start(prompt, { model, apiKey: apiKey.trim(), references: references.flatMap(({ frames }) => frames) }, true);
  }, [active, apiKey, autoApply, canGenerate, model, prompt, references, start]);

  function pasteReference(event: ClipboardEvent<HTMLElement>) {
    if (agent.active) return;
    if (event.target instanceof HTMLInputElement && event.target.type === 'password') return;
    const { files, items } = event.clipboardData;
    const isMedia = ({ type }: { type: string }) => /^(image|video)\//.test(type);
    const direct = Array.from(files ?? []).filter(isMedia);
    const pasted = direct.length ? direct : Array.from(items ?? []).filter((item) => item.kind === 'file' && isMedia(item))
      .flatMap((item) => item.getAsFile() ?? []);
    const text = event.clipboardData.getData?.('text/plain') ?? '';
    if (pasted.length === 0) {
      if (!(event.target instanceof HTMLTextAreaElement)) return;
      if (text.trim() && autoApply && apiKey.trim() && (media.current || (model === 'deepseek-flash' && references.length > 0))) {
        const field = event.target;
        const nextPrompt = (prompt.slice(0, field.selectionStart) + text + prompt.slice(field.selectionEnd)).slice(0, 8192);
        if (!media.current && nextPrompt === prompt && canGenerate) {
          start(prompt, { model: 'deepseek-flash', apiKey: apiKey.trim(), references: references.flatMap(({ frames }) => frames) }, true);
        } else {
          autoPending.current = true;
        }
      }
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (media.current) return;
    const cleanText = pastedPromptText(text, pasted);
    let nextPrompt = prompt;
    if (cleanText) {
      if (event.target instanceof HTMLTextAreaElement) {
        const field = event.target;
        nextPrompt = (prompt.slice(0, field.selectionStart) + cleanText + prompt.slice(field.selectionEnd)).slice(0, 8192);
      } else if (!prompt.trim()) {
        nextPrompt = cleanText.slice(0, 8192);
      }
      if (nextPrompt !== prompt) setPrompt(nextPrompt);
    }
    void attach(pasted, nextPrompt);
  }
  const id = useId();
  const { draft } = agent;
  const preview = useMemo(() => draft.image ? `data:image/png;base64,${pngBase64(draft.image)}` : null, [draft.image]);
  return <section className="agent-panel" aria-label="AI draft" onPaste={pasteReference}>
    <form className="agent-prompt" onSubmit={(event) => {
      event.preventDefault();
      if (!canGenerate || agent.active) return;
      autoPending.current = false;
      agent.start(prompt, model === 'mock' ? undefined : {
        model, apiKey: apiKey.trim(), references: references.flatMap(({ frames }) => frames),
      }, autoApply && references.length > 0);
    }}>
      <header className="agent-header">
        <h2>Create animation</h2>
        <div className="agent-model-row">
          <select aria-label="AI model" value={model} disabled={agent.active || preparing} onChange={(event) => {
            selectModel(event.currentTarget.value as AgentModel);
            event.currentTarget.blur();
          }}>
            <option value="mock">Offline demo</option>
            <option value="deepseek-flash">DeepSeek Flash</option>
            <option value="deepseek-v4-pro">DeepSeek V4 Pro</option>
          </select>
          {model !== 'mock' && <button type="button" aria-expanded={showKey} className="agent-settings"
            onClick={() => setShowKey(!showKey)}>{apiKey.trim() ? 'API key' : 'Add key'}</button>}
        </div>
      </header>
      {model !== 'mock' && showKey && <div className="agent-key">
        <label htmlFor={`${id}-key`}>DeepSeek API key</label>
        <input id={`${id}-key`} type="password" autoComplete="off" spellCheck={false} maxLength={256}
          placeholder="Paste your API key" value={apiKey} disabled={agent.active || preparing}
          onChange={(event) => setApiKey(event.target.value)} />
        <button type="button" disabled={agent.active || preparing} onClick={saveKey}>
          {apiKey.trim() ? 'Save key on this browser' : 'Remove saved key'}
        </button>
      </div>}
      <div className="agent-composer" data-active={agent.active}>
        <label htmlFor={id}>Describe an edit</label>
        <textarea id={id} rows={6} maxLength={8192} placeholder="Describe the motion, timing or style…"
          value={prompt} readOnly={agent.active} onChange={(event) => {
            if (!event.target.value.trim()) autoPending.current = false;
            setPrompt(event.target.value);
          }} />
        {references.length > 0 && <ul className="agent-references" aria-label="References">
          {references.map((reference, index) => <li key={reference.frames[0]?.time === undefined ? 'image' : 'video'}>
            <img src={reference.frames[Math.floor(reference.frames.length / 2)]?.image} alt="" />
            <div><strong title={reference.name}>{reference.name}</strong>
              <span>{reference.frames.length === 1 ? 'Image reference' : `${reference.frames.length} video frames`}</span></div>
            <button type="button" aria-label={`Remove ${reference.name}`} disabled={agent.active || preparing}
              onClick={() => {
                autoPending.current = false;
                setReferences(references.filter((_, i) => i !== index));
              }}>×</button>
          </li>)}
        </ul>}
        {!agent.active && <div className="agent-compose-tools">
          <input ref={picker} aria-label="Reference image or video" type="file" hidden multiple
            accept="image/jpeg,image/png,video/*" onChange={(event) => {
              const files = Array.from(event.currentTarget.files ?? []);
              event.currentTarget.value = '';
              if (files.length) void attach(files);
            }} />
          <button type="button" disabled={agent.active || preparing} onClick={() => picker.current?.click()}>
            <span aria-hidden="true">+</span> Attach
          </button>
          <span>Paste an image or video</span>
        </div>}
      </div>
      {(preparing || notice || referenceMismatch) && <div className="agent-notice" role="status">
        {preparing ? 'Preparing reference…' : referenceMismatch ? 'Select DeepSeek Flash to use the attached references.' : notice}
      </div>}
      {!agent.active && <label className="agent-auto">
        <input type="checkbox" checked={autoApply} disabled={preparing} onChange={(event) => setAuto(event.target.checked)} />
        Auto-run and apply with references
      </label>}
      {!agent.active && <button type="submit" className="agent-primary" disabled={!canGenerate}>
        {autoApply && references.length > 0 ? 'Generate & apply' : 'Generate draft'}
      </button>}
    </form>
    {(draft.message || preview || draft.edits.length > 0 || agent.active) && <section className="agent-review" aria-label="Draft review">
      <p className="agent-status" data-phase={draft.phase} role={draft.phase === 'error' ? 'alert' : 'status'}>{draft.message}</p>
      {preview && <img className="agent-preview" src={preview} alt="Draft preview" />}
      {draft.edits.length > 0 && <details className="agent-changes">
        <summary>Changes <span>{draft.edits.length}</span></summary>
        <ul>{draft.edits.map((edit, index) => <li key={index}>{edit}</li>)}</ul>
      </details>}
      {agent.active && <div className="agent-actions">
        {draft.phase === 'ready' && <button type="button" className="agent-primary" onClick={agent.accept}>Accept</button>}
        <button type="button" onClick={agent.cancel}>{draft.phase === 'ready' ? 'Reject' : 'Cancel draft'}</button>
      </div>}
    </section>}
  </section>;
}
