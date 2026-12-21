/** Asks the local gateway to rewrite a draft prompt into a complete brief with the user's chosen model. */
import { gatewayError } from './agent-client';
import type { LocalProvider } from './local-agents';

export interface EnhanceModel { provider: 'deepseek' | LocalProvider; model: string; effort?: string; apiKey?: string }

const MAX_CONTEXT = 2000;

export async function enhancePrompt(gatewayUrl: string, chosen: EnhanceModel, prompt: string, context: string,
  signal?: AbortSignal, fetcher: typeof fetch = fetch): Promise<string> {
  let response: Response;
  try {
    response = await fetcher(`${gatewayUrl}/v1/agent/enhance`, {
      method: 'POST', headers: { 'content-type': 'application/json' }, signal, redirect: 'error',
      body: JSON.stringify({ ...chosen, prompt, context: context.slice(0, MAX_CONTEXT) }),
    });
  } catch {
    signal?.throwIfAborted();
    throw new Error('Could not reach the local AI gateway. Start it and try again.');
  }
  const body: unknown = await response.json().catch(() => null);
  const fields = typeof body === 'object' && body !== null ? body as Record<string, unknown> : {};
  if (response.ok && typeof fields.prompt === 'string' && fields.prompt.trim()) return fields.prompt;
  throw new Error(gatewayError(fields.error, fields.detail, 'Could not enhance the prompt'));
}
