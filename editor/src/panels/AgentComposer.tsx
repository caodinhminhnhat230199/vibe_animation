import { useRef, type DragEvent, type KeyboardEvent, type RefObject } from 'react';
import type { AgentModel, AgentReference } from '../core/agent-reference';
import type { ReferenceOverlay } from '../store/ui';
import type { LocalAgentState, LocalModelChoice, LocalPick } from '../core/local-agents';
import { AgentModelMenu } from './AgentModelMenu';

export interface AttachedReference extends AgentReference { id: number }

/** The gateway accepts prompts up to this many characters. */
export const MAX_PROMPT_CHARS = 8192;
/** The field takes more so a long paste is shown and refused visibly instead of being cut. */
const MAX_PROMPT_INPUT = 65_536;

interface AgentComposerProps {
  id: string;
  promptRef: RefObject<HTMLTextAreaElement | null>;
  prompt: string;
  onPromptChange: (value: string) => void;
  model: AgentModel;
  onModelChange: (model: AgentModel, pick?: LocalPick) => void;
  localModels: LocalModelChoice;
  localAgents: readonly LocalAgentState[] | null | undefined;
  references: readonly AttachedReference[];
  onAttach: (files: File[]) => void;
  onRemoveReference: (reference: AttachedReference, pinned: boolean) => void;
  onViewReference: (reference: AttachedReference) => void;
  referenceOverlay: ReferenceOverlay | null;
  onReferenceOverlayChange?: (next: ReferenceOverlay | null) => void;
  selectedNodes: ReadonlyArray<{ id: number; name: string }>;
  scopeSelection: boolean;
  onScopeSelectionChange: (value: boolean) => void;
  autoApply: boolean;
  onAutoApplyChange: (value: boolean) => void;
  active: boolean;
  /** The agent waits for an answer: the field takes it while the draft stays open. */
  asking: boolean;
  awaitingReview: boolean;
  preparing: boolean;
  dragging: boolean;
  onDraggingChange: (value: boolean) => void;
  onDrop: (event: DragEvent<HTMLFormElement>) => void;
  canGenerate: boolean;
  notice: string;
  onSubmit: () => void;
  onCancel: () => void;
  /** Reasoning and review settings in a few words; empty for the offline demo. */
  settingsSummary: string;
  onOpenSettings: () => void;
  /** Starts a new chat; absent while the thread is empty or a draft runs. */
  onNewChat?: () => void;
  enhance?: { enhancing: boolean; unavailable: string; enhance: () => void; cancel: () => void; undo?: () => void };
}

