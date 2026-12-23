import {
  useId, useState,
  type PointerEvent as ReactPointerEvent, type ReactNode,
} from 'react';
import type { AgentModel } from '../core/agent-reference';
import type { AgentSettings } from '../core/agent-settings';
import type { ReferenceOverlay } from '../store/ui';
import { AgentPanel, type Agent } from './AgentPanel';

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
  /** The open document in a sentence or two, for prompt enhancement. */
  describeDocument?: () => string;
  analyzeReference?: (source: Uint8Array) => { analysis?: string; flatArt?: boolean };
  onScopedPrompt?: () => void;
  referenceOverlay?: ReferenceOverlay | null;
  onReferenceOverlayChange?: (next: ReferenceOverlay | null) => void;
  onUndoSteps?: (steps: number) => void;
  /** The project tab's own chat; see `chatStorageKey`. */
  chatKey?: string;
}

export function InspectorTabs({
  inspector, handoff, agent, preview, tab: controlledTab, onTabChange, onResizeStart, onResizeReset,
  settings, settingsOpen = false, onOpenSettings, onModelChange, onApiKeyDraft, onApiKeyCommit, onAutoApplyChange,
  selectedNodes = [], describeDocument, analyzeReference, onScopedPrompt, referenceOverlay = null, onReferenceOverlayChange, onUndoSteps, chatKey = '',
}: InspectorTabsProps) {
  const [internalTab, setInternalTab] = useState(0);
  const tabs = handoff ? [...TABS, 'Code'] : [...TABS];
  const rawTab = controlledTab ?? internalTab;
  // Preview locks the agent: its tab shows Design until Preview ends, rather than a chat nothing can be clicked in.
  // A running agent stays in view: its steps go on and Stop works.
  const agentLocked = preview && agent.draft.phase !== 'running';
  const tab = rawTab < tabs.length && !(agentLocked && rawTab === 1) ? rawTab : 0;
  const setTab = onTabChange ?? setInternalTab;
  const id = useId();
  const select = (index: number) => {
    if (agentLocked && index === 1) return;
    setTab(index);
  };
  const showHandoff = Boolean(handoff) && tab === 2;
  const showAgent = !showHandoff && tab === 1;
  const showDesign = !showHandoff && tab === 0;
  const rootClass = tab === 1 ? 'design agent-open' : 'design';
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
        type="button" key={label} id={`${id}-tab-${index}`} role="tab" aria-selected={tab === index}
        aria-controls={`${id}-panel-${index}`} tabIndex={tab === index ? 0 : -1} disabled={agentLocked && index === 1} onClick={() => select(index)}
        onKeyDown={(event) => {
          if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
          event.preventDefault();
          event.stopPropagation();
          let next = index;
          if (event.key === 'Home') next = 0;
          else if (event.key === 'End') next = tabs.length - 1;
          else next = (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
          if (agentLocked && next === 1) next = event.key === 'ArrowRight' ? (next + 1) % tabs.length : 0;
          select(next);
          document.getElementById(`${id}-tab-${next}`)?.focus();
        }}
      >
        {label}
        {index === 1 && agent.active && <span className="agent-tab-dot" aria-label="Active draft" />}
      </button>)}
    </div>
    <div className="inspector-panes">
      <div id={`${id}-panel-0`} role="tabpanel" hidden={!showDesign}
        className="design-tabpanel"
        aria-labelledby={`${id}-tab-0`} tabIndex={showDesign ? 0 : undefined}
        inert={agent.active || undefined}>
        {showDesign && inspector}
      </div>
      <div id={`${id}-panel-1`} role="tabpanel" hidden={!showAgent}
        className="agent-tabpanel"
        aria-labelledby={`${id}-tab-1`}
        inert={agentLocked || undefined}>
        {/* Mounted since the first run, so the chat also records a run that ends while hidden. */}
        {(showAgent || agent.draft.runId > 0) && <AgentPanel
          agent={agent}
          settings={settings}
          settingsOpen={settingsOpen}
          onOpenSettings={onOpenSettings}
          onModelChange={onModelChange}
          onApiKeyDraft={onApiKeyDraft}
          onApiKeyCommit={onApiKeyCommit}
          onAutoApplyChange={onAutoApplyChange}
          selectedNodes={selectedNodes}
          describeDocument={describeDocument}
          analyzeReference={analyzeReference}
          onScopedPrompt={onScopedPrompt}
          referenceOverlay={referenceOverlay}
          onReferenceOverlayChange={onReferenceOverlayChange}
          onUndoSteps={onUndoSteps}
          chatKey={chatKey}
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
