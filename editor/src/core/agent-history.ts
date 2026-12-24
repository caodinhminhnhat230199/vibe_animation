import type { DraftLogEntry, DraftQuestion, DraftUsage } from '../app/agent-draft';
import type { ChatHistoryItem } from './agent-client';
import type { AgentModel } from './agent-reference';
import { isDraftChecklist, type DraftChecklist } from './draft-checklist';

export type ChatTurnStatus = 'running' | 'ready' | 'applied' | 'discarded' | 'answered' | 'error';

export interface ChatTurn {
  id: string;
  prompt: string;
  attachments: string[];
  model: AgentModel;
  status: ChatTurnStatus;
  message: string;
  edits: string[];
  log: DraftLogEntry[];
  preview?: string;
  beforePreview?: string;
  streamText?: string;
  usage?: DraftUsage;
  checklist?: DraftChecklist;
  questions?: DraftQuestion[];
  /** What the user added while the agent worked. */
  notes?: string[];
  /** The agent's closing words. */
  reply?: string;
  /** The variants on offer (`preview` is a data URL) and which one is on the canvas; not stored. */
  variants?: { title: string; preview: string }[];
  variant?: number;
  createdAt: number;
}

export const CHAT_HISTORY_STORAGE = 'vbie.ai.chat-history';

/** Each project tab keeps its own chat; the empty key is the chat saved before tabs had their own. */
export function chatStorageKey(chatKey = ''): string {
  return chatKey ? `${CHAT_HISTORY_STORAGE}.${chatKey}` : CHAT_HISTORY_STORAGE;
}
const MAX_TURNS = 20;
const MAX_STORED_LOG = 40;
const MAX_CONTEXT_TURNS = 6;
const MAX_CONTEXT_CHARS = 800;

function readStorage(key: string): string {
  try {
    return localStorage.getItem(key) ?? '';
  } catch {
    return '';
  }
}

function isLogEntry(value: unknown): value is DraftLogEntry {
  if (!value || typeof value !== 'object') return false;
  const entry = value as Partial<DraftLogEntry>;
  return typeof entry.id === 'number'
    && (entry.status === 'info' || entry.status === 'ok' || entry.status === 'warn' || entry.status === 'error')
    && typeof entry.label === 'string'
    && typeof entry.elapsedMs === 'number';
}

function isQuestion(value: unknown): value is DraftQuestion {
  if (!value || typeof value !== 'object') return false;
  const { question, options, answer } = value as Partial<DraftQuestion>;
  return typeof question === 'string' && Array.isArray(options) && options.every((option) => typeof option === 'string')
    && (answer === undefined || answer === null || typeof answer === 'string');
}

function isModel(value: unknown): value is AgentModel {
  return value === 'mock' || value === 'deepseek-flash' || value === 'deepseek-v4-pro'
    || value === 'claude' || value === 'codex' || value === 'gemini';
}

function normalizeStatus(value: unknown): ChatTurnStatus | null {
  if (value === 'running') return 'discarded';
  if (value === 'ready' || value === 'applied' || value === 'discarded' || value === 'answered' || value === 'error') return value;
  return null;
}

