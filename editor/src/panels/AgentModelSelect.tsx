import type { AgentModel } from '../core/agent-reference';
import { isLocalModel } from '../core/agent-settings';
import { LOCAL_AGENTS, LOCAL_PROVIDERS, type LocalAgentState, type LocalModelChoice, type LocalProvider } from '../core/local-agents';

/**
 * The composer's model picker: DeepSeek, then one group per account on this computer (Claude, ChatGPT, Gemini)
 * with the models that account offers. An account that is not signed in shows how to fix that instead.
 */
export function AgentModelSelect({ model, localModels, agents, disabled, onChange }: {
  model: AgentModel;
  localModels: LocalModelChoice;
  /** The gateway's report; null or undefined while unknown, when every account offers its default only. */
  agents: readonly LocalAgentState[] | null | undefined;
  disabled: boolean;
  onChange: (model: AgentModel, localModel?: string) => void;
}) {
  const value = isLocalModel(model) ? `${model}:${localModels[model] ?? ''}` : model;
  return (
    <select className="agent-model-select" aria-label="AI model" value={value} disabled={disabled}
      onChange={(event) => {
        const [next, id] = event.currentTarget.value.split(/:(.*)/s);
        if (isLocalModel(next as AgentModel)) onChange(next as LocalProvider, id ?? '');
        else onChange(next as AgentModel);
        event.currentTarget.blur();
      }}>
      <option value="mock">Offline demo</option>
      <optgroup label="DeepSeek">
        <option value="deepseek-flash">DeepSeek Flash</option>
        <option value="deepseek-v4-pro">DeepSeek V4 Pro</option>
      </optgroup>
      {LOCAL_PROVIDERS.map((provider) => {
        const agent = agents?.find((item) => item.provider === provider);
        const { label } = LOCAL_AGENTS[provider];
        const picked = localModels[provider];
        const models = agent?.models ?? [];
        const signedOut = agents && !agent?.loggedIn;
        return <optgroup key={provider} label={label}>
          <option value={`${provider}:`} disabled={Boolean(signedOut) && model !== provider}>
            {signedOut ? `${label}: sign in from AI Settings` : `${label} (default model)`}
          </option>
          {!signedOut && models.map(({ id, label: name }) => <option key={id} value={`${provider}:${id}`}>{name}</option>)}
          {picked && !models.some(({ id }) => id === picked)
            && <option value={`${provider}:${picked}`}>{picked}</option>}
        </optgroup>;
      })}
    </select>
  );
}
