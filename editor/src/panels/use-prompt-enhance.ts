import { useEffect, useRef, useState } from 'react';
import type { AgentModel } from '../core/agent-reference';
import { isLocalModel } from '../core/agent-settings';
import type { LocalModelChoice } from '../core/local-agents';
import { enhancePrompt } from '../core/prompt-enhance';

/**
 * The composer's Enhance action: the chosen model rewrites the draft prompt into a complete brief, which replaces
 * the draft for the user to review; Undo brings the draft back until the prompt is sent.
 */
export function usePromptEnhance({ prompt, setPrompt, setNotice, model, localModels, apiKey, gatewayUrl, context }: {
  prompt: string;
  setPrompt: (value: string) => void;
  setNotice: (value: string) => void;
  model: AgentModel;
  localModels: LocalModelChoice;
  apiKey: string;
  gatewayUrl: string;
  /** What the model should know besides the prompt: attachments, the selection. */
  context: () => string;
}) {
  const [enhancing, setEnhancing] = useState(false);
  const [before, setBefore] = useState<string | null>(null);
  const running = useRef<AbortController | null>(null);
  useEffect(() => () => running.current?.abort(), []);
  const unavailable = model === 'mock' ? 'Pick a model to enhance prompts.'
    : !isLocalModel(model) && !apiKey.trim() ? 'Add your DeepSeek key to enhance prompts.' : '';

  async function enhance() {
    if (enhancing || !prompt.trim() || unavailable) return;
    const controller = new AbortController();
    running.current = controller;
    setEnhancing(true);
    setNotice('');
    try {
      const pick = isLocalModel(model) ? localModels[model] : undefined;
      const brief = await enhancePrompt(gatewayUrl, isLocalModel(model)
        ? { provider: model, model: pick?.model ?? '', ...(pick?.effort ? { effort: pick.effort } : {}) }
        : { provider: 'deepseek', model, apiKey: apiKey.trim() }, prompt.trim(), context(), controller.signal);
      if (controller.signal.aborted) return;
      setBefore(prompt);
      setPrompt(brief);
    } catch (error) {
      if (!controller.signal.aborted) setNotice(error instanceof Error ? error.message : 'Could not enhance the prompt.');
    } finally {
      if (running.current === controller) {
        running.current = null;
        setEnhancing(false);
      }
    }
  }

  return {
    enhancing,
    unavailable,
    enhance: () => void enhance(),
    cancel: () => running.current?.abort(),
    undo: before === null ? undefined : () => { setPrompt(before); setBefore(null); },
    /** The prompt was sent: there is nothing to undo any more. */
    sent: () => setBefore(null),
  };
}
