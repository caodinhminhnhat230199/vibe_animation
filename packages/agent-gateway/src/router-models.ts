/** Lists the model IDs a local 9Router offers (`GET <base>/models`), for the editor's model picker. */
import { NINEROUTER_BASE_URL } from './chat-completions.js';
import { validateCustomBaseUrl } from './provider-config.js';
import { readProviderResponse } from './stream.js';

const MAX_MODELS_BYTES = 1024 * 1024;
const MAX_MODELS = 500;
const TIMEOUT_MS = 5_000;
/** The model IDs a 9Router run accepts (provider-config.ts). */
const MODEL_ID = /^[A-Za-z0-9._:/-]{1,128}$/;

/** Fails with `badRouterSettings`, `routerUnavailable`, `routerHttp<status>` or `providerMalformed`. */
export async function listRouterModels(input: unknown, fetcher: typeof fetch = fetch): Promise<string[]> {
  const { baseUrl, apiKey = '' } = (typeof input === 'object' && input !== null ? input : {}) as Record<string, unknown>;
  const base = validateCustomBaseUrl(baseUrl === undefined || baseUrl === '' ? NINEROUTER_BASE_URL : baseUrl);
  if (!base || typeof apiKey !== 'string' || !/^[!-~]{0,256}$/.test(apiKey)) throw new Error('badRouterSettings');
  let response: Response;
  try {
    response = await fetcher(`${base}/models`, {
      method: 'GET', headers: apiKey ? { Authorization: `Bearer ${apiKey}` } : {},
      signal: AbortSignal.timeout(TIMEOUT_MS), redirect: 'error',
    });
  } catch {
    throw new Error('routerUnavailable');
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`routerHttp${response.status}`);
  }
  const parsed = await readProviderResponse(response, MAX_MODELS_BYTES);
  if (!Array.isArray(parsed.data)) throw new Error('providerMalformed');
  const ids = parsed.data.flatMap((item: unknown) => {
    const id = typeof item === 'object' && item !== null ? (item as { id?: unknown }).id : undefined;
    return typeof id === 'string' && MODEL_ID.test(id) ? [id] : [];
  });
  return [...new Set(ids)].slice(0, MAX_MODELS);
}
