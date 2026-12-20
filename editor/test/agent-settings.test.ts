// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  checkGatewayStatus,
  fetchRouterModels,
  DEFAULT_GATEWAY_URL,
  formatUsageTelemetry,
  loadAgentSettings,
  resetAgentPreferences,
  saveApiKey,
  saveAutoApply,
  saveGatewayUrl,
  saveModel,
  saveReasoningEffort,
  saveRenderReview,
  saveRouterSetting,
  validateLocalGatewayUrl,
} from '../src/core/agent-settings';

describe('AI agent settings store & gateway validation', () => {
  afterEach(() => {
    localStorage.clear();
  });

  it('validates loopback gateway URLs strictly and normalizes trailing slashes', () => {
    expect(validateLocalGatewayUrl('http://127.0.0.1:8787')).toBe('http://127.0.0.1:8787');
    expect(validateLocalGatewayUrl(' http://localhost:9000/ ')).toBe('http://localhost:9000');
    expect(validateLocalGatewayUrl('https://localhost:8787')).toBeNull();
    expect(validateLocalGatewayUrl('http://example.com:8787')).toBeNull();
    expect(validateLocalGatewayUrl('http://user:pass@127.0.0.1:8787')).toBeNull();
    expect(validateLocalGatewayUrl('http://127.0.0.1:8787/extra')).toBeNull();
    expect(validateLocalGatewayUrl('')).toBeNull();
  });

  it('persists settings in localStorage and resets preferences without removing the API key', () => {
    expect(loadAgentSettings()).toEqual({
      model: 'mock',
      apiKey: '',
      reasoningEffort: 'none',
      renderReview: true,
      autoApply: true,
      gatewayUrl: DEFAULT_GATEWAY_URL,
    });

    expect(saveApiKey('  sk-user-key  ')).toBe('sk-user-key');
    saveModel('deepseek-v4-pro');
    saveReasoningEffort('high');
    saveRenderReview(false);
    saveAutoApply(false);
    expect(saveGatewayUrl('http://localhost:9797/')).toBe('http://localhost:9797');

    expect(loadAgentSettings()).toEqual({
      model: 'deepseek-v4-pro',
      apiKey: 'sk-user-key',
      reasoningEffort: 'high',
      renderReview: false,
      autoApply: false,
      gatewayUrl: 'http://localhost:9797',
    });

    expect(resetAgentPreferences('sk-user-key')).toEqual({
      model: 'deepseek-flash',
      apiKey: 'sk-user-key',
      reasoningEffort: 'none',
      renderReview: true,
      autoApply: true,
      gatewayUrl: DEFAULT_GATEWAY_URL,
    });
    expect(loadAgentSettings().apiKey).toBe('sk-user-key');

    expect(resetAgentPreferences('')).toMatchObject({ model: 'mock', apiKey: '' });
  });

  it('probes gateway status endpoints for online, disabled, legacy /health, offline, and invalid URLs', async () => {
    expect(await checkGatewayStatus('https://remote.example')).toMatchObject({ state: 'invalid' });

    const onlineFetcher = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(JSON.stringify({ ok: true, deepseekEnabled: true })),
    );
    expect(await checkGatewayStatus('http://127.0.0.1:8787', onlineFetcher)).toMatchObject({ state: 'online' });

    const disabledFetcher = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(JSON.stringify({ ok: true, deepseekEnabled: false })),
    );
    expect(await checkGatewayStatus('http://127.0.0.1:8787', disabledFetcher)).toMatchObject({ state: 'disabled' });

    const legacyFetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(new Response(null, { status: 404 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ok: true })));
    expect(await checkGatewayStatus('http://127.0.0.1:8787', legacyFetcher)).toMatchObject({ state: 'online' });

    const offlineFetcher = vi.fn<typeof fetch>().mockRejectedValue(new TypeError('Failed to fetch'));
    const offline = await checkGatewayStatus('http://127.0.0.1:8787', offlineFetcher);
    expect(offline.state).toBe('offline');
    expect(offline.message).toContain('Gateway is offline.');
    if (window.location.origin !== 'http://localhost:5173') {
      expect(offline.message).toContain(`VBIE_AI_ORIGIN=${window.location.origin}`);
    }
  });

  it('persists the 9Router model, URL and key, drops removed providers, and formats token/cost telemetry', () => {
    saveModel('9router');
    expect(saveRouterSetting('routerModel', ' cc/claude-sonnet-4-5 ')).toBe('cc/claude-sonnet-4-5');
    saveRouterSetting('routerBaseUrl', 'http://127.0.0.1:20999/v1');
    saveRouterSetting('routerKey', 'router-key');
    expect(loadAgentSettings()).toMatchObject({
      model: '9router',
      routerModel: 'cc/claude-sonnet-4-5',
      routerBaseUrl: 'http://127.0.0.1:20999/v1',
      routerKey: 'router-key',
    });
    const reset = resetAgentPreferences('');
    expect(reset).toMatchObject({ routerModel: 'cc/claude-sonnet-4-5', routerKey: 'router-key' });
    expect(reset.routerBaseUrl).toBeUndefined();
    localStorage.setItem('vbie.ai.model', 'openai');
    expect(loadAgentSettings().model).toBe('mock');
    const badge = formatUsageTelemetry('deepseek-flash', {
      inputTokens: 12400, outputTokens: 1800, cachedTokens: 6000, elapsedMs: 14200,
    });
    expect(badge).toContain('14.2s');
    expect(badge).toContain('12.4k in (6.0k cached)');
    expect(badge).toContain('1.8k out');
    expect(badge).toContain('~$');
  });

  it('loads 9Router models through the gateway and explains failures', async () => {
    const settings = { gatewayUrl: 'http://127.0.0.1:8787', routerBaseUrl: ' http://127.0.0.1:20999/v1 ', routerKey: 'k' };
    const ok = vi.fn<typeof fetch>().mockResolvedValue(Response.json({ models: ['a/b', 3, 'c/d'] }));
    expect(await fetchRouterModels(settings, ok)).toEqual(['a/b', 'c/d']);
    expect(ok.mock.calls[0]?.[0]).toBe('http://127.0.0.1:8787/v1/agent/9router/models');
    expect(JSON.parse(String(ok.mock.calls[0]?.[1]?.body))).toEqual({ baseUrl: 'http://127.0.0.1:20999/v1', apiKey: 'k' });
    const failing = (response: Response) => fetchRouterModels(settings, vi.fn<typeof fetch>().mockResolvedValue(response));
    await expect(failing(Response.json({ error: 'routerUnavailable' }, { status: 502 }))).rejects.toThrow('9Router is not reachable');
    await expect(failing(Response.json({ error: 'routerHttp401' }, { status: 502 }))).rejects.toThrow('asked for an API key');
    await expect(failing(new Response('Not found', { status: 404 }))).rejects.toThrow('Restart the local gateway');
    await expect(fetchRouterModels(settings, vi.fn<typeof fetch>().mockRejectedValue(new TypeError('x')))).rejects.toThrow('gateway is offline');
    await expect(fetchRouterModels({ ...settings, gatewayUrl: 'https://evil.example' }, ok)).rejects.toThrow('local http');
  });
});
