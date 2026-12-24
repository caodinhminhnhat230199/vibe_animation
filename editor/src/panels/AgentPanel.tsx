import './agent-panel.css';
import { useEffect, useId, useRef, useState, type ClipboardEvent, type DragEvent } from 'react';
import type { useAgentDraft } from '../app/agent-draft';
import { pngBase64 } from '../core/agent-client';
import { clearChatHistory, loadChatHistory, saveChatHistory, toConversationContext, type ChatTurn } from '../core/agent-history';
import { base64Bytes, prepareReference, type AgentModel, type AgentReference } from '../core/agent-reference';
import { isLocalModel, type AgentSettings } from '../core/agent-settings';
import { fetchLocalAgents, loadLocalModels, saveLocalModel, type LocalAgentState, type LocalPick } from '../core/local-agents';
import { myStyle, styleForAgent } from '../core/my-style';
import { useStore } from '../store/store';
import type { ReferenceOverlay } from '../store/ui';
import { ChatTurnCard } from './AgentChatTurn';
import { ReferenceViewer } from './ReferenceViewer';
import { usePromptEnhance } from './use-prompt-enhance';
import { AgentComposer, MAX_PROMPT_CHARS, type AttachedReference } from './AgentComposer';

const MAX_REFERENCE_FRAMES = 5;
const VIDEO_FRAMES = 4;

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

export type Agent = ReturnType<typeof useAgentDraft>;
export interface AgentPanelProps {
  agent: Agent;
  settings: AgentSettings;
  settingsOpen: boolean;
  onOpenSettings: () => void;
  onModelChange: (model: AgentModel) => void;
  onApiKeyDraft: (value: string) => void;
  onApiKeyCommit: (value: string) => string;
  onAutoApplyChange: (value: boolean) => void;
  selectedNodes: ReadonlyArray<{ id: number; name: string }>;
  /** The open document in a sentence or two, for prompt enhancement. */
  describeDocument?: () => string;
  analyzeReference?: (source: Uint8Array) => { analysis?: string; flatArt?: boolean };
  onScopedPrompt?: () => void;
  referenceOverlay: ReferenceOverlay | null;
  onReferenceOverlayChange?: (next: ReferenceOverlay | null) => void;
  onUndoSteps?: (steps: number) => void;
  chatKey: string;
}

const EFFORT_LABEL = { none: 'Off', low: 'Low', high: 'High', max: 'Max' } as const;

