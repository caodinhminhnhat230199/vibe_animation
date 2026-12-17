import { describe, expect, it } from 'vitest';
import { anthropicSystemBlocks, compactTranscript } from '../src/compaction.js';
import { selectReasoningEffort } from '../src/routing.js';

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

  it('keeps high effort on planning and visual critique, but steps down on validate/final turns', () => {
    expect(selectReasoningEffort({ baseEffort: 'high', processedSteps: 0, validatedSinceEdit: false })).toBe('high');
    expect(selectReasoningEffort({ baseEffort: 'max', processedSteps: 5, lastTool: 'render_strip', validatedSinceEdit: false })).toBe('max');
    expect(selectReasoningEffort({ baseEffort: 'high', processedSteps: 6, lastTool: 'validate', validatedSinceEdit: true })).toBe('low');
    expect(selectReasoningEffort({ baseEffort: 'max', processedSteps: 10, remainingSteps: 2, validatedSinceEdit: false })).toBe('low');
    expect(selectReasoningEffort({ baseEffort: 'none', processedSteps: 0, validatedSinceEdit: false })).toBe('none');
  });
});
