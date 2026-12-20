import { describe, expect, it } from 'vitest';
import { parseByokOptions, validateCustomBaseUrl } from '../src/provider-config.js';

describe('multi-provider BYOK config and SSRF validation', () => {
  it('accepts HTTPS public endpoints and HTTP loopback, and blocks SSRF/private IPs', () => {
    expect(validateCustomBaseUrl('https://openrouter.ai/api/v1')).toBe('https://openrouter.ai/api/v1');
    expect(validateCustomBaseUrl('http://127.0.0.1:8000/v1/')).toBe('http://127.0.0.1:8000/v1');
    expect(validateCustomBaseUrl('http://localhost:11434/v1')).toBe('http://localhost:11434/v1');

    // SSRF & unsafe schemes rejected
    expect(validateCustomBaseUrl('http://169.254.169.254/latest/meta-data')).toBeNull();
    expect(validateCustomBaseUrl('https://169.254.169.254/v1')).toBeNull();
    expect(validateCustomBaseUrl('https://10.0.0.1/v1')).toBeNull();
    expect(validateCustomBaseUrl('https://192.168.1.5/v1')).toBeNull();
    expect(validateCustomBaseUrl('https://172.16.0.10/v1')).toBeNull();
    expect(validateCustomBaseUrl('http://example.com/v1')).toBeNull();
    expect(validateCustomBaseUrl('file:///etc/passwd')).toBeNull();
    expect(validateCustomBaseUrl('https://user:pass@openrouter.ai/v1')).toBeNull();
  });

  it('applies DeepSeek model reference support on the generic BYOK endpoint', () => {
    const input = {
      provider: 'deepseek', apiKey: 'test-key',
      references: [{ image: 'data:image/jpeg;base64,/9j/2Q==' }],
    };
    expect(parseByokOptions({ ...input, model: 'deepseek-flash' })?.references).toEqual(input.references);
    expect(parseByokOptions({ ...input, model: 'deepseek-v4-pro' })).toBeNull();
  });

  it('accepts DeepSeek and 9Router only, and gives 9Router its default local URL', () => {
    expect(parseByokOptions({ provider: '9router', apiKey: '', model: 'cc/claude-sonnet-4-5' })).toMatchObject({
      provider: '9router', key: '', model: 'cc/claude-sonnet-4-5', baseUrl: 'http://localhost:20128/v1',
    });
    expect(parseByokOptions({ provider: '9router', apiKey: 'router-key', model: 'glm/glm-5.1',
      baseUrl: 'http://127.0.0.1:20999/v1/' })).toMatchObject({ key: 'router-key', baseUrl: 'http://127.0.0.1:20999/v1' });
    // Plain http only on loopback; a 9Router model ID is required.
    expect(parseByokOptions({ provider: '9router', apiKey: '', model: 'm', baseUrl: 'http://example.com/v1' })).toBeNull();
    expect(parseByokOptions({ provider: '9router', apiKey: '', model: '' })).toBeNull();
    // DeepSeek still needs a key and takes no base URL.
    expect(parseByokOptions({ provider: 'deepseek', apiKey: '', model: 'deepseek-flash' })).toBeNull();
    expect(parseByokOptions({ provider: 'deepseek', apiKey: 'k', model: 'deepseek-flash', baseUrl: 'http://localhost:1/v1' })).toBeNull();
    for (const provider of ['openai', 'anthropic', 'gemini', 'openai-compatible']) {
      expect(parseByokOptions({ provider, apiKey: 'k', model: 'm', baseUrl: 'https://openrouter.ai/api/v1' })).toBeNull();
    }
  });
});
