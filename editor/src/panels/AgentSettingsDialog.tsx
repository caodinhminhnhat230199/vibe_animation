import './agent-settings.css';
import { useEffect, useId, useRef, useState } from 'react';
import type { AgentModel } from '../core/agent-reference';
import {
  checkGatewayStatus,
  NINEROUTER_BASE_URL,
  validateLocalGatewayUrl,
  type AgentSettings,
  type GatewayCheck,
  type ReasoningEffort,
} from '../core/agent-settings';

interface AgentSettingsDialogProps {
  open: boolean;
  disabled: boolean;
  settings: AgentSettings;
  onClose: () => void;
  onSaveApiKey: (key: string) => void;
  onModelChange: (model: AgentModel) => void;
  onReasoningChange: (effort: ReasoningEffort) => void;
  onRenderReviewChange: (enabled: boolean) => void;
  onAutoApplyChange: (enabled: boolean) => void;
  onGatewayUrlChange: (url: string) => void;
  onRouterSettingChange?: (field: 'routerModel' | 'routerBaseUrl' | 'routerKey', value: string) => void;
  onReset: () => void;
}

const REASONING_OPTIONS: ReadonlyArray<{ value: ReasoningEffort; label: string }> = [
  { value: 'none', label: 'Off (fastest)' },
  { value: 'low', label: 'Low' },
  { value: 'high', label: 'High' },
  { value: 'max', label: 'Max' },
];

