import './agent-panel.css';
import {
  useEffect, useId, useRef, useState,
  type ClipboardEvent, type DragEvent, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactNode,
} from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';
import { clearChatHistory, loadChatHistory, saveChatHistory, toConversationContext, type ChatTurn } from '../core/agent-history';
import { prepareReference, type AgentModel, type AgentReference } from '../core/agent-reference';
import {
  DEFAULT_BYOK_MODELS,
  isByokMultiProvider,
  type AgentSettings,
} from '../core/agent-settings';
import type { ReferenceOverlay } from '../store/ui';
import { ChatTurnCard } from './AgentChatTurn';

const MAX_REFERENCE_FRAMES = 5;
const VIDEO_FRAMES = 4;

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
  handoff?: ReactNode;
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
  selectedNodes?: ReadonlyArray<{ id: number; name: string }>;
  onScopedPrompt?: () => void;
  referenceOverlay?: ReferenceOverlay | null;
  onReferenceOverlayChange?: (next: ReferenceOverlay | null) => void;
  onUndoSteps?: (steps: number) => void;
}

export function InspectorTabs({
  inspector, handoff, agent, preview, tab: controlledTab, onTabChange, onResizeStart, onResizeReset,
  settings, settingsOpen = false, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
  selectedNodes = [], onScopedPrompt, referenceOverlay = null, onReferenceOverlayChange, onUndoSteps,
}: InspectorTabsProps) {
  const [internalTab, setInternalTab] = useState(0);
  const [split, setSplit] = useState(false);
  const tabs = handoff ? [...TABS, 'Code'] : [...TABS];
  const rawTab = controlledTab ?? internalTab;
  const tab = rawTab < tabs.length ? rawTab : 0;
  const setTab = onTabChange ?? setInternalTab;
  const id = useId();
  const select = (index: number) => {
    if (preview && index === 1) return;
    setTab(index);
  };
  const showHandoff = Boolean(handoff) && tab === 2;
  const showAgent = !showHandoff && (split || tab === 1);
  const showDesign = !showHandoff && (split || tab === 0);
  const rootClass = split && !showHandoff
    ? 'design agent-open agent-split'
    : tab === 1 ? 'design agent-open' : 'design';
  return <div className={rootClass}>
    {showAgent && <div
      className="agent-resize"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize AI Agent panel"
      title="Drag to resize, double-click to reset"
      onPointerDown={onResizeStart}
      onDoubleClick={onResizeReset}
    />}
    <div className="bottom-tabs inspector-tabs" role="tablist" aria-label="Inspector">
      {tabs.map((label, index) => <button
        type="button" key={label} id={`${id}-tab-${index}`} role="tab" aria-selected={split && index < 2 && !showHandoff ? true : tab === index}
        aria-controls={`${id}-panel-${index}`} tabIndex={tab === index ? 0 : -1} disabled={preview && index === 1} onClick={() => select(index)}
        onKeyDown={(event) => {
          if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
          event.preventDefault();
          event.stopPropagation();
          let next = index;
          if (event.key === 'Home') next = 0;
          else if (event.key === 'End') next = tabs.length - 1;
          else next = (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
          if (preview && next === 1) next = event.key === 'ArrowRight' ? (next + 1) % tabs.length : 0;
          select(next);
          document.getElementById(`${id}-tab-${next}`)?.focus();
        }}
      >
        {label}
        {index === 1 && agent.active && <span className="agent-tab-dot" aria-label="Active draft" />}
      </button>)}
      <button
        type="button"
        className="inspector-split-toggle"
        aria-pressed={split}
        disabled={preview || showHandoff}
        title="Toggle side-by-side Design and AI Agent panes"
        onClick={() => setSplit((current) => !current)}
      >{split ? 'Single' : 'Split'}</button>
    </div>
    <div className={split && !showHandoff ? 'inspector-panes split' : 'inspector-panes'}>
      <div id={`${id}-panel-0`} role="tabpanel" hidden={!showDesign}
        className="design-tabpanel"
        aria-labelledby={`${id}-tab-0`} tabIndex={showDesign ? 0 : undefined}
        inert={agent.active || undefined}>
        {showDesign && inspector}
      </div>
      <div id={`${id}-panel-1`} role="tabpanel" hidden={!showAgent}
        className="agent-tabpanel"
        aria-labelledby={`${id}-tab-1`}
        inert={preview || undefined}>
        {(showAgent || agent.active) && <AgentPanel
          agent={agent}
          settings={settings}
          settingsOpen={settingsOpen}
          onOpenSettings={onOpenSettings}
          onModelChange={onModelChange}
          onApiKeyDraft={onApiKeyDraft}
          onApiKeyCommit={onApiKeyCommit}
          onAutoApplyChange={onAutoApplyChange}
          selectedNodes={selectedNodes}
          onScopedPrompt={onScopedPrompt}
          referenceOverlay={referenceOverlay}
          onReferenceOverlayChange={onReferenceOverlayChange}
          onUndoSteps={onUndoSteps}
        />}
      </div>
      {handoff && (
        <div id={`${id}-panel-2`} role="tabpanel" hidden={!showHandoff}
          className="handoff-tabpanel"
          aria-labelledby={`${id}-tab-2`} tabIndex={showHandoff ? 0 : undefined}>
          {showHandoff && handoff}
        </div>
      )}
    </div>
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
  selectedNodes: ReadonlyArray<{ id: number; name: string }>;
  onScopedPrompt?: () => void;
  referenceOverlay: ReferenceOverlay | null;
  onReferenceOverlayChange?: (next: ReferenceOverlay | null) => void;
  onUndoSteps?: (steps: number) => void;
}

const EFFORT_LABEL = { none: 'Off', low: 'Low', high: 'High', max: 'Max' } as const;

function AgentPanel({
  agent, settings, settingsOpen, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
  selectedNodes, onScopedPrompt, referenceOverlay, onReferenceOverlayChange, onUndoSteps,
}: AgentPanelProps) {
  const [prompt, setPrompt] = useState('');
  const [scopeSelection, setScopeSelection] = useState(false);
  const promptInput = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (!onScopedPrompt) return;
    setScopeSelection(true);
    promptInput.current?.focus();
    onScopedPrompt();
  }, [onScopedPrompt]);
  const [appliedStack, setAppliedStack] = useState<string[]>([]);
  const [turns, setTurns] = useState<ChatTurn[]>(loadChatHistory);
  const [showKey, setShowKey] = useState(() => !settings.apiKey.trim());
  const picker = useRef<HTMLInputElement>(null);
  const threadRef = useRef<HTMLDivElement>(null);
  const nextRefId = useRef(1);
  const pendingTurnId = useRef<string | null>(null);
  const runTurnMap = useRef(new Map<number, string>());
  const nextTurnSeq = useRef(1);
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
    if (!draft.runId) return;
    let turnId = runTurnMap.current.get(draft.runId);
    if (!turnId && pendingTurnId.current) {
      turnId = pendingTurnId.current;
      pendingTurnId.current = null;
      runTurnMap.current.set(draft.runId, turnId);
    }
    if (!turnId) return;
    const preview = draft.image ? `data:image/png;base64,${pngBase64(draft.image)}` : undefined;
    const beforePreview = draft.beforeImage ? `data:image/png;base64,${pngBase64(draft.beforeImage)}` : undefined;
    setTurns((current) => {
      const idx = current.findIndex((item) => item.id === turnId);
      if (idx < 0) return current;
      const old = current[idx]!;
      const nextTurn: ChatTurn = {
        ...old,
        status: draft.outcome === 'idle' ? old.status : draft.outcome,
        message: draft.message,
        edits: [...draft.edits],
        log: [...draft.log],
        preview: preview ?? (draft.edits.length > 0 && draft.phase === 'running' ? undefined : old.preview),
        beforePreview: beforePreview ?? old.beforePreview,
        streamText: draft.streamText ?? old.streamText,
        usage: draft.usage ?? old.usage,
      };
      const updated = [...current.slice(0, idx), nextTurn, ...current.slice(idx + 1)];
      if (draft.outcome === 'applied' || draft.outcome === 'discarded' || draft.outcome === 'error') {
        saveChatHistory(updated);
      }
      return updated;
    });
    if (draft.outcome === 'applied') {
      setAppliedStack((stack) => (stack.includes(turnId!) ? stack : [...stack, turnId!]));
    }
  }, [draft]);
  useEffect(() => {
    if (threadRef.current) {
      threadRef.current.scrollTop = threadRef.current.scrollHeight;
    }
  }, [turns.length, draft.log.length]);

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
  const referenceMismatch = model === 'deepseek-v4-pro' && references.length > 0;
  const needsCustomBase = model === 'openai-compatible' && !settings.customBaseUrl?.trim();
  const canGenerate = !!prompt.trim() && !preparing && !referenceMismatch && !needsCustomBase && (model === 'mock' || !!apiKey.trim());

  function submitDraft() {
    if (!canGenerate || agent.active) return;
    const trimmedPrompt = prompt.trim();
    const scopedPrompt = scopeSelection && selectedNodes.length > 0
      ? `[Scope strictly to selected node IDs: ${selectedNodes.map((n) => `${n.id} (${n.name})`).join(', ')}]\n${trimmedPrompt}`
      : trimmedPrompt;
    const history = model === 'mock' ? undefined : toConversationContext(turns);
    const turnId = `turn-${Date.now()}-${nextTurnSeq.current++}`;
    pendingTurnId.current = turnId;
    setTurns((current) => [...current, {
      id: turnId,
      prompt: trimmedPrompt,
      attachments: references.map((ref) => ref.name),
      model,
      status: 'running',
      message: 'Preparing draft…',
      edits: [],
      log: [],
      createdAt: Date.now(),
    }]);
    const resolvedByok = isByokMultiProvider(model);
    agent.start(scopedPrompt, model === 'mock' ? undefined : {
      ...(resolvedByok ? { provider: model } : {}),
      model: resolvedByok ? (settings.customModel?.trim() || DEFAULT_BYOK_MODELS[model] || 'gpt-4.1') : model,
      apiKey: apiKey.trim(),
      ...(model === 'openai-compatible' && settings.customBaseUrl?.trim() ? { baseUrl: settings.customBaseUrl.trim() } : {}),
      references: references.flatMap(({ frames }) => frames),
      reasoningEffort,
      renderReview: model === 'deepseek-flash' || resolvedByok ? renderReview : undefined,
      history,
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
  const hasThread = turns.length > 0;
  function clearHistory() {
    pendingTurnId.current = null;
    runTurnMap.current.clear();
    setTurns([]);
    clearChatHistory();
    agent.clear();
  }
  return <section className="agent-panel" aria-label="AI draft" onPaste={pasteReference}>
    <header className="agent-topbar">
      <div className="agent-header">
        <div className="agent-title-row">
          <h2>Create animation</h2>
          {hasThread && !agent.active && (
            <button type="button" className="agent-log-clear" onClick={clearHistory}>Clear</button>
          )}
        </div>
        <div className="agent-model-row">
          <select aria-label="AI model" value={model} disabled={agent.active || preparing} onChange={(event) => {
            selectModel(event.currentTarget.value as AgentModel);
            event.currentTarget.blur();
          }}>
            <option value="mock">Offline demo</option>
            <option value="deepseek-flash">DeepSeek Flash</option>
            <option value="deepseek-v4-pro">DeepSeek V4 Pro</option>
            <option value="openai">OpenAI (BYOK)</option>
            <option value="anthropic">Anthropic Claude (BYOK)</option>
            <option value="gemini">Google Gemini (BYOK)</option>
            <option value="openai-compatible">Custom OpenAI-compatible</option>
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

    {hasThread && <div ref={threadRef} className="agent-thread">
      {turns.map((turn, index) => {
        const stackIdx = appliedStack.indexOf(turn.id);
        const canRestore = stackIdx >= 0 && Boolean(onUndoSteps);
        return (
          <ChatTurnCard
            key={turn.id}
            turn={turn}
            isLatest={index === turns.length - 1}
            active={agent.active}
            onAccept={agent.accept}
            onCancel={agent.cancel}
            onRestore={canRestore ? () => {
              const steps = appliedStack.length - stackIdx;
              onUndoSteps?.(steps);
              setAppliedStack((s) => s.slice(0, stackIdx));
            } : undefined}
          />
        );
      })}
    </div>}

    <div className={hasThread ? 'agent-dock' : 'agent-dock idle'}>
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
            {references.map((reference) => {
              const thumb = reference.frames[Math.floor(reference.frames.length / 2)]?.image ?? '';
              const pinned = Boolean(referenceOverlay && referenceOverlay.url === thumb);
              return <li key={reference.id}>
                <img src={thumb} alt="" />
                <div><strong title={reference.name}>{reference.name}</strong>
                  <span>{reference.frames.length === 1 ? 'Image reference' : `${reference.frames.length} video frames`}</span></div>
                {onReferenceOverlayChange && thumb && (
                  <button
                    type="button"
                    aria-pressed={pinned}
                    title={pinned ? 'Unpin canvas reference overlay' : 'Pin as translucent canvas trace overlay'}
                    onClick={() => onReferenceOverlayChange(
                      pinned ? null : { url: thumb, name: reference.name, opacity: 0.35, visible: true },
                    )}
                  >{pinned ? 'Unpin' : 'Pin'}</button>
                )}
                <button type="button" aria-label={`Remove ${reference.name}`} disabled={agent.active || preparing}
                  onClick={() => {
                    if (pinned) onReferenceOverlayChange?.(null);
                    setReferences(references.filter((item) => item.id !== reference.id));
                  }}>×</button>
              </li>;
            })}
          </ul>}
          {referenceOverlay && onReferenceOverlayChange && (
            <div className="agent-overlay-bar" aria-label="Canvas reference overlay controls">
              <span>Overlay: {referenceOverlay.name}</span>
              <input
                type="range"
                aria-label="Reference overlay opacity"
                min={0}
                max={100}
                value={Math.round(referenceOverlay.opacity * 100)}
                onChange={(e) => onReferenceOverlayChange({
                  ...referenceOverlay, opacity: Number(e.currentTarget.value) / 100,
                })}
              />
              <button
                type="button"
                onClick={() => onReferenceOverlayChange({ ...referenceOverlay, visible: !referenceOverlay.visible })}
              >{referenceOverlay.visible ? 'Hide' : 'Show'}</button>
            </div>
          )}
          {selectedNodes.length > 0 && !agent.active && (
            <label className="agent-scope-pill">
              <input
                type="checkbox"
                checked={scopeSelection}
                onChange={(e) => setScopeSelection(e.currentTarget.checked)}
              />
              <span>
                Scope to selection: {selectedNodes[0]!.name}
                {selectedNodes.length > 1 ? ` (+${selectedNodes.length - 1})` : ''}
              </span>
            </label>
          )}
          <textarea
            ref={promptInput}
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
