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

  it('validates openai, anthropic, gemini, deepseek, and openai-compatible BYOK payloads', () => {
    expect(parseByokOptions({ provider: 'openai', apiKey: 'sk-test', model: 'gpt-4.1' })).toMatchObject({
      provider: 'openai', model: 'gpt-4.1',
    });
    expect(parseByokOptions({ provider: 'anthropic', apiKey: 'sk-ant', model: 'claude-sonnet-4-20250514' })).toMatchObject({
      provider: 'anthropic', model: 'claude-sonnet-4-20250514',
    });
    expect(parseByokOptions({ provider: 'gemini', apiKey: 'AIzaTest', model: 'gemini-2.5-pro' })).toMatchObject({
      provider: 'gemini', model: 'gemini-2.5-pro',
    });
    expect(parseByokOptions({
      provider: 'openai-compatible', apiKey: 'sk-or', model: 'anthropic/claude-sonnet-4',
      baseUrl: 'https://openrouter.ai/api/v1',
    })).toMatchObject({
      provider: 'openai-compatible', baseUrl: 'https://openrouter.ai/api/v1',
    });
    // Missing baseUrl for openai-compatible rejected
    expect(parseByokOptions({ provider: 'openai-compatible', apiKey: 'sk-or', model: 'm' })).toBeNull();
  });
});
