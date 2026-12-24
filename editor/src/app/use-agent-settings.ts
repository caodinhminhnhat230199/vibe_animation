import { useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { AgentModel } from '../core/agent-reference';
import {
  loadAgentSettings,
  resetAgentPreferences,
  saveApiKey,
  saveAutoApply,
  saveGatewayUrl,
  saveModel,
  saveQualityMode,
  saveReasoningEffort,
  saveRenderReview,
  type AgentSettings,
  type ReasoningEffort,
} from '../core/agent-settings';

const WIDTH_STORAGE = 'vbie.ai.panel-width';
const DEFAULT_AGENT_W = 420;
const clampAgentWidth = (w: number) => Math.round(Math.min(680, Math.max(320, w)));
function loadAgentWidth(): number {
  try {
    const raw = Number(localStorage.getItem(WIDTH_STORAGE));
    return Number.isFinite(raw) && raw > 0 ? clampAgentWidth(raw) : DEFAULT_AGENT_W;
  } catch { return DEFAULT_AGENT_W; }
}
function saveAgentWidth(w: number) {
  try { localStorage.setItem(WIDTH_STORAGE, String(w)); } catch { /* ignore */ }
}

/** The AI Agent's settings and panel width, each kept in localStorage as it changes. */
export function useAgentSettings() {
  const [agentWidth, setAgentWidth] = useState(loadAgentWidth);
  const [agentSettings, setAgentSettings] = useState<AgentSettings>(loadAgentSettings);
  const onModelChange = (model: AgentModel) => {
    saveModel(model);
    setAgentSettings((current) => ({ ...current, model }));
  };
  const onApiKeyDraft = (apiKey: string) => {
    setAgentSettings((current) => ({ ...current, apiKey }));
  };
  const onSaveApiKey = (rawKey: string) => {
    const apiKey = saveApiKey(rawKey);
    setAgentSettings((current) => {
      const nextModel = apiKey && current.model === 'mock' ? 'deepseek-flash' : current.model;
      if (nextModel !== current.model) saveModel(nextModel);
      return { ...current, apiKey, model: nextModel };
    });
    return apiKey;
  };
  const onReasoningChange = (reasoningEffort: ReasoningEffort) => {
    saveReasoningEffort(reasoningEffort);
    setAgentSettings((current) => ({ ...current, reasoningEffort }));
  };
  const onRenderReviewChange = (renderReview: boolean) => {
    saveRenderReview(renderReview);
    setAgentSettings((current) => ({ ...current, renderReview }));
  };
  const onQualityModeChange = (qualityMode: boolean) => {
    saveQualityMode(qualityMode);
    setAgentSettings((current) => ({ ...current, qualityMode }));
  };
  const onAutoApplyChange = (autoApply: boolean) => {
    saveAutoApply(autoApply);
    setAgentSettings((current) => ({ ...current, autoApply }));
  };
  const onGatewayUrlChange = (url: string) => {
    const gatewayUrl = saveGatewayUrl(url);
    setAgentSettings((current) => ({ ...current, gatewayUrl }));
  };
  const onResizeStart = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    const handle = event.currentTarget;
    handle.setPointerCapture?.(event.pointerId);
    const move = (e: globalThis.PointerEvent) => setAgentWidth(clampAgentWidth(window.innerWidth - e.clientX));
    const stop = (e: globalThis.PointerEvent) => {
      const next = clampAgentWidth(window.innerWidth - e.clientX);
      setAgentWidth(next);
      saveAgentWidth(next);
      handle.releasePointerCapture?.(e.pointerId);
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', stop);
      handle.removeEventListener('pointercancel', stop);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', stop);
    handle.addEventListener('pointercancel', stop);
  };
  const onResizeReset = () => { setAgentWidth(DEFAULT_AGENT_W); saveAgentWidth(DEFAULT_AGENT_W); };
  const onResetSettings = () => {
    setAgentSettings((current) => resetAgentPreferences(current.apiKey));
    onResizeReset();
  };
  return {
    agentWidth, agentSettings, onModelChange, onApiKeyDraft, onSaveApiKey, onReasoningChange, onRenderReviewChange,
    onQualityModeChange, onAutoApplyChange, onGatewayUrlChange, onResizeStart, onResizeReset, onResetSettings,
  };
}