/** Loads persisted chat turns from localStorage, normalizing any interrupted run. */
export function loadChatHistory(chatKey = ''): ChatTurn[] {
  const raw = readStorage(chatStorageKey(chatKey));
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: ChatTurn[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== 'object') continue;
      const turn = item as Partial<ChatTurn>;
      const status = normalizeStatus(turn.status);
      if (typeof turn.id !== 'string' || typeof turn.prompt !== 'string' || !status || !isModel(turn.model)) continue;
      out.push({
        id: turn.id,
        prompt: turn.prompt,
        attachments: Array.isArray(turn.attachments) ? turn.attachments.filter((a): a is string => typeof a === 'string') : [],
        model: turn.model,
        status,
        message: typeof turn.message === 'string' ? turn.message : '',
        edits: Array.isArray(turn.edits) ? turn.edits.filter((e): e is string => typeof e === 'string') : [],
        log: Array.isArray(turn.log) ? turn.log.filter(isLogEntry).slice(-MAX_STORED_LOG) : [],
        ...(turn.usage && typeof turn.usage.inputTokens === 'number' ? { usage: turn.usage } : {}),
        ...(isDraftChecklist(turn.checklist) ? { checklist: turn.checklist } : {}),
        ...(Array.isArray(turn.questions) && turn.questions.every(isQuestion) ? { questions: turn.questions } : {}),
        ...(Array.isArray(turn.notes) && turn.notes.every((n) => typeof n === 'string') ? { notes: turn.notes } : {}),
        ...(typeof turn.reply === 'string' ? { reply: turn.reply } : {}),
        createdAt: typeof turn.createdAt === 'number' ? turn.createdAt : 0,
      });
    }
    return out.slice(-MAX_TURNS);
  } catch {
    return [];
  }
}

/** Saves bounded chat turns to localStorage without keeping large preview data URLs. */
export function saveChatHistory(turns: readonly ChatTurn[], chatKey = ''): void {
  const bounded = turns.slice(-MAX_TURNS).map((turn) => ({
    id: turn.id,
    prompt: turn.prompt,
    attachments: turn.attachments.slice(0, 8),
    model: turn.model,
    status: turn.status,
    message: turn.message,
    edits: turn.edits.slice(0, 64),
    log: turn.log.slice(-MAX_STORED_LOG),
    ...(turn.usage ? { usage: turn.usage } : {}),
    ...(turn.checklist ? { checklist: turn.checklist } : {}),
    ...(turn.questions ? { questions: turn.questions } : {}),
    ...(turn.notes ? { notes: turn.notes } : {}),
    ...(turn.reply ? { reply: turn.reply } : {}),
    createdAt: turn.createdAt,
  }));
  try {
    if (bounded.length === 0) localStorage.removeItem(chatStorageKey(chatKey));
    else localStorage.setItem(chatStorageKey(chatKey), JSON.stringify(bounded));
  } catch {
    // Ignore storage quota errors in restricted profiles.
  }
}

export function clearChatHistory(chatKey = ''): void {
  try {
    localStorage.removeItem(chatStorageKey(chatKey));
  } catch {
    // Ignore storage removal errors.
  }
}

function summarizeAssistantTurn(turn: ChatTurn): string {
  const parts = turn.status === 'answered' ? []
    : [turn.status === 'applied' ? `Applied: ${turn.message}` : `${turn.status}: ${turn.message}`];
  for (const { question, answer } of turn.questions ?? []) {
    if (answer) parts.push(`You asked: ${question.slice(0, 160)} They chose: ${answer.slice(0, 160)}`);
  }
  for (const text of turn.notes ?? []) parts.push(`They added: ${text.slice(0, 160)}`);
  if (turn.edits.length > 0) parts.push(`Edits: ${turn.edits.slice(0, 6).join(', ')}`);
  if (turn.reply) parts.push(turn.reply);
  return parts.join(' | ').trim().slice(0, MAX_CONTEXT_CHARS);
}

/** Builds bounded user/assistant context pairs for DeepSeek follow-up turns. */
export function toConversationContext(turns: readonly ChatTurn[]): ChatHistoryItem[] {
  const eligible = turns.filter((turn) =>
    turn.model !== 'mock' && (turn.status === 'applied' || turn.status === 'ready' || turn.status === 'answered' || turn.status === 'error'));
  const recent = eligible.slice(-MAX_CONTEXT_TURNS);
  const items: ChatHistoryItem[] = [];
  for (const turn of recent) {
    const userText = turn.prompt.trim().slice(0, MAX_CONTEXT_CHARS);
    const assistantText = summarizeAssistantTurn(turn);
    if (!userText || !assistantText) continue;
    items.push({ role: 'user', text: userText });
    items.push({ role: 'assistant', text: assistantText });
  }
  return items;
}