/** Chat composer: attachments above an auto-growing prompt, tools and send/stop below. */
export function AgentComposer({
  id, promptRef, prompt, onPromptChange, model, onModelChange, localModels, localAgents, references, onAttach, onRemoveReference, onViewReference,
  referenceOverlay, onReferenceOverlayChange, selectedNodes, scopeSelection, onScopeSelectionChange,
  autoApply, onAutoApplyChange, active, asking, awaitingReview, preparing, dragging, onDraggingChange, onDrop, canGenerate, notice,
  onSubmit, onCancel, settingsSummary, onOpenSettings, onNewChat, enhance,
}: AgentComposerProps) {
  const picker = useRef<HTMLInputElement>(null);
  const totalFrames = references.reduce((sum, ref) => sum + ref.frames.length, 0);
  const hasFlatArt = references.some((ref) => ref.frames.some((frame) =>
    frame.time === undefined && frame.format !== 'svg' && frame.kind === 'flat'));
  const hasSmallImage = references.some((ref) => ref.frames.some((frame) =>
    frame.time === undefined && frame.format !== 'svg'
    && frame.subjectSize !== undefined && Math.max(frame.subjectSize[0], frame.subjectSize[1]) < 512));
  const sendLabel = asking ? 'Send answer' : active ? 'Send to the working agent' : autoApply && references.length > 0 ? 'Generate & apply' : 'Generate draft';
  return <form
    className="agent-prompt"
    onSubmit={(event) => { event.preventDefault(); onSubmit(); }}
    onDragOver={(event) => { event.preventDefault(); event.stopPropagation(); if (!active) onDraggingChange(true); }}
    onDragLeave={() => onDraggingChange(false)}
    onDrop={onDrop}
  >
    {notice && <div className="agent-notice" role="status">{notice}</div>}
    {enhance?.undo && !enhance.enhancing && !active && <div className="agent-notice agent-enhanced" role="status">
      Prompt enhanced. Review it, edit anything, then send.
      <button type="button" className="agent-link" aria-label="Undo enhance" onClick={enhance.undo}>Undo</button>
    </div>}
    <div className={dragging ? 'agent-composer dragging' : 'agent-composer'} data-active={active}>
      {references.length > 0 && <div className="agent-attachments">
        <ul className="agent-references" aria-label="References">
          {references.map((reference) => {
            const thumb = reference.frames[Math.floor(reference.frames.length / 2)]?.image ?? '';
            const pinned = Boolean(referenceOverlay && referenceOverlay.url === thumb);
            return <li key={reference.id}>
              <button type="button" className="agent-ref-view" aria-label={`View ${reference.name}`} title="View full size"
                onClick={() => onViewReference(reference)}>
                <img src={thumb} alt="" />
                <span className="agent-ref-name">{reference.name}</span>
              </button>
              {reference.frames.length > 1 && <span className="agent-ref-meta">{reference.frames.length} frames</span>}
              {onReferenceOverlayChange && thumb && (
                <button
                  type="button"
                  className="agent-ref-pin"
                  aria-pressed={pinned}
                  title={pinned ? 'Unpin canvas reference overlay' : 'Pin as translucent canvas trace overlay'}
                  onClick={() => onReferenceOverlayChange(
                    pinned ? null : { url: thumb, name: reference.name, opacity: 0.35, visible: true },
                  )}
                >{pinned ? 'Unpin' : 'Pin'}</button>
              )}
              <button type="button" className="agent-ref-remove" aria-label={`Remove ${reference.name}`}
                disabled={active || preparing} onClick={() => onRemoveReference(reference, pinned)}>×</button>
            </li>;
          })}
        </ul>
        <div className="agent-attachments-meta">
          <span>{totalFrames}/5 frames</span>
          {!active && <label className="agent-auto">
            <input type="checkbox" checked={autoApply} disabled={preparing}
              onChange={(event) => onAutoApplyChange(event.target.checked)} />
            Auto-apply result with references
          </label>}
        </div>
        {hasFlatArt && <div className="agent-notice" role="status">Have the SVG? Attach it for a sharp result.</div>}
        {hasSmallImage && <div className="agent-notice" role="status">Small reference (under 512 px): scaling it up may look blurry.</div>}
      </div>}
      {referenceOverlay && onReferenceOverlayChange && (
        <div className="agent-overlay-bar" aria-label="Canvas reference overlay controls">
          <span title={referenceOverlay.name}>Overlay</span>
          <input
            type="range"
            aria-label="Reference overlay opacity"
            min={0}
            max={100}
            value={Math.round(referenceOverlay.opacity * 100)}
            onChange={(e) => onReferenceOverlayChange({ ...referenceOverlay, opacity: Number(e.currentTarget.value) / 100 })}
          />
          <button
            type="button"
            className="agent-chip"
            onClick={() => onReferenceOverlayChange({ ...referenceOverlay, visible: !referenceOverlay.visible })}
          >{referenceOverlay.visible ? 'Hide' : 'Show'}</button>
        </div>
      )}
      <textarea
        ref={promptRef}
        id={id}
        aria-label="Describe an edit"
        rows={2}
        maxLength={MAX_PROMPT_INPUT}
        placeholder={asking ? 'Type your answer…' : awaitingReview ? 'Accept or reject the draft to continue' : active ? 'Add something while the agent works…' : 'Describe an animation or edit…'}
        value={prompt}
        readOnly={awaitingReview || enhance?.enhancing}
        onChange={(event) => onPromptChange(event.target.value)}
        onKeyDown={(event: KeyboardEvent<HTMLTextAreaElement>) => {
          if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
          event.preventDefault();
          onSubmit();
        }}
      />
      <div className="agent-composer-bar">
        <input ref={picker} aria-label="Reference image or video" type="file" hidden multiple
          accept="image/jpeg,image/png,image/svg+xml,.svg,video/*" onChange={(event) => {
            const files = Array.from(event.currentTarget.files ?? []);
            event.currentTarget.value = '';
            if (files.length) onAttach(files);
          }} />
        <button type="button" className="agent-icon-button" aria-label="Attach"
          title="Attach images or a video (or paste / drop them)"
          disabled={active || preparing} onClick={() => picker.current?.click()}>
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          </svg>
        </button>
        {enhance && <button type="button" className="agent-icon-button agent-enhance" data-busy={enhance.enhancing || undefined}
          aria-label={enhance.enhancing ? 'Stop enhancing' : 'Enhance prompt'}
          title={enhance.enhancing ? 'Stop enhancing'
            : enhance.unavailable || 'Rewrite the prompt into a detailed brief with the selected model, to review before sending'}
          disabled={active || preparing || (!enhance.enhancing && (!prompt.trim() || Boolean(enhance.unavailable)))}
          onClick={enhance.enhancing ? enhance.cancel : enhance.enhance}>
          <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
            <path d="M6.5 2.5 7.6 5.4 10.5 6.5 7.6 7.6 6.5 10.5 5.4 7.6 2.5 6.5 5.4 5.4ZM11.5 8.5l.6 1.4 1.4.6-1.4.6-.6 1.4-.6-1.4-1.4-.6 1.4-.6Z"
              fill="currentColor" />
          </svg>
          {enhance.enhancing && <span>Enhancing…</span>}
        </button>}
        <AgentModelMenu model={model} localModels={localModels} agents={localAgents}
          disabled={active || preparing} onChange={onModelChange} onOpenSettings={onOpenSettings} />
        <button type="button" className="agent-settings-chip" onClick={onOpenSettings}
          aria-label={settingsSummary ? `AI settings: ${settingsSummary}` : 'AI settings'}
          title={settingsSummary ? `Reasoning ${settingsSummary} (AI settings)` : 'AI settings'}>
          <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
            <path d="M8 10.2a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4Z M13 8.6V7.4l-1.5-.4-.4-1 .8-1.3-.9-.9-1.3.8-1-.4L8.6 3H7.4l-.4 1.5-1 .4-1.3-.8-.9.9.8 1.3-.4 1L3 7.4v1.2l1.5.4.4 1-.8 1.3.9.9 1.3-.8 1 .4.4 1.5h1.2l.4-1.5 1-.4 1.3.8.9-.9-.8-1.3.4-1Z"
              fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinejoin="round" />
          </svg>
          {settingsSummary && <span>{settingsSummary}</span>}
        </button>
        {selectedNodes.length > 0 && !active && (
          <label className="agent-scope-pill" title="Limit the edit to the selected layers">
            <input type="checkbox" checked={scopeSelection}
              onChange={(e) => onScopeSelectionChange(e.currentTarget.checked)} />
            <span>
              Scope to selection: {selectedNodes[0]!.name}
              {selectedNodes.length > 1 ? ` (+${selectedNodes.length - 1})` : ''}
            </span>
          </label>
        )}
        <span className="agent-bar-spacer" />
        {onNewChat && (
          <button type="button" className="agent-icon-button" aria-label="New chat" title="Start a new chat" onClick={onNewChat}>
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <path d="M13 8.5V12a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 12V5a1.5 1.5 0 0 1 1.5-1.5H8M10.5 3.5l2 2L8 10H6V8l4.5-4.5Z"
                fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </button>
        )}
        {active
          && <button type="button" className="agent-send stop" aria-label="Stop" title={awaitingReview ? 'Discard the draft' : 'Stop and review what is drawn so far (Esc discards it)'}
            onClick={onCancel}>
            <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><rect x="3" y="3" width="10" height="10" rx="2" fill="currentColor" /></svg>
          </button>}
        {!awaitingReview
          && <button type="submit" className="agent-send" aria-label={sendLabel} title={`${sendLabel} (Enter)`}
            disabled={!canGenerate}>
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" fill="none" stroke="currentColor" strokeWidth="1.8"
                strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </button>}
      </div>
    </div>
    <p className="agent-hint">Enter to send · Shift+Enter for a new line · paste or drop images and video</p>
  </form>;
}