export function AgentSettingsDialog({
  open,
  disabled,
  settings,
  onClose,
  onSaveApiKey,
  onModelChange,
  onReasoningChange,
  onRenderReviewChange,
  onAutoApplyChange,
  onGatewayUrlChange,
  onRouterSettingChange,
  onReset,
}: AgentSettingsDialogProps) {
  const id = useId();
  const [keyDraft, setKeyDraft] = useState(settings.apiKey);
  const [revealKey, setRevealKey] = useState(false);
  const [keyNotice, setKeyNotice] = useState('');
  const [gatewayDraft, setGatewayDraft] = useState(settings.gatewayUrl);
  const [gatewayError, setGatewayError] = useState('');
  const [gatewayCheck, setGatewayCheck] = useState<GatewayCheck>({ state: 'idle', message: '' });
  const probeController = useRef<AbortController | null>(null);

  useEffect(() => {
    if (!open) return;
    setKeyDraft(settings.apiKey);
    setRevealKey(false);
    setKeyNotice('');
    setGatewayDraft(settings.gatewayUrl);
    setGatewayError('');
    setGatewayCheck({ state: 'idle', message: '' });
  }, [open, settings.apiKey, settings.gatewayUrl]);

  useEffect(() => () => probeController.current?.abort(), []);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || disabled) return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, disabled, onClose]);

  if (!open) return null;

  const hasSavedKey = Boolean(settings.apiKey.trim());
  const router = settings.model === '9router';
  const hasFlash = settings.model === 'deepseek-flash' || router;

  function commitKey(nextValue: string) {
    const trimmed = nextValue.trim();
    onSaveApiKey(trimmed);
    setKeyDraft(trimmed);
    setKeyNotice(trimmed ? 'DeepSeek API key saved in this browser.' : 'Saved DeepSeek API key removed.');
  }

  function commitGateway(): string | null {
    const normalized = validateLocalGatewayUrl(gatewayDraft);
    if (!normalized) {
      setGatewayError('Use a local http://127.0.0.1:<port> or http://localhost:<port> URL.');
      return null;
    }
    setGatewayError('');
    setGatewayDraft(normalized);
    if (normalized !== settings.gatewayUrl) onGatewayUrlChange(normalized);
    return normalized;
  }

  async function runConnectionTest() {
    const target = commitGateway();
    if (!target) return;
    probeController.current?.abort();
    const controller = new AbortController();
    probeController.current = controller;
    setGatewayCheck({ state: 'checking', message: 'Checking local gateway…' });
    try {
      const result = await checkGatewayStatus(target, fetch, controller.signal);
      if (!controller.signal.aborted) setGatewayCheck(result);
    } catch {
      if (!controller.signal.aborted) {
        setGatewayCheck({ state: 'offline', message: 'Gateway is offline. Start it with pnpm dev:ai.' });
      }
    }
  }

  return (
    <div
      className="ai-settings-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="ai-settings-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <header className="ai-settings-head">
          <div>
            <h2 id={`${id}-title`}>AI Settings</h2>
            <p className="ai-settings-sub">Set up DeepSeek or 9Router, quality preferences, and the local gateway.</p>
          </div>
          <button type="button" className="ai-settings-close" aria-label="Close AI Settings" onClick={onClose}>×</button>
        </header>

        <div className="ai-settings-body">
          {disabled && (
            <div className="ai-settings-banner" role="status">
              Settings are locked while an AI draft is active. Finish or cancel the draft first.
            </div>
          )}

          <section className="ai-settings-card" aria-labelledby={`${id}-key-heading`}>
            <div className="ai-settings-card-head">
              <h3 id={`${id}-key-heading`}>Your DeepSeek API key</h3>
              <span className="ai-settings-badge" data-ok={hasSavedKey}>{hasSavedKey ? 'Key saved' : 'Not configured'}</span>
            </div>
            <p className="ai-settings-help">
              Stored locally in this browser profile only. Sent directly to your loopback gateway when generating a draft.
            </p>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-api-key`}>DeepSeek API key</label>
              <div className="ai-settings-input-row">
                <input
                  id={`${id}-api-key`}
                  type={revealKey ? 'text' : 'password'}
                  autoComplete="off"
                  spellCheck={false}
                  maxLength={256}
                  placeholder="sk-..."
                  value={keyDraft}
                  disabled={disabled}
                  onChange={(event) => {
                    setKeyDraft(event.target.value);
                    if (keyNotice) setKeyNotice('');
                  }}
                />
                <button
                  type="button"
                  disabled={disabled}
                  onClick={() => setRevealKey((current) => !current)}
                >{revealKey ? 'Hide' : 'Show'}</button>
              </div>
            </div>
            <div className="ai-settings-actions">
              <button
                type="button"
                className="ai-settings-primary"
                disabled={disabled || !keyDraft.trim()}
                onClick={() => commitKey(keyDraft)}
              >Save key on this browser</button>
              <button
                type="button"
                disabled={disabled || (!hasSavedKey && !keyDraft.trim())}
                onClick={() => commitKey('')}
              >Remove saved key</button>
            </div>
            {keyNotice && <p className="ai-settings-notice" role="status">{keyNotice}</p>}
          </section>

          <section className="ai-settings-card" aria-labelledby={`${id}-router-heading`}>
            <div className="ai-settings-card-head">
              <h3 id={`${id}-router-heading`}>9Router</h3>
              <span className="ai-settings-badge" data-ok={Boolean(settings.routerModel)}>
                {router ? 'In use' : settings.routerModel ? 'Ready' : 'Not configured'}
              </span>
            </div>
            <p className="ai-settings-help">
              A local router in front of many models (Claude, GPT, GLM, ...). Start it with <code>9router</code>, then pick a model from its dashboard.
            </p>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-router-model`}>9Router model ID</label>
              <input
                id={`${id}-router-model`}
                type="text"
                spellCheck={false}
                maxLength={128}
                placeholder="cc/claude-sonnet-4-5"
                value={settings.routerModel ?? ''}
                disabled={disabled}
                onChange={(event) => onRouterSettingChange?.('routerModel', event.currentTarget.value)}
              />
              <span className="ai-settings-help">Copy it from the 9Router dashboard (provider/model or a combo name).</span>
            </div>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-router-url`}>9Router URL</label>
              <input
                id={`${id}-router-url`}
                type="url"
                spellCheck={false}
                maxLength={512}
                placeholder={NINEROUTER_BASE_URL}
                value={settings.routerBaseUrl ?? ''}
                disabled={disabled}
                onChange={(event) => onRouterSettingChange?.('routerBaseUrl', event.currentTarget.value)}
              />
              <span className="ai-settings-help">Leave empty for the default local router.</span>
            </div>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-router-key`}>9Router API key (optional)</label>
              <input
                id={`${id}-router-key`}
                type="password"
                autoComplete="off"
                spellCheck={false}
                maxLength={256}
                placeholder="Only if your 9Router requires one"
                value={settings.routerKey ?? ''}
                disabled={disabled}
                onChange={(event) => onRouterSettingChange?.('routerKey', event.currentTarget.value)}
              />
            </div>
            {!router && (
              <div className="ai-settings-actions">
                <button
                  type="button"
                  className="ai-settings-primary"
                  disabled={disabled || !settings.routerModel}
                  onClick={() => onModelChange('9router')}
                >Use 9Router</button>
              </div>
            )}
          </section>

          <section className="ai-settings-card" aria-labelledby={`${id}-model-heading`}>
            <h3 id={`${id}-model-heading`}>Model &amp; quality</h3>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-model`}>Default AI model</label>
              <select
                id={`${id}-model`}
                value={settings.model}
                disabled={disabled}
                onChange={(event) => onModelChange(event.currentTarget.value as AgentModel)}
              >
                <option value="deepseek-flash">DeepSeek Flash (images, video &amp; visual review)</option>
                <option value="deepseek-v4-pro">DeepSeek V4 Pro (text prompts only)</option>
                <option value="9router">9Router (any model it routes to)</option>
                <option value="mock">Offline demo (no API key)</option>
              </select>
            </div>

            <div className="ai-settings-field">
              <label htmlFor={`${id}-reasoning`}>Reasoning effort</label>
              <select
                id={`${id}-reasoning`}
                value={settings.reasoningEffort}
                disabled={disabled || router}
                onChange={(event) => onReasoningChange(event.currentTarget.value as ReasoningEffort)}
              >
                {REASONING_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>{option.label}</option>
                ))}
              </select>
              <span className="ai-settings-help">{router
                ? 'Applies to DeepSeek; 9Router models use their own setting.'
                : 'Higher reasoning improves complex layouts/rigging at higher latency.'}</span>
            </div>

            <label className="ai-settings-check">
              <input
                type="checkbox"
                checked={settings.renderReview}
                disabled={disabled || !hasFlash}
                onChange={(event) => onRenderReviewChange(event.currentTarget.checked)}
              />
              <span>
                <strong>Visual render review</strong>
                <small>{hasFlash
                  ? 'Let the model inspect rendered PNG previews to fix composition errors (needs a vision model).'
                  : 'Available with DeepSeek Flash or 9Router.'}</small>
              </span>
            </label>

            <label className="ai-settings-check">
              <input
                type="checkbox"
                checked={settings.autoApply}
                disabled={disabled}
                onChange={(event) => onAutoApplyChange(event.currentTarget.checked)}
              />
              <span>
                <strong>Auto-apply result with references</strong>
                <small>Commit validated drafts automatically as one undoable step when images/video are attached.</small>
              </span>
            </label>
          </section>

          <section className="ai-settings-card" aria-labelledby={`${id}-gateway-heading`}>
            <h3 id={`${id}-gateway-heading`}>Local gateway</h3>
            <div className="ai-settings-field">
              <label htmlFor={`${id}-gateway-url`}>Local gateway URL</label>
              <div className="ai-settings-input-row">
                <input
                  id={`${id}-gateway-url`}
                  type="url"
                  spellCheck={false}
                  value={gatewayDraft}
                  disabled={disabled}
                  onChange={(event) => {
                    setGatewayDraft(event.target.value);
                    if (gatewayError) setGatewayError('');
                  }}
                  onBlur={() => { commitGateway(); }}
                />
                <button
                  type="button"
                  disabled={disabled || gatewayCheck.state === 'checking'}
                  onClick={() => { void runConnectionTest(); }}
                >Test connection</button>
              </div>
              <span className="ai-settings-help">Must use http://127.0.0.1:&lt;port&gt; or http://localhost:&lt;port&gt;. Start locally with <code>pnpm dev:ai</code>.</span>
            </div>
            {gatewayError && <p className="ai-settings-status" data-state="invalid" role="alert">{gatewayError}</p>}
            {!gatewayError && gatewayCheck.state !== 'idle' && (
              <p className="ai-settings-status" data-state={gatewayCheck.state} role="status">{gatewayCheck.message}</p>
            )}
          </section>
        </div>

        <footer className="ai-settings-foot">
          <button
            type="button"
            disabled={disabled}
            onClick={() => {
              onReset();
              setKeyNotice('Preferences reset to defaults (saved key kept).');
            }}
          >Reset defaults</button>
          <button type="button" className="ai-settings-primary" onClick={onClose}>Done</button>
        </footer>
      </div>
    </div>
  );
}
