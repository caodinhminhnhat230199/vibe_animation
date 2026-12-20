import { describe, expect, it } from 'vitest';
import { parseByokOptions } from '../src/provider-config.js';

describe('BYOK config', () => {
  it('applies DeepSeek model reference support on the generic BYOK endpoint', () => {
    const input = {
      provider: 'deepseek', apiKey: 'test-key',
      references: [{ image: 'data:image/jpeg;base64,/9j/2Q==' }],
    };
    expect(parseByokOptions({ ...input, model: 'deepseek-flash' })?.references).toEqual(input.references);
    expect(parseByokOptions({ ...input, model: 'deepseek-v4-pro' })).toBeNull();
  });

  it('accepts DeepSeek only, with a key', () => {
    expect(parseByokOptions({ provider: 'deepseek', apiKey: 'k', model: ' deepseek-flash ' }))
      .toMatchObject({ provider: 'deepseek', key: 'k', model: 'deepseek-flash' });
    expect(parseByokOptions({ provider: 'deepseek', apiKey: '', model: 'deepseek-flash' })).toBeNull();
    for (const provider of ['9router', 'openai', 'anthropic', 'gemini', 'openai-compatible']) {
      expect(parseByokOptions({ provider, apiKey: 'k', model: 'm' })).toBeNull();
    }
  });
});