export function AgentPanel({
  agent, settings, settingsOpen, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
  selectedNodes, describeDocument, analyzeReference, onScopedPrompt, referenceOverlay, onReferenceOverlayChange, onUndoSteps, chatKey,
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
  const [turns, setTurns] = useState<ChatTurn[]>(() => loadChatHistory(chatKey));
  // The references each turn was sent with, for Retry (kept in memory only: they are too big to store).
  const turnReferences = useRef(new Map<string, AttachedReference[]>());
  const [showKey, setShowKey] = useState(() => !settings.apiKey.trim());
  const threadRef = useRef<HTMLDivElement>(null);
  const nextRefId = useRef(1);
  const pendingTurnId = useRef<string | null>(null);
  const runTurnMap = useRef(new Map<number, string>());
  const nextTurnSeq = useRef(1);
  const [references, setReferences] = useState<AttachedReference[]>([]);
  const [preparing, setPreparing] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [notice, setNotice] = useState('');
  const [viewing, setViewing] = useState<AgentReference | null>(null);
  const media = useRef<AbortController | null>(null);
  const { draft, notes, takeUnread } = agent;
  const { model, apiKey, autoApply, reasoningEffort, renderReview, qualityMode, gatewayUrl } = settings;
  const [localModels, setLocalModels] = useState(loadLocalModels);
  const [localAgents, setLocalAgents] = useState<LocalAgentState[] | null>();
  useEffect(() => {
    // Asked again whenever AI Settings closes: the user may have just signed in there.
    if (settingsOpen) return;
    const controller = new AbortController();
    void fetchLocalAgents(gatewayUrl, fetch, controller.signal).then((next) => {
      if (!controller.signal.aborted) setLocalAgents(next);
    });
    return () => controller.abort();
  }, [gatewayUrl, settingsOpen]);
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
    const variants = draft.variants?.map(({ title, image }) => ({ title, preview: `data:image/png;base64,${pngBase64(image)}` }));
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
        checklist: draft.checklist ?? old.checklist,
        questions: draft.questions ?? old.questions,
        reply: draft.reply ?? old.reply,
        notes: notes.length > 0 ? notes.map(({ text }) => text) : old.notes,
        variants,
        variant: draft.variant,
      };
      const updated = [...current.slice(0, idx), nextTurn, ...current.slice(idx + 1)];
      if (draft.outcome === 'applied' || draft.outcome === 'discarded' || draft.outcome === 'answered' || draft.outcome === 'error') {
        saveChatHistory(updated, chatKey);
      }
      return updated;
    });
    if (draft.outcome === 'applied') {
      setAppliedStack((stack) => (stack.includes(turnId!) ? stack : [...stack, turnId!]));
    }
  }, [draft, notes, chatKey]);
  // A message the run ended without reading goes back to the field.
  useEffect(() => {
    if (draft.phase === 'running') return;
    const unread = takeUnread();
    if (unread.length === 0) return;
    const turnId = runTurnMap.current.get(draft.runId!);
    setTurns((current) => current.map((turn) => (turn.id === turnId ? { ...turn, notes: turn.notes?.filter((text) => !unread.includes(text)) } : turn)));
    setPrompt((current) => [...unread, current].filter((text) => text.trim()).join('\n\n'));
    setNotice('The agent finished before it read your message. Send it again to continue.');
  }, [draft.phase, draft.runId, takeUnread]);
  // Follow the latest message as it grows: new steps, preview, Accept/Reject.
  useEffect(() => {
    if (threadRef.current) {
      threadRef.current.scrollTop = threadRef.current.scrollHeight;
    }
  }, [turns]);

  function setAuto(value: boolean) {
    try { onAutoApplyChange(value); } catch { setNotice('Could not save the automatic-run setting.'); }
  }
  function selectModel(next: AgentModel, pick?: LocalPick) {
    try { onModelChange(next); } catch { setNotice('Could not save the model on this browser.'); }
    if (isLocalModel(next) && pick) setLocalModels((choice) => saveLocalModel(choice, next, pick));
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
      for (const file of files) {
        const prepared = await prepareReference(file, next.signal);
        if (analyzeReference) {
          prepared.frames = prepared.frames.map((frame) => {
            if (frame.time !== undefined || frame.format === 'svg') return frame;
            try {
              const { analysis, flatArt } = analyzeReference(frame.source ?? base64Bytes(frame.image));
              return {
                ...frame,
                ...(analysis ? { analysis } : {}),
                ...(flatArt ? { kind: 'flat' as const } : {}),
              };
            } catch {
              return frame;
            }
          });
        }
        ready.push(prepared);
      }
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
        // DeepSeek V4 Pro and the offline demo read no images.
        if (model === 'deepseek-v4-pro' || model === 'mock') selectModel('deepseek-flash');
        if (exceeded) setNotice('Attach up to 5 reference frames (up to 5 images, or 1 video and 1 image).');
      }
    } catch (error) {
      if (!next.signal.aborted) setNotice(error instanceof Error ? error.message : 'Could not read the reference.');
    } finally {
      media.current = null;
      if (!next.signal.aborted) setPreparing(false);
    }
  }

  const referenceMismatch = model === 'deepseek-v4-pro' && references.length > 0;
  const style = useStore(myStyle, styleForAgent);
  const limit = MAX_PROMPT_CHARS - (model === 'mock' ? 0 : style.length);
  const tooLong = prompt.length > limit;
  const local = isLocalModel(model);
  const keyReady = model === 'mock' || local || !!apiKey.trim();
  const canAnswer = agent.asking && !!prompt.trim() && !tooLong;
  const canNote = draft.phase === 'running' && !agent.asking && !!prompt.trim() && !tooLong;
  const canGenerate = !!prompt.trim() && !tooLong && !preparing && !referenceMismatch && keyReady;

  const canResend = !preparing && keyReady;

  const enhancer = usePromptEnhance({
    prompt, setPrompt, setNotice, model, localModels, apiKey, gatewayUrl,
    context: () => [
      describeDocument?.() ?? '',
      style.trim(),
      references.length ? `Attached references: ${references.map(({ name, frames }) =>
        (frames[0]?.format === 'svg' ? `${name} (SVG)` : name)).join(', ')}.` : '',
      scopeSelection && selectedNodes.length ? `Edit only the selected layers: ${selectedNodes.map(({ name }) => name).join(', ')}.` : '',
    ].filter(Boolean).join(' '),
  });

  function submitDraft() {
    if (canAnswer) {
      agent.answer(prompt);
      setPrompt('');
      return;
    }
    if (canNote) {
      agent.note(prompt);
      setPrompt('');
      return;
    }
    if (!canGenerate || agent.active || enhancer.enhancing) return;
    setNotice('');
    enhancer.sent();
    send(prompt.trim(), references);
    // Like a chat: the sent message and its attachments move into the thread.
    setPrompt('');
    setReferences([]);
  }

  /**
   * Sends the turn's prompt again with the references it had. When it cannot go as is (references gone after a
   * reload, no key yet), the prompt goes back to the composer instead.
   */
  function retry(turn: ChatTurn) {
    if (agent.active) return;
    const kept = turnReferences.current.get(turn.id) ?? [];
    if (!canResend || turn.attachments.length > kept.length || (model === 'deepseek-v4-pro' && kept.length > 0)) {
      setPrompt(turn.prompt);
      setNotice(turn.attachments.length > kept.length ? 'Attach the references again, then send.' : '');
      promptInput.current?.focus();
      return;
    }
    send(turn.prompt, kept);
  }

  function send(trimmedPrompt: string, references: AttachedReference[]) {
    const scopedPrompt = scopeSelection && selectedNodes.length > 0
      ? `[Scope strictly to selected node IDs: ${selectedNodes.map((n) => `${n.id} (${n.name})`).join(', ')}]\n${trimmedPrompt}`
      : trimmedPrompt;
    const history = model === 'mock' ? undefined : toConversationContext(turns);
    const turnId = `turn-${Date.now()}-${nextTurnSeq.current++}`;
    pendingTurnId.current = turnId;
    if (references.length > 0) turnReferences.current.set(turnId, references);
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
    agent.start(model === 'mock' ? scopedPrompt : style + scopedPrompt, model === 'mock' ? undefined : local ? {
      local: model, model: localModels[model]?.model ?? '', effort: localModels[model]?.effort,
      ...(qualityMode && { qualityMode: true }), apiKey: '',
      references: references.flatMap(({ frames }) => frames),
      history,
    } : {
      model, apiKey: apiKey.trim(), reasoningEffort,
      references: references.flatMap(({ frames }) => frames),
      renderReview: model === 'deepseek-flash' ? renderReview : undefined,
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
        nextPrompt = prompt.slice(0, field.selectionStart) + cleanText + prompt.slice(field.selectionEnd);
      } else if (!prompt.trim()) {
        nextPrompt = cleanText;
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
    turnReferences.current.clear();
    setTurns([]);
    clearChatHistory(chatKey);
    agent.clear();
  }
  const review = `Review ${renderReview ? 'on' : 'off'}`;
  const effortSummary = model === 'mock' || local ? ''
    : `${EFFORT_LABEL[reasoningEffort]}${model === 'deepseek-flash' ? ` · ${review}` : ''}`;
  const blocker = preparing ? 'Preparing reference…'
    : referenceMismatch ? 'Select DeepSeek Flash to use the attached references.'
    : tooLong ? `The prompt is ${prompt.length.toLocaleString('en-US')} characters; the limit is ${limit.toLocaleString('en-US')}. Shorten it to send.`
    : notice;
  return <section className="agent-panel" aria-label="AI draft" onPaste={pasteReference}>
    <div ref={threadRef} className={hasThread ? 'agent-thread' : 'agent-thread empty'}>
      {hasThread ? turns.map((turn, index) => {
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
            onPick={agent.pick}
            onAnswer={(answer) => { agent.answer(answer); promptInput.current?.focus(); }}
            onRetry={agent.active ? undefined : () => retry(turn)}
            onViewAttachment={turnReferences.current.has(turn.id)
              ? (at) => { const kept = turnReferences.current.get(turn.id)?.[at]; if (kept) setViewing(kept); } : undefined}
            onRestore={canRestore ? () => {
              const steps = appliedStack.length - stackIdx;
              onUndoSteps?.(steps);
              setAppliedStack((s) => s.slice(0, stackIdx));
            } : undefined}
          />
        );
      }) : <div className="agent-empty">
        <h2>What should we animate?</h2>
        <p>Describe a motion, an edit or a style. Attach images or a short video as a reference. Each run creates a draft you can accept or reject.</p>
      </div>}
    </div>

    <div className="agent-dock">
      {model.startsWith('deepseek') && showKey && !settingsOpen && <div className="agent-key">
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
      <AgentComposer
        id={id}
        promptRef={promptInput}
        prompt={prompt}
        onPromptChange={setPrompt}
        model={model}
        onModelChange={selectModel}
        localModels={localModels}
        localAgents={localAgents}
        references={references}
        onAttach={(files) => void attach(files)}
        onViewReference={setViewing}
        onRemoveReference={(reference, pinned) => {
          if (pinned) onReferenceOverlayChange?.(null);
          setReferences((current) => current.filter((item) => item.id !== reference.id));
        }}
        referenceOverlay={referenceOverlay}
        onReferenceOverlayChange={onReferenceOverlayChange}
        selectedNodes={selectedNodes}
        scopeSelection={scopeSelection}
        onScopeSelectionChange={setScopeSelection}
        autoApply={autoApply}
        onAutoApplyChange={setAuto}
        active={agent.active}
        awaitingReview={draft.phase === 'ready'}
        preparing={preparing}
        dragging={dragging}
        onDraggingChange={setDragging}
        onDrop={handleDrop}
        asking={agent.asking}
        canGenerate={agent.asking ? canAnswer : agent.active ? canNote : canGenerate}
        notice={blocker}
        onSubmit={submitDraft}
        onCancel={agent.stop}
        settingsSummary={effortSummary}
        onOpenSettings={onOpenSettings}
        onNewChat={hasThread && !agent.active ? clearHistory : undefined}
        enhance={enhancer}
      />
    </div>
    {viewing && <ReferenceViewer reference={viewing} onClose={() => setViewing(null)} />}
  </section>;
}
