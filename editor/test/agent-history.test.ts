// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import {
  CHAT_HISTORY_STORAGE,
  clearChatHistory,
  loadChatHistory,
  saveChatHistory,
  toConversationContext,
  type ChatTurn,
} from '../src/core/agent-history';

const makeTurn = (id: string, overrides: Partial<ChatTurn> = {}): ChatTurn => ({
  id,
  prompt: `Prompt ${id}`,
  attachments: [],
  model: 'deepseek-flash',
  status: 'applied',
  message: 'Animation applied.',
  edits: ['Create shape'],
  log: [{ id: 1, step: 1, status: 'ok', label: 'create_shape', elapsedMs: 12 }],
  createdAt: 1000,
  ...overrides,
});

describe('AI agent multi-turn chat history', () => {
  afterEach(() => {
    localStorage.clear();
  });

  it('persists bounded chat turns, strips preview data URLs, and normalizes interrupted runs', () => {
    const turns = Array.from({ length: 25 }, (_, i) => makeTurn(`t${i}`, {
      preview: 'data:image/png;base64,AAA',
      status: i === 24 ? 'running' : 'applied',
      log: Array.from({ length: 50 }, (__, j) => ({
        id: j + 1,
        step: j + 1,
        status: 'ok' as const,
        label: `step-${j + 1}`,
        elapsedMs: j,
      })),
    }));
    saveChatHistory(turns);
    const loaded = loadChatHistory();
    expect(loaded).toHaveLength(20);
    expect(loaded[0]?.id).toBe('t5');
    expect(loaded[0]?.preview).toBeUndefined();
    expect(loaded[0]?.log).toHaveLength(40);
    expect(loaded[0]?.log[0]?.label).toBe('step-11');
    expect(loaded.at(-1)?.status).toBe('discarded');

    clearChatHistory();
    expect(localStorage.getItem(CHAT_HISTORY_STORAGE)).toBeNull();
    expect(loadChatHistory()).toEqual([]);
  });

  it('keeps a separate chat for each project tab', () => {
    saveChatHistory([makeTurn('a')], 'tab-a');
    saveChatHistory([makeTurn('b')], 'tab-b');
    expect(loadChatHistory('tab-a').map(({ id }) => id)).toEqual(['a']);
    expect(loadChatHistory('tab-b').map(({ id }) => id)).toEqual(['b']);
    expect(loadChatHistory()).toEqual([]);
    clearChatHistory('tab-a');
    expect(loadChatHistory('tab-a')).toEqual([]);
    expect(loadChatHistory('tab-b')).toHaveLength(1);
  });

  it('builds DeepSeek follow-up context from completed live turns only', () => {
    const context = toConversationContext([
      makeTurn('m1', { model: 'mock', prompt: 'Offline run' }),
      makeTurn('d1', { status: 'discarded', prompt: 'Cancelled run' }),
      makeTurn('a1', { prompt: 'Import fox', message: 'Imported 4 parts.', edits: ['Import reference parts'] }),
      makeTurn('e1', { status: 'error', prompt: 'Scale it', message: 'Validation failed', edits: [] }),
    ]);
    expect(context).toEqual([
      { role: 'user', text: 'Import fox' },
      { role: 'assistant', text: 'Applied: Imported 4 parts. | Edits: Import reference parts' },
      { role: 'user', text: 'Scale it' },
      { role: 'assistant', text: 'error: Validation failed' },
    ]);
  });
});
