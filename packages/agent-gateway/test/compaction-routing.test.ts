import { describe, expect, it } from 'vitest';
import { anthropicSystemBlocks, compactTranscript } from '../src/compaction.js';
import { minimumEffort, selectReasoningEffort } from '../src/routing.js';

describe('transcript compaction and adaptive reasoning routing', () => {
  it('prunes superseded document summaries and retains only the 2 most recent render PNGs', () => {
    const callNames = new Map<string, string>([
      ['c1', 'get_document_summary'],
      ['c2', 'render_frame'],
      ['c3', 'render_strip'],
      ['c4', 'get_document_summary'],
      ['c5', 'render_state_machine'],
    ]);
    const transcript = [
      { type: 'function_call_output', call_id: 'c1', output: '{"artboards":[{"huge":"old"}]}' },
      { type: 'function_call_output', call_id: 'c2', output: [{ type: 'input_text', text: 'img1' }, { type: 'input_image', image_url: 'data:image/png;base64,AAA' }] },
      { type: 'function_call_output', call_id: 'c3', output: [{ type: 'input_text', text: 'img2' }, { type: 'input_image', image_url: 'data:image/png;base64,BBB' }] },
      { type: 'function_call_output', call_id: 'c4', output: '{"artboards":[{"fresh":"new"}]}' },
      { type: 'function_call_output', call_id: 'c5', output: [{ type: 'input_text', text: 'img3' }, { type: 'input_image', image_url: 'data:image/png;base64,CCC' }] },
    ];
    const compacted = compactTranscript(transcript, callNames) as Array<{ output: unknown }>;
    expect(String(compacted[0]?.output)).toContain('"compacted":true');
    expect(compacted[3]?.output).toBe('{"artboards":[{"fresh":"new"}]}');
    // c2 image compacted; c3 and c5 images retained
    expect(JSON.stringify(compacted[1]?.output)).not.toContain('input_image');
    expect(JSON.stringify(compacted[2]?.output)).toContain('BBB');
    expect(JSON.stringify(compacted[4]?.output)).toContain('CCC');
    expect(anthropicSystemBlocks('sys')[0]?.cache_control).toEqual({ type: 'ephemeral' });
  });

  it('summarizes older Gemini render results while preserving reference images', () => {
    const reference = { role: 'user', content: [{ type: 'image', data: 'reference' }] };
    const previews = ['first', 'second', 'third'].map((data) => ({
      type: 'function_result', name: 'render_frame', call_id: data,
      result: [{ type: 'text', text: data }, { type: 'image', data }],
    }));
    expect(compactTranscript([reference, ...previews], new Map())).toEqual([
      reference,
      { ...previews[0], result: [
        { type: 'text', text: 'first' },
        { type: 'text', text: '[Earlier draft preview image compacted]' },
      ] },
      ...previews.slice(1),
    ]);
  });

  it('keeps high effort on planning and visual critique, but steps down on validate/final turns', () => {
    expect(selectReasoningEffort({ baseEffort: 'high', processedSteps: 0, validatedSinceEdit: false })).toBe('high');
    expect(selectReasoningEffort({ baseEffort: 'max', processedSteps: 5, lastTool: 'render_strip', validatedSinceEdit: false })).toBe('max');
    expect(selectReasoningEffort({ baseEffort: 'high', processedSteps: 6, lastTool: 'validate', validatedSinceEdit: true })).toBe('low');
    expect(selectReasoningEffort({ baseEffort: 'max', processedSteps: 10, remainingSteps: 2, validatedSinceEdit: false })).toBe('low');
    expect(selectReasoningEffort({ baseEffort: 'none', processedSteps: 0, validatedSinceEdit: false })).toBe('none');
  });

  it('compacts apply_commands arguments older than the last two edit batches', () => {
    const big = JSON.stringify({ commands: Array.from({ length: 80 }, (_, i) => ({ op: 'set', id: i, key: 'x', value: i * 1000 })) });
    const call = (id: string, args = big) => ({ type: 'function_call', call_id: id, name: 'apply_commands', arguments: args });
    const transcript = [
      call('e1'), { type: 'function_call_output', call_id: 'e1', output: '{}' },
      call('e2', '{"commands":[]}'), { type: 'function_call_output', call_id: 'e2', output: '{}' },
      call('e3'), { type: 'function_call_output', call_id: 'e3', output: '{}' },
      call('e4'), { type: 'function_call_output', call_id: 'e4', output: '{}' },
      { role: 'assistant', content: [{ type: 'tool_use', id: 'a1', name: 'apply_commands', input: JSON.parse(big) }] },
    ];
    const out = compactTranscript(transcript, new Map()) as Array<Record<string, unknown>>;
    expect(JSON.parse(String(out[0]!.arguments))).toEqual({
      compacted: true, commands: 80, note: 'Earlier apply_commands batch; its effects are in the document.',
    });
    expect(out[2]!.arguments).toBe('{"commands":[]}'); // small batches stay
    expect(JSON.parse(String(out[4]!.arguments)).compacted).toBe(true);
    expect(out[6]!.arguments).toBe(big); // the last two edit batches stay verbatim
    expect(out[8]).toBe(transcript[8]);
    expect(out[1]).toBe(transcript[1]);
  });

  it('gives references and long prompts at least low reasoning effort', () => {
    expect(minimumEffort(undefined, { prompt: 'short', references: 0 })).toBeUndefined();
    expect(minimumEffort('none', { prompt: 'short', references: 0 })).toBe('none');
    expect(minimumEffort('none', { prompt: 'short', references: 1 })).toBe('low');
    expect(minimumEffort(undefined, { prompt: 'x'.repeat(2000), references: 0 })).toBe('low');
    expect(minimumEffort('high', { prompt: 'x'.repeat(2000), references: 2 })).toBe('high');
  });
});

