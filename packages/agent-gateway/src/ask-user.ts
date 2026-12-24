/**
 * `ask_user`: the agent's question to the person in the chat. The editor opts in per run (`askUser: true`), shows
 * the question and answers it like any other tool call, so the run waits with its draft open (ADR-0019).
 */
import type { ToolDefinition } from './providers.js';

export const ASK_USER = 'ask_user';
export const MAX_QUESTIONS = 3;
/** Longer than the editor waits for an answer (4.5 min), shorter than the 5 min after which Claude Code drops a tool call. */
export const ASK_TIMEOUT_MS = 285_000;
const MAX_QUESTION = 500;
const MAX_OPTION = 120;
const MAX_OPTIONS = 4;

export const ASK_USER_TOOL: ToolDefinition = {
  name: ASK_USER,
  description: 'Ask the user one question in the chat and wait for the answer. Offer 2 to 4 short options when the choice is'
    + ' closed, your recommendation first; the user can always type something else. Returns {answer}, or {answer: null} when nobody replied.',
  inputSchema: {
    type: 'object', additionalProperties: false, required: ['question'],
    properties: {
      question: { type: 'string', minLength: 1, maxLength: MAX_QUESTION },
      options: { type: 'array', maxItems: MAX_OPTIONS, items: { type: 'string', minLength: 1, maxLength: MAX_OPTION } },
    },
  },
};

export const ASK_USER_INSTRUCTIONS =
  ' CONVERSATION: you are in a chat with the user; write in their language.'
  + ' If a message only asks something or makes conversation, with nothing to draw or change, answer it in words and stop, with no plan and no edits.'
  + ' Some choices are the user\'s to make, because a different answer gives a different result: the art style of a new illustration, character or scene when neither the prompt nor the document sets one;'
  + ' the words or numbers to show; which of several layers is meant; whether to replace work that is already there; two readings of the request that lead to different drawings.'
  + ' When such a choice is open, call ask_user before plan_draft and before the first edit, one short question at a time, instead of choosing silently.'
  + ' For a style, offer the ones you can draw that suit the subject (for example flat vector, pixel art, hand-drawn ink).'
  + ' Never ask what the prompt, the earlier chat or the document already answers, nor about details with a sensible default (sizes, colors, timing, easing): choose those. The limit is '
  + `${MAX_QUESTIONS} questions.`
  + ' If the answer is null, choose yourself. Close the run with one or two sentences on what you made and any choice you made for the user.';

const text = (value: unknown, limit: number): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= limit;

/** Why a question is not shown to the user; the agent gets the words. `asked` counts this run's earlier questions. */
export function askRefusal(args: Record<string, unknown>, asked: number): string | null {
  if (asked >= MAX_QUESTIONS) return `You already asked ${MAX_QUESTIONS} questions. Choose a sensible default and go on.`;
  const { question, options = [] } = args;
  if (!text(question, MAX_QUESTION)) return `question must be 1 to ${MAX_QUESTION} characters.`;
  if (!Array.isArray(options) || options.length > MAX_OPTIONS || !options.every((option) => text(option, MAX_OPTION))) {
    return `options must be up to ${MAX_OPTIONS} texts of 1 to ${MAX_OPTION} characters.`;
  }
  return null;
}
