import { useEffect, useRef, useState } from 'react';
import { fetchRouterModels, NINEROUTER_BASE_URL, type AgentSettings } from '../core/agent-settings';

type RouterField = 'routerModel' | 'routerBaseUrl' | 'routerKey';
const MANUAL = '\u0000manual';

/**
 * The 9Router card of AI Settings: the model picker (filled from the router's own model list through the local
 * gateway, with a typed ID as fallback), the router URL and its optional key.
 */
export function RouterSettingsCard({ id, settings, disabled, onChange, onUse }: {
  id: string;
  settings: AgentSettings;
  disabled: boolean;
  onChange?: (field: RouterField, value: string) => void;
  onUse: () => void;
}) {
  const router = settings.model === '9router';
  const model = settings.routerModel ?? '';
  const [models, setModels] = useState<string[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [manual, setManual] = useState(false);
  const request = useRef<AbortController | null>(null);
  const latest = useRef(settings);
  latest.current = settings;

  const load = async () => {
    request.current?.abort();
    const controller = new AbortController();
    request.current = controller;
    setLoading(true);
    setError('');
    try {
      const found = await fetchRouterModels(latest.current, fetch, controller.signal);
      if (controller.signal.aborted) return;
      setModels(found);
      if (found.length === 0) setError('9Router lists no models yet. Connect a provider in its dashboard.');
    } catch (cause) {
      if (controller.signal.aborted) return;
      setModels(null);
      setError(cause instanceof Error ? cause.message : 'Could not load 9Router models.');
    } finally {
      if (!controller.signal.aborted) setLoading(false);
    }
  };
  useEffect(() => {
    void load();
    return () => request.current?.abort();
    // Loads once when the dialog opens; URL and key changes reload on blur, and Refresh reloads on demand.
  }, []);

  const listed = models !== null && models.length > 0;
  const picking = listed && !manual;
  return (
    <section className="ai-settings-card" aria-labelledby={`${id}-router-heading`}>
      <div className="ai-settings-card-head">
        <h3 id={`${id}-router-heading`}>9Router</h3>
        <span className="ai-settings-badge" data-ok={Boolean(model)}>
          {router ? 'In use' : model ? 'Ready' : 'Not configured'}
        </span>
      </div>
      <p className="ai-settings-help">
        A local router in front of many models (Claude, GPT, GLM, ...). Start it with <code>9router</code>, then pick a model.
      </p>
      <div className="ai-settings-field">
        <label htmlFor={`${id}-router-model`}>9Router model</label>
        <div className="ai-settings-input-row">
          {picking ? (
            <select
              id={`${id}-router-model`}
              value={model}
              disabled={disabled}
              onChange={(event) => {
                const next = event.currentTarget.value;
                if (next === MANUAL) setManual(true);
                else onChange?.('routerModel', next);
              }}
            >
              <option value="" disabled>Choose a model…</option>
              {model && !models.includes(model) && <option value={model}>{model} (not listed)</option>}
              {models.map((name) => <option key={name} value={name}>{name}</option>)}
              <option value={MANUAL}>Type a model ID…</option>
            </select>
          ) : (
            <input
              id={`${id}-router-model`}
              type="text"
              spellCheck={false}
              maxLength={128}
              placeholder="cc/claude-sonnet-4-5"
              value={model}
              disabled={disabled}
              onChange={(event) => onChange?.('routerModel', event.currentTarget.value)}
            />
          )}
          <button type="button" disabled={disabled || loading} onClick={() => void load()}>
            {loading ? 'Loading…' : 'Refresh'}
          </button>
        </div>
        <span className="ai-settings-help" role={error ? 'alert' : undefined}>
          {loading ? 'Loading models from 9Router…'
            : error || (listed
              ? `${models.length} ${models.length === 1 ? 'model' : 'models'} from 9Router.`
              : 'Type the model ID from the 9Router dashboard.')}
          {listed && manual && (
            <> <button type="button" className="ai-settings-link" onClick={() => setManual(false)}>Choose from the list</button></>
          )}
        </span>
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
          onChange={(event) => onChange?.('routerBaseUrl', event.currentTarget.value)}
          onBlur={() => void load()}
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
          onChange={(event) => onChange?.('routerKey', event.currentTarget.value)}
          onBlur={() => void load()}
        />
      </div>
      {!router && (
        <div className="ai-settings-actions">
          <button type="button" className="ai-settings-primary" disabled={disabled || !model} onClick={onUse}>
            Use 9Router
          </button>
        </div>
      )}
    </section>
  );
}
