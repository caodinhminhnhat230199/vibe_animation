import './agent-panel.css';
import {
  useEffect, useId, useMemo, useRef, useState,
  type ClipboardEvent, type DragEvent, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactNode,
} from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';
import { prepareReference, type AgentModel, type AgentReference } from '../core/agent-reference';
import type { AgentSettings } from '../core/agent-settings';

const MAX_REFERENCE_FRAMES = 5;
const VIDEO_FRAMES = 4;
const STARTERS = [
  'Animate a bouncing ball',
  'Create a glowing neon button with hover and press',
  'Animate a cute winking cat with a wagging tail',
] as const;

interface AttachedReference extends AgentReference { id: number }

function uniqueName(name: string, existing: readonly { name: string }[]): string {
  const used = new Set(existing.map((item) => item.name));
  if (!used.has(name)) return name;
  const dot = name.lastIndexOf('.');
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const ext = dot > 0 ? name.slice(dot) : '';
  let index = 2;
  while (used.has(`${stem} (${index})${ext}`)) index++;
  return `${stem} (${index})${ext}`;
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

interface InspectorTabsProps {
  inspector: ReactNode;
  agent: Agent;
  preview: boolean;
  tab?: number;
  onTabChange?: (next: number) => void;
  onResizeStart?: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onResizeReset?: () => void;
  settings: AgentSettings;
  settingsOpen?: boolean;
  onOpenSettings: () => void;
  onModelChange: (model: AgentModel) => void;
  onApiKeyDraft: (value: string) => void;
  onApiKeyCommit: (value: string) => string;
  onAutoApplyChange: (value: boolean) => void;
}

export function InspectorTabs({
  inspector, agent, preview, tab: controlledTab, onTabChange, onResizeStart, onResizeReset,
  settings, settingsOpen = false, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
}: InspectorTabsProps) {
  const [internalTab, setInternalTab] = useState(0);
  const tab = controlledTab ?? internalTab;
  const setTab = onTabChange ?? setInternalTab;
  const id = useId();
  const select = (index: number) => {
    if (preview) return;
    if (index === 0) agent.cancel();
    setTab(index);
  };
  return <div className={tab === 1 ? 'design agent-open' : 'design'} inert={preview || undefined}>
    {tab === 1 && <div
      className="agent-resize"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize AI Agent panel"
      title="Drag to resize, double-click to reset"
      onPointerDown={onResizeStart}
      onDoubleClick={onResizeReset}
    />}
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
      className={index === 1 ? 'agent-tabpanel' : undefined}
      aria-labelledby={`${id}-tab-${index}`} tabIndex={index === 0 && index === tab ? 0 : undefined}>
      {index === tab && (index === 0 ? inspector : <AgentPanel
        agent={agent}
        settings={settings}
        settingsOpen={settingsOpen}
        onOpenSettings={onOpenSettings}
        onModelChange={onModelChange}
        onApiKeyDraft={onApiKeyDraft}
        onApiKeyCommit={onApiKeyCommit}
        onAutoApplyChange={onAutoApplyChange}
      />)}
    </div>)}
  </div>;
}

interface AgentPanelProps {
  agent: Agent;
  settings: AgentSettings;
  settingsOpen: boolean;
  onOpenSettings: () => void;
  onModelChange: (model: AgentModel) => void;
  onApiKeyDraft: (value: string) => void;
  onApiKeyCommit: (value: string) => string;
  onAutoApplyChange: (value: boolean) => void;
}

const EFFORT_LABEL = { none: 'Off', low: 'Low', high: 'High', max: 'Max' } as const;

