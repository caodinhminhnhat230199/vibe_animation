import { useEffect, useRef, useState } from 'react';
import type { AgentModel } from '../core/agent-reference';
import { isLocalModel, MODEL_LABELS } from '../core/agent-settings';
import {
  LOCAL_AGENTS, LOCAL_PROVIDERS, type LocalAgentState, type LocalModel, type LocalModelChoice, type LocalPick, type LocalProvider,
} from '../core/local-agents';

const EFFORT_LABELS: Record<string, string> = {
  none: 'None', minimal: 'Minimal', low: 'Low', medium: 'Medium', high: 'High', xhigh: 'Extra high', max: 'Max', ultra: 'Ultra',
};
const effortLabel = (effort: string) => EFFORT_LABELS[effort] ?? effort;
type Group = LocalProvider | 'deepseek';
const DEEPSEEK: LocalModel[] = [{ id: 'deepseek-flash', label: 'DeepSeek Flash' }, { id: 'deepseek-v4-pro', label: 'DeepSeek V4 Pro' }];

/**
 * The composer's model menu: one row per account ready to use (Claude, ChatGPT, Gemini signed in on this
 * computer, then DeepSeek). Hovering or clicking a row shows its models; the picked model's
 * reasoning efforts show below them.
 */
export function AgentModelMenu({ model, localModels, agents, disabled, onChange, onOpenSettings }: {
  model: AgentModel;
  localModels: LocalModelChoice;
  agents: readonly LocalAgentState[] | null | undefined;
  disabled: boolean;
  onChange: (model: AgentModel, pick?: LocalPick) => void;
  onOpenSettings: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [group, setGroup] = useState<Group | null>(null);
  const [more, setMore] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    const escape = (event: KeyboardEvent) => { if (event.key === 'Escape') { event.stopPropagation(); setOpen(false); } };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('keydown', escape, true);
    };
  }, [open]);

  const signedIn = LOCAL_PROVIDERS.filter((provider) => agents?.find((agent) => agent.provider === provider)?.loggedIn);
  // DeepSeek runs on an API key rather than a sign-in: its row stays, and picking it asks for the key.
  const groups: Group[] = [...signedIn, 'deepseek'];
  const modelsOf = (key: Group): LocalModel[] => {
    if (key === 'deepseek') return DEEPSEEK;
    const agent = agents?.find((item) => item.provider === key);
    return [{ id: '', label: 'Default model', ...(agent?.defaultEfforts ? { efforts: agent.defaultEfforts } : {}) }, ...(agent?.models ?? [])];
  };
  const pick = isLocalModel(model) ? localModels[model] ?? {} : {};
  const current = isLocalModel(model) ? modelsOf(model).find(({ id }) => id === (pick.model ?? '')) : undefined;
  const summary = isLocalModel(model)
    ? [LOCAL_AGENTS[model].label, pick.model ? current?.label ?? pick.model : '', pick.effort ? effortLabel(pick.effort) : '']
      .filter(Boolean).join(' · ')
    : MODEL_LABELS[model];
  const shown = group ?? (isLocalModel(model) ? model : model.startsWith('deepseek') ? 'deepseek' : null);
  const label = (key: Group) => (key === 'deepseek' ? 'DeepSeek' : LOCAL_AGENTS[key].label);
  const showGroup = (key: Group | null) => {
    if (key !== shown) setMore(false);
    setGroup(key);
  };
  const entry = (key: Group, item: LocalModel) => {
    const checked = key === 'deepseek' ? model === item.id : model === key && (pick.model ?? '') === item.id;
    return <button key={item.id || 'default'} type="button" role="menuitemradio" aria-checked={checked}
      onClick={() => choose(key, item)}>
      <span>{item.label}</span>{item.note && <span className="agent-model-note">{item.note}</span>}
    </button>;
  };

  function choose(key: Group, entry: LocalModel) {
    if (key === 'deepseek') {
      onChange(entry.id as AgentModel);
      setOpen(false);
      return;
    }
    // Keep the effort when the new model takes it too; the menu stays open to pick one.
    const effort = pick.effort && model === key && entry.efforts?.includes(pick.effort) ? pick.effort : undefined;
    onChange(key, { model: entry.id, effort });
  }

  return (
    <div className="agent-model-menu" ref={root}>
      <button type="button" className="agent-model-trigger" aria-label="AI model" aria-haspopup="menu" aria-expanded={open}
        title={summary} disabled={disabled} onClick={() => { setGroup(null); setMore(Boolean(current?.older)); setOpen((value) => !value); }}>
        <span>{summary}</span>
        <svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true"><path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg>
      </button>
      {open && <div className="agent-model-popover">
        <div role="menu" aria-label="Accounts" className="agent-model-accounts">
          {groups.map((key) => (
            <button key={key} type="button" role="menuitem" aria-haspopup="menu" aria-expanded={shown === key}
              className={shown === key ? 'active' : undefined}
              onMouseEnter={() => showGroup(key)} onFocus={() => showGroup(key)} onClick={() => showGroup(key)}>
              <span>{label(key)}</span><span aria-hidden="true">›</span>
            </button>
          ))}
          <button type="button" role="menuitemradio" aria-checked={model === 'mock'} onMouseEnter={() => showGroup(null)}
            onClick={() => { onChange('mock'); setOpen(false); }}>Offline demo</button>
          <button type="button" role="menuitem" className="agent-model-manage"
            onClick={() => { setOpen(false); onOpenSettings(); }}>{signedIn.length ? 'Manage accounts…' : 'Connect an account…'}</button>
        </div>
        {shown && <div role="menu" aria-label={`${label(shown)} models`} className="agent-model-list">
          <div className="agent-model-options">
            {modelsOf(shown).filter(({ older }) => !older).map((item) => entry(shown, item))}
            {modelsOf(shown).some(({ older }) => older) && <button type="button" role="menuitem" aria-expanded={more}
              className="agent-model-more" onClick={() => setMore((value) => !value)}>
              <span>More models</span><span aria-hidden="true">{more ? '⌄' : '›'}</span>
            </button>}
            {more && modelsOf(shown).filter(({ older }) => older).map((item) => entry(shown, item))}
          </div>
          {shown !== 'deepseek' && model === shown && current?.efforts?.length ? <div className="agent-effort" role="group" aria-label="Effort">
            <span>Effort</span>
            {current.efforts.map((effort) => (
              <button key={effort} type="button" aria-pressed={pick.effort === effort || (!pick.effort && current.defaultEffort === effort)}
                onClick={() => { onChange(shown, { ...pick, effort }); setOpen(false); }}>{effortLabel(effort)}</button>
            ))}
          </div> : null}
        </div>}
      </div>}
    </div>
  );
}
