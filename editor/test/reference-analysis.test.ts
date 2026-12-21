import { describe, expect, it, vi } from 'vitest';
import { runAgent } from '../src/core/agent-client';
import { analyzeReferenceFrame, MAX_REFERENCE_ANALYSIS_CHARS, summarizeReferenceAnalysis } from '../src/core/reference-analysis';

describe('reference analysis summary', () => {
  it('formats top 8 colors, subject bounds, and top regions normalized within 600 chars', () => {
    const report = {
      width: 200,
      height: 100,
      palette: [
        { color: '#FC7F41', pixels: 600 },
        { color: '#7D78AA', pixels: 396 },
        { color: '#112233', pixels: 4 },
      ],
      regions: [
        { color: '#FC7F41', pixels: 600, bounds: [20, 20, 100, 60] },
        { color: '#7D78AA', pixels: 396, bounds: [100, 10, 60, 40] },
      ],
    };
    const summary = summarizeReferenceAnalysis(report);
    expect(summary).toBe(
      'Palette: #FC7F41 60%, #7D78AA 40%, #112233 <1%. Subject: [0.1,0.1,0.7,0.7]. Regions: #FC7F41 [0.1,0.2,0.5,0.6], #7D78AA [0.5,0.1,0.3,0.4]',
    );
    expect(summary!.length).toBeLessThanOrEqual(MAX_REFERENCE_ANALYSIS_CHARS);
  });

  it('caps output at 600 characters even with 32 regions and 8 colors', () => {
    const report = {
      width: 333,
      height: 333,
      palette: Array.from({ length: 12 }, (_, i) => ({
        color: `#${(i * 17).toString(16).padStart(2, '0')}88CC`,
        pixels: 100 - i,
      })),
      regions: Array.from({ length: 32 }, (_, i) => ({
        color: `#${(i * 7).toString(16).padStart(2, '0')}AABB`,
        pixels: 200 - i,
        bounds: [13 + i, 17 + i, 111, 137],
      })),
    };
    const summary = summarizeReferenceAnalysis(report);
    expect(summary).toBeDefined();
    expect(summary!.length).toBeLessThanOrEqual(MAX_REFERENCE_ANALYSIS_CHARS);
    expect(summary).toContain('Palette:');
    expect(summary).toContain('Subject:');
  });

  it('rejects malformed dimensions and non-finite pixel counts cleanly', () => {
    expect(summarizeReferenceAnalysis(null)).toBeUndefined();
    expect(summarizeReferenceAnalysis({ width: 0, height: 10, palette: [{ color: '#000000', pixels: 1 }] })).toBeUndefined();
    expect(summarizeReferenceAnalysis({ width: true, height: 10, palette: [{ color: '#000000', pixels: 1 }] })).toBeUndefined();
    expect(summarizeReferenceAnalysis({ width: 10, height: 10, palette: [{ color: '#000000', pixels: Number.POSITIVE_INFINITY }] })).toBeUndefined();
    expect(summarizeReferenceAnalysis({
      width: 100,
      height: 100,
      palette: [{ color: '#FF0000', pixels: 10 }],
      regions: [{ color: '#FF0000', pixels: 10, bounds: [-20, 10, 150, 20] }],
    })).toContain('Subject: [0,0.1,1,0.2].');
  });

  it('returns empty object gracefully on video, SVG, or core error', () => {
    const refTool = vi.fn(() => { throw new Error('boom'); });
    expect(analyzeReferenceFrame({ referenceTool: refTool }, { image: 'data:image/jpeg;base64,/9j/AA==', time: 0 })).toEqual({});
    expect(analyzeReferenceFrame({ referenceTool: refTool }, { image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg' })).toEqual({});
    expect(refTool).not.toHaveBeenCalled();
    expect(analyzeReferenceFrame({ referenceTool: refTool }, { image: 'data:image/jpeg;base64,/9j/AA==' })).toEqual({});
    expect(refTool).toHaveBeenCalledTimes(1);
  });

  it('forwards analysis in the gateway request body via runAgent', async () => {
    const sent: Array<Record<string, unknown>> = [];
    const runId = '00000000-0000-0000-0000-000000000001';
    const ndjson = `${JSON.stringify({ type: 'plan', runId, text: 'ok' })}\n${JSON.stringify({ type: 'done', runId, steps: 0 })}\n`;
    const fetcher = vi.fn(async (_url: string | URL | Request, init?: RequestInit) => {
      sent.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
      return new Response(ndjson, { status: 200 });
    });
    const analysis = 'Palette: #FF0000 100%. Subject: [0,0,1,1].';
    await runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Animate it',
      tools: ['validate'],
      deepseek: {
        model: 'deepseek-flash',
        apiKey: 'test-key',
        references: [{ image: 'data:image/jpeg;base64,/9j/AA==', analysis }],
      },
      signal: new AbortController().signal,
      execute: () => ({ kind: 'json', value: {} }),
      fetcher,
    });
    expect(sent[0]?.references).toEqual([
      { image: 'data:image/jpeg;base64,/9j/AA==', analysis },
    ]);
  });
});