function AgentPanel({
  agent, settings, settingsOpen, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
}: AgentPanelProps) {
  const [prompt, setPrompt] = useState('');
  const [lastPrompt, setLastPrompt] = useState('');
  const [showKey, setShowKey] = useState(() => !settings.apiKey.trim());
  const picker = useRef<HTMLInputElement>(null);
  const logList = useRef<HTMLOListElement>(null);
  const nextRefId = useRef(1);
  const [references, setReferences] = useState<AttachedReference[]>([]);
  const [preparing, setPreparing] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [notice, setNotice] = useState('');
  const media = useRef<AbortController | null>(null);
  const { draft } = agent;
  const { model, apiKey, autoApply, reasoningEffort, renderReview, gatewayUrl } = settings;
  useEffect(() => () => media.current?.abort(), []);
  useEffect(() => {
    if (!apiKey.trim()) setShowKey(true);
  }, [apiKey]);
  useEffect(() => {
    if (draft.phase === 'running' && logList.current) {
      logList.current.scrollTop = logList.current.scrollHeight;
    }
  }, [draft.log.length, draft.phase]);

  function setAuto(value: boolean) {
    try { onAutoApplyChange(value); } catch { setNotice('Could not save the automatic-run setting.'); }
  }
  function selectModel(next: AgentModel) {
    try { onModelChange(next); } catch { setNotice('Could not save the model on this browser.'); }
  }
  function saveKey() {
    try {
      const saved = onApiKeyCommit(apiKey);
      setNotice(saved ? 'Key saved in this browser.' : 'Saved key removed.');
      if (saved) setShowKey(false);
    } catch {
      setNotice('Could not save the key on this browser.');
    }
  }
  async function attach(files: File[]) {
    if (media.current) return;
    const newVideos = files.filter(({ type }) => type.startsWith('video/')).length;
    if (newVideos > 1) {
      setNotice('Choose at most one video.');
      return;
    }
    const kept = newVideos > 0 ? references.filter((reference) => reference.frames[0]?.time === undefined) : references;
    const existingFrames = kept.reduce((total, reference) => total + reference.frames.length, 0);
    const incomingFrames = (files.length - newVideos) + newVideos * VIDEO_FRAMES;
    if (existingFrames + incomingFrames > MAX_REFERENCE_FRAMES) {
      setNotice('Attach up to 5 reference frames (up to 5 images, or 1 video and 1 image).');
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
        let exceeded = false;
        setReferences((current) => {
          const base = newVideos > 0 ? current.filter((reference) => reference.frames[0]?.time === undefined) : [...current];
          let usedFrames = base.reduce((total, reference) => total + reference.frames.length, 0);
          for (const reference of ready) {
            if (usedFrames + reference.frames.length > MAX_REFERENCE_FRAMES) {
              exceeded = true;
              continue;
            }
            usedFrames += reference.frames.length;
            base.push({ ...reference, id: nextRefId.current++, name: uniqueName(reference.name, base) });
          }
          return base;
        });
        if (model !== 'deepseek-flash') selectModel('deepseek-flash');
        if (exceeded) setNotice('Attach up to 5 reference frames (up to 5 images, or 1 video and 1 image).');
      }
    } catch (error) {
      if (!next.signal.aborted) setNotice(error instanceof Error ? error.message : 'Could not read the reference.');
    } finally {
      media.current = null;
      if (!next.signal.aborted) setPreparing(false);
    }
  }

  const totalFrames = references.reduce((sum, ref) => sum + ref.frames.length, 0);
  const referenceMismatch = model !== 'deepseek-flash' && references.length > 0;
  const canGenerate = !!prompt.trim() && !preparing && !referenceMismatch && (model === 'mock' || !!apiKey.trim());

  function submitDraft() {
    if (!canGenerate || agent.active) return;
    setLastPrompt(prompt.trim());
    agent.start(prompt, model === 'mock' ? undefined : {
      model,
      apiKey: apiKey.trim(),
      references: references.flatMap(({ frames }) => frames),
      reasoningEffort,
      renderReview: model === 'deepseek-flash' ? renderReview : undefined,
    }, autoApply && references.length > 0, gatewayUrl);
  }

  function handleDrop(event: DragEvent<HTMLFormElement>) {
    event.preventDefault();
    event.stopPropagation();
    setDragging(false);
    if (agent.active || media.current) return;
    const dropped = Array.from(event.dataTransfer?.files ?? []).filter(({ type }) => /^(image|video)\//.test(type));
    if (dropped.length > 0) void attach(dropped);
  }

  function pasteReference(event: ClipboardEvent<HTMLElement>) {
    if (agent.active) return;
    if (event.target instanceof HTMLInputElement && event.target.type === 'password') return;
    const { files, items } = event.clipboardData;
    const isMedia = ({ type }: { type: string }) => /^(image|video)\//.test(type);
    const direct = Array.from(files ?? []).filter(isMedia);
    const pasted = direct.length ? direct : Array.from(items ?? []).filter((item) => item.kind === 'file' && isMedia(item))
      .flatMap((item) => item.getAsFile() ?? []);
    if (pasted.length === 0) return;
    event.preventDefault();
    event.stopPropagation();
    if (media.current) return;
    const text = event.clipboardData.getData?.('text/plain') ?? '';
    const cleanText = pastedPromptText(text, pasted);
    if (cleanText) {
      let nextPrompt = prompt;
      if (event.target instanceof HTMLTextAreaElement) {
        const field = event.target;
        nextPrompt = (prompt.slice(0, field.selectionStart) + cleanText + prompt.slice(field.selectionEnd)).slice(0, 8192);
      } else if (!prompt.trim()) {
        nextPrompt = cleanText.slice(0, 8192);
      }
      if (nextPrompt !== prompt) setPrompt(nextPrompt);
    }
    void attach(pasted);
  }
  const id = useId();
  const preview = useMemo(() => draft.image ? `data:image/png;base64,${pngBase64(draft.image)}` : null, [draft.image]);
  const hasThread = Boolean(draft.message || preview || draft.edits.length > 0 || draft.log.length > 0 || agent.active);
  return <section className="agent-panel" aria-label="AI draft" onPaste={pasteReference}>
    <header className="agent-topbar">
      <div className="agent-header">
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
          <button type="button" className="agent-settings" onClick={onOpenSettings}>
            Settings
          </button>
        </div>
      </div>
      {model !== 'mock' && !showKey && <div className="agent-prefs-bar">
        <span>{apiKey.trim() ? 'Key saved' : 'No key'} · Reasoning: {EFFORT_LABEL[reasoningEffort]}{model === 'deepseek-flash' ? ` · Review: ${renderReview ? 'On' : 'Off'}` : ''}</span>
        <button type="button" className="agent-prefs-link" onClick={onOpenSettings}>Edit</button>
      </div>}
      {model !== 'mock' && showKey && !settingsOpen && <div className="agent-key">
        <label htmlFor={`${id}-key`}>DeepSeek API key</label>
        <input id={`${id}-key`} type="password" autoComplete="off" spellCheck={false} maxLength={256}
          placeholder="Paste your DeepSeek API key" value={apiKey} disabled={agent.active || preparing}
          onChange={(event) => onApiKeyDraft(event.target.value)} />
        <div className="agent-key-actions">
          <button type="button" disabled={agent.active || preparing} onClick={saveKey}>
            {apiKey.trim() ? 'Save key on this browser' : 'Remove saved key'}
          </button>
          <button type="button" disabled={agent.active || preparing} onClick={onOpenSettings}>AI Settings</button>
        </div>
      </div>}
    </header>

    <div className="agent-thread">
      {!hasThread ? <div className="agent-empty">
        <p className="agent-empty-title">Describe an animation or attach images/video</p>
        <p className="agent-empty-sub">Paste or drop up to 5 reference frames below. Try a starter prompt:</p>
        <div className="agent-starters">
          {STARTERS.map((text) => <button key={text} type="button" className="agent-starter"
            onClick={() => setPrompt(text)}>{text}</button>)}
        </div>
      </div> : <>
        {lastPrompt && <div className="agent-user-bubble">{lastPrompt}</div>}
        <section className="agent-review" aria-label="Draft review">
          {draft.message && <p className="agent-status" data-phase={draft.phase} role={draft.phase === 'error' ? 'alert' : 'status'}>{draft.message}</p>}
          {preview && <img className="agent-preview" src={preview} alt="Draft preview" />}
          {draft.log.length > 0 && <div className="agent-log-box">
            <div className="agent-log-header">
              <span>Step history ({draft.log.length})</span>
              {!agent.active && <button type="button" className="agent-log-clear" onClick={() => {
                setLastPrompt('');
                agent.clear();
              }}>Clear</button>}
            </div>
            <ol ref={logList} className="agent-log" aria-label="Step history">
              {draft.log.map((entry) => <li key={entry.id} data-status={entry.status}>
                <span className="agent-log-step">{entry.step !== undefined ? `#${entry.step}` : '•'}</span>
                <div className="agent-log-body">
                  <div className="agent-log-top">
                    <span className="agent-log-label">{entry.label}</span>
                    <span className="agent-log-time">{(entry.elapsedMs / 1000).toFixed(1)}s</span>
                  </div>
                  {entry.detail && <div className="agent-log-detail">{entry.detail}</div>}
                </div>
              </li>)}
            </ol>
          </div>}
          {draft.edits.length > 0 && <details className="agent-changes">
            <summary>Changes <span>{draft.edits.length}</span></summary>
            <ul>{draft.edits.map((edit, index) => <li key={index}>{edit}</li>)}</ul>
          </details>}
          {agent.active && <div className="agent-actions">
            {draft.phase === 'ready' && <button type="button" className="agent-primary" onClick={agent.accept}>Accept</button>}
            <button type="button" onClick={agent.cancel}>{draft.phase === 'ready' ? 'Reject' : 'Cancel draft'}</button>
          </div>}
        </section>
      </>}
    </div>

    <div className="agent-dock">
      <form
        className="agent-prompt"
        onSubmit={(event) => { event.preventDefault(); submitDraft(); }}
        onDragOver={(event) => { event.preventDefault(); event.stopPropagation(); if (!agent.active) setDragging(true); }}
        onDragLeave={() => setDragging(false)}
        onDrop={handleDrop}
      >
        <div className={dragging ? 'agent-composer dragging' : 'agent-composer'} data-active={agent.active}>
          <div className="agent-composer-head">
            <label htmlFor={id}>Describe an edit</label>
            {references.length > 0 && <span className="agent-frame-count">{totalFrames}/5 frames</span>}
          </div>
          {references.length > 0 && <ul className="agent-references" aria-label="References">
            {references.map((reference) => <li key={reference.id}>
              <img src={reference.frames[Math.floor(reference.frames.length / 2)]?.image} alt="" />
              <div><strong title={reference.name}>{reference.name}</strong>
                <span>{reference.frames.length === 1 ? 'Image reference' : `${reference.frames.length} video frames`}</span></div>
              <button type="button" aria-label={`Remove ${reference.name}`} disabled={agent.active || preparing}
                onClick={() => setReferences(references.filter((item) => item.id !== reference.id))}>×</button>
            </li>)}
          </ul>}
          <textarea
            id={id}
            rows={4}
            maxLength={8192}
            placeholder="Describe the motion, timing or style… (⌘/Ctrl+Enter to run)"
            value={prompt}
            readOnly={agent.active}
            onChange={(event) => setPrompt(event.target.value)}
            onKeyDown={(event: KeyboardEvent<HTMLTextAreaElement>) => {
              if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
                event.preventDefault();
                submitDraft();
              }
            }}
          />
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
            <span>Paste or drop images/video (up to 5 frames)</span>
          </div>}
        </div>
        {(preparing || notice || referenceMismatch) && <div className="agent-notice" role="status">
          {preparing ? 'Preparing reference…' : referenceMismatch ? 'Select DeepSeek Flash to use the attached references.' : notice}
        </div>}
        {!agent.active && <label className="agent-auto">
          <input type="checkbox" checked={autoApply} disabled={preparing} onChange={(event) => setAuto(event.target.checked)} />
          Auto-apply result with references
        </label>}
        {!agent.active && <button type="submit" className="agent-primary" disabled={!canGenerate}>
          {autoApply && references.length > 0 ? 'Generate & apply' : 'Generate draft'}
        </button>}
      </form>
    </div>
  </section>;
}
