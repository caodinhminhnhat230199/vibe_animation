import { useCallback, useEffect, useRef, useState } from 'react';
import { ANSWER_TIMEOUT_MS, APPLY_SAVED_MOTION, runAgent, type DeepSeekRequest } from '../core/agent-client';
import { base64Bytes } from '../core/agent-reference';
import { analyzeReferenceFrame } from '../core/reference-analysis';
import { defaultRobotoBase64, preloadDefaultFont } from '../core/default-font';
import { myMotions } from '../core/my-motions';
import { myStyle } from '../core/my-style';
import { DEFAULT_GATEWAY_URL, MODEL_LABELS } from '../core/agent-settings';
import type { DraftChecklist } from '../core/draft-checklist';
import type { EditorCore } from '../core/editor-core';
import { EditorError, type AgentToolResult } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { applySavedMotion } from '../panels/motion-presets';
import type { Edit } from './edit';
import { changes, EDITS, errorHint, needsDefaultFont, stepLabel } from './agent-tool-text';

export interface DraftLogEntry {
  id: number;
  step?: number;
  status: 'info' | 'ok' | 'warn' | 'error';
  label: string;
  /** The label is what the agent said between its steps. */
  said?: boolean;
  detail?: string;
  elapsedMs: number;
}
type TimelineState = Pick<UiState, 'mode' | 'animation' | 'time' | 'tab' | 'keys'>;
/** `answered`: the agent replied in words and changed nothing. */
export type DraftOutcome = 'idle' | 'running' | 'ready' | 'applied' | 'discarded' | 'answered' | 'error';
/** A question the agent asked; `answer` is absent while it waits and null when the user never replied. */
export interface DraftQuestion { question: string; options: string[]; answer?: string | null }
/** One of the drawings the user picks from: the edits that make it, to run again on the untouched document. */
export interface DraftVariant { title: string; image: Uint8Array }
/** What the user wrote while the agent worked; it reaches the agent with its next tool result. */
export interface DraftNote { text: string; delivered: boolean }
interface KeptVariant extends DraftVariant { edits: string[]; motion?: number; replay: (() => void)[] }
interface Session {
  runId: number; abort: AbortController; generation: number; ready: boolean; timeline: TimelineState;
  /** The agent opened the timeline to show its motion. */
  moved: boolean;
  startedAt: number; nextLogId: number; log: DraftLogEntry[]; edits: string[];
  /** The edits of the variant on the canvas, and the finished variants. */
  replay: (() => void)[]; variants: KeptVariant[];
  /** Settles the question the agent is waiting on. */
  answer?: (text: string | null) => void;
  /** The user pressed Stop: the run ends and what it drew stays on offer. */
  stopped: boolean;
}
export interface DraftUsage {
  inputTokens: number;
  outputTokens: number;
  cachedTokens: number;
  elapsedMs: number;
}
export interface Draft {
  runId: number; phase: 'idle' | 'running' | 'ready' | 'error'; outcome: DraftOutcome;
  message: string; edits: string[]; log: DraftLogEntry[]; image?: Uint8Array;
  beforeImage?: Uint8Array; streamText?: string; usage?: DraftUsage;
  checklist?: DraftChecklist;
  questions?: DraftQuestion[];
  /** The agent's closing words. */
  reply?: string;
  /** What the user picks from, when the agent made more than one; `variant` is the one on the canvas. */
  variants?: DraftVariant[];
  variant?: number;
}
const MAX_LOG_ENTRIES = 512;
const MAX_WORDS = 400;
const MAX_VARIANTS = 3;
const IDLE: Draft = { runId: 0, phase: 'idle', outcome: 'idle', message: '', edits: [], log: [] };
const REFERENCE_TOOLS = new Set(['trace_reference', 'import_reference_parts', 'rig_character', 'analyze_reference', 'import_reference_svg']);
const MAX_REFERENCE_EDITS = 4;
/** The gateway drops an older result of these once there is a newer one, so a note would be lost (`compaction.ts`). */
const SUPERSEDED = new Set(['get_document_summary', 'query_nodes', 'get_state_machines', 'get_rig']);

/** The bytes a reference tool reads: the SVG file itself for `import_reference_svg`, else the sharp raster copy. */
function localReference(deepseek: DeepSeekRequest | undefined, index: unknown, tool: string): Uint8Array {
  const frame = typeof index === 'number' && Number.isInteger(index) ? deepseek?.references[index] : undefined;
  if (!frame || frame.time !== undefined) {
    throw new EditorError('badQuery', 'Choose the index of an attached still image.');
  }
  if (tool === 'import_reference_svg') {
    if (frame.vector === undefined) throw new EditorError('badQuery', 'That reference is not an SVG file; use import_reference_parts or trace_reference.');
    return new TextEncoder().encode(frame.vector);
  }
  return frame.source ?? base64Bytes(frame.image);
}
const message = (error: unknown) => error instanceof Error ? error.message : String(error);

function pushLog(active: Session, entry: Omit<DraftLogEntry, 'id' | 'elapsedMs'>): void {
  if (active.log.length >= MAX_LOG_ENTRIES) active.log.shift();
  active.log.push({
    ...entry,
    id: active.nextLogId++,
    elapsedMs: Math.max(0, Math.round(performance.now() - active.startedAt)),
  });
}

/** Back to the timeline of before the run; a mode or tab the user opened since stays. */
function restoreTimeline(ui: Store<UiState>, { timeline, moved }: Session): void {
  const now = ui.get();
  const { mode, tab } = moved && now.mode === 'animate' && now.tab === 'timeline' ? timeline : now;
  ui.set({ ...timeline, mode, tab });
}

export function useAgentDraft(core: EditorCore, ui: Store<UiState>, edit: Edit) {
  const session = useRef<Session | null>(null);
  const nextRunId = useRef(1);
  const [draft, setDraft] = useState(IDLE);
  const [notes, setNotes] = useState<DraftNote[]>([]);
  const pending = useRef<string[]>([]); // the notes the agent has not got yet
  const locked = useCallback(() => session.current !== null, []);
  const discard = useCallback(() => {
    const active = session.current;
    if (!active) return;
    session.current = null;
    active.abort.abort();
    if (core.generation === active.generation) {
      core.rollback();
      restoreTimeline(ui, active);
    }
  }, [core, ui]);
  const cancel = useCallback(() => {
    const active = session.current;
    if (!active) return;
    pushLog(active, { status: 'warn', label: 'Draft discarded' });
    const edits = [...active.edits];
    const log = [...active.log];
    const runId = active.runId;
    discard();
    setDraft({ ...IDLE, runId, outcome: 'discarded', message: 'Draft discarded.', edits, log });
  }, [discard]);
  const clear = useCallback(() => {
    if (!locked()) setDraft(IDLE);
  }, [locked]);

  useEffect(() => {
    const stop = core.subscribe(() => {
      const active = session.current;
      if (active && core.generation !== active.generation) cancel();
    });
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing || !locked() || ui.get().preview) return;
      if (document.querySelector('[aria-modal="true"]')) return; // it closes the dialog on top
      event.preventDefault();
      event.stopImmediatePropagation();
      // The repeat of a held Escape that just left Preview must not discard the draft.
      if (!event.repeat) cancel();
    };
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('keydown', escape, true);
      stop();
      discard();
    };
  }, [core, ui, cancel, discard, locked]);

  function commit(active: Session, completed: Draft) {
    const apply = () => {
      if (session.current !== active) return;
      try {
        core.commit(); // still locked: a Preview of the draft goes on playing the committed document
        session.current = null;
        setDraft(completed);
      } catch (error) {
        session.current = null;
        restoreTimeline(ui, active);
        setDraft({ ...IDLE, runId: active.runId, phase: 'error', outcome: 'error', message: message(error) });
      }
    };
    // `edit` refuses in Preview, where no other edit can be open.
    if (ui.get().preview) apply();
    else edit(apply);
  }

  const start = (prompt: string, deepseek?: DeepSeekRequest, autoApply = false, gatewayUrl = DEFAULT_GATEWAY_URL) => {
    if (locked() || ui.get().preview || !prompt.trim()) return;
    edit(() => {
      const runId = nextRunId.current++;
      let beforeImage: Uint8Array | undefined;
      try { beforeImage = core.renderFrame(128, 128); } catch { beforeImage = undefined; }
      try { core.begin(); } catch (error) {
        setDraft({ ...IDLE, runId, phase: 'error', outcome: 'error', message: message(error) });
        return;
      }
      const { mode, animation, time, tab, keys } = ui.get();
      const active: Session = {
        runId, abort: new AbortController(), generation: core.generation,
        ready: false, moved: false, timeline: { mode, animation, time, tab, keys },
        startedAt: performance.now(), nextLogId: 1, log: [], edits: [], replay: [], variants: [], stopped: false,
      };
      pending.current = [];
      setNotes([]);
      session.current = active;
      const runDetail = deepseek?.local ? [MODEL_LABELS[deepseek.local], deepseek.model, deepseek.effort].filter(Boolean).join(' · ')
        : deepseek
        ? (deepseek.reasoningEffort && deepseek.reasoningEffort !== 'none'
          ? `${deepseek.model} · reasoning ${deepseek.reasoningEffort}` : deepseek.model)
        : 'Offline demo';
      pushLog(active, { status: 'info', label: 'Started run', detail: runDetail });
      setDraft({ ...IDLE, runId, phase: 'running', outcome: 'running', message: 'Preparing draft…', log: [...active.log] });
      const selection = [...ui.get().selection];
      const existingAnimations = new Set(core.animations().map(({ id }) => id));
      let motion: ReturnType<EditorCore['animations']>[number] | undefined;
      const selectMotion = (next: typeof motion) => {
        if (next && next.id !== motion?.id) {
          // Leaving Preview restores the mode and tab it was entered from.
          if (!ui.get().preview) active.moved = true;
          ui.set({ animation: next.id, time: 0, keys: [], ...(!ui.get().preview && { mode: 'animate', tab: 'timeline' }) });
        }
        motion = next;
      };
      const edits = active.edits;
      let image: Uint8Array | undefined;
      let thinking = ''; // since its last tool call, like `said`
      let said = '';
      const questions: DraftQuestion[] = [];
      let usage: DraftUsage | undefined;
      let rejected: { name: string; reason: string } | undefined;
      let stepCount = 0;
      let referenceEdits = 0;
      let referenceAnalyses = 0;
      let checklist: DraftChecklist | undefined;
      let title: string | undefined; // of the variant on the canvas
      let whole = { steps: 0, edits: 0 }; // how much of it was there when it last validated
      const snapshot = () => (motion ? core.renderStrip({ animation: motion.id, from: 0, to: motion.duration,
        count: 3, width: 128, height: 128 }) : image ?? core.renderFrame(128, 128));
      const keepVariant = () => {
        active.variants.push({ title: title ?? 'Variant', image: snapshot(), edits: [...edits], motion: motion?.id, replay: active.replay });
      };
      /** Moves what the agent said before this step into the log. */
      const logWords = () => {
        const words = said.trim();
        if (words) pushLog(active, { status: 'info', said: true, label: words.slice(0, MAX_WORDS) });
        said = thinking = '';
        setDraft((old) => ({ ...old, log: [...active.log], streamText: '' }));
      };
      /** Hands the waiting notes to the agent as `userMessage` in a tool result that stays in its context. */
      const withNotes = (name: string, result: AgentToolResult): AgentToolResult => {
        if (pending.current.length === 0 || SUPERSEDED.has(name) || result.kind !== 'json'
          || typeof result.value !== 'object' || result.value === null || Array.isArray(result.value)) return result;
        const userMessage = pending.current.join('\n\n');
        pending.current = [];
        setNotes((old) => old.map(({ text }) => ({ text, delivered: true })));
        pushLog(active, { status: 'info', label: 'The agent got your message' });
        return { kind: 'json', value: { userMessage, ...result.value } };
      };
      /** Ends a stopped run with what it drew up for review. */
      const keepStopped = () => {
        const cut = !core.validate().valid;
        if (cut) {
          // Accept refuses a document that does not validate, so go back to the last step that did.
          core.rollback();
          core.begin();
          restoreTimeline(ui, active);
          active.replay.length = whole.steps;
          edits.length = whole.edits;
          for (const step of active.replay) step();
          image = undefined;
          motion = core.animations().find(({ id }) => id === motion?.id);
          if (motion && !ui.get().preview) ui.set({ mode: 'animate', animation: motion.id, time: 0, tab: 'timeline', keys: [] });
        }
        if (active.variants.length > 0) {
          if (edits.length > 0) keepVariant();
          offer(active, { beforeImage, usage, checklist, message: 'Stopped.' });
          return;
        }
        if (edits.length === 0) return cancel();
        const preview = snapshot();
        active.ready = true;
        setDraft({
          runId, phase: 'ready', outcome: 'ready', edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist,
          message: `Stopped. Accept to keep what is drawn so far, or reject it.${cut ? ' The last steps were unfinished and are left out.' : ''}`,
        });
      };
      const fontReady = deepseek ? preloadDefaultFont() : null;
      const run = async () => {
        try {
          if (fontReady) await fontReady.catch(() => null);
          if (session.current !== active) return;
          active.abort.signal.throwIfAborted();
          const preparedDeepseek = deepseek ? {
            ...deepseek,
            references: deepseek.references.map((frame) => {
              if (frame.time !== undefined || frame.format === 'svg') return frame;
              if (frame.analysis !== undefined && frame.kind !== undefined) return frame;
              const analyzed = analyzeReferenceFrame(core, frame);
              return {
                ...frame,
                ...(frame.analysis === undefined && analyzed.analysis ? { analysis: analyzed.analysis } : {}),
                ...(frame.kind === undefined && analyzed.flatArt ? { kind: 'flat' as const } : {}),
              };
            }),
          } : undefined;
          const hasStill = preparedDeepseek?.references.some(({ time }) => time === undefined);
          const hasSvg = preparedDeepseek?.references.some(({ vector }) => vector !== undefined);
          const motions = myMotions.get().list.filter(({ name }) => name.trim()); // as they were when the run began, also for a replay
          const outcome = await runAgent({
            savedMotions: motions.map(({ name, duration, loops }) => ({ name, duration, loops })),
            url: gatewayUrl || DEFAULT_GATEWAY_URL,
            prompt: prompt.trim(), deepseek: preparedDeepseek, signal: active.abort.signal,
            tools: core.toolDefinitions().map(({ name }) => name)
              .filter((name) => (hasStill || !REFERENCE_TOOLS.has(name)) && (hasSvg || name !== 'import_reference_svg')),
            // The plan only repeats the prompt; from here on the live progress speaks.
            onPlan: () => { if (session.current === active) setDraft((old) => ({ ...old, message: '' })); },
            onChecklist: (value) => {
              if (session.current !== active) return;
              checklist = value;
              setDraft((old) => ({ ...old, checklist }));
            },
            onDelta: (channel, text) => {
              if (session.current !== active) return;
              if (channel === 'assistant') said = (said + text).slice(-8000);
              else thinking = (thinking + text).slice(-2000);
              const streamText = (said.trim() || thinking).slice(-2000);
              setDraft((old) => ({ ...old, streamText }));
            },
            onAsk: (question, options) => new Promise((resolve) => {
              logWords();
              const { signal } = active.abort;
              const show = (answer?: string | null) => {
                questions[at] = { question, options, ...(answer !== undefined && { answer }) };
                if (session.current === active) setDraft((old) => ({ ...old, questions: [...questions] }));
              };
              const at = questions.length;
              const settle = (answer: string | null) => {
                clearTimeout(timer);
                signal.removeEventListener('abort', stop);
                active.answer = undefined;
                show(answer);
                resolve(answer);
              };
              const stop = () => settle(null);
              const timer = setTimeout(stop, ANSWER_TIMEOUT_MS);
              signal.addEventListener('abort', stop, { once: true });
              active.answer = settle;
              show();
            }),
            onVariant: (next) => withNotes('start_variant', ((): AgentToolResult => {
              if (session.current !== active || active.stopped || core.generation !== active.generation) {
                throw new Error('The draft closed before the tool ran.');
              }
              logWords();
              const refuse = (reason: string): AgentToolResult => ({ kind: 'json', value: { error: { code: 'badVariant', message: reason } } });
              if (edits.length === 0 && title !== undefined) return refuse('Draw the variant you started before starting another.');
              if (edits.length > 0) {
                if (active.variants.length + 1 >= MAX_VARIANTS) return refuse(`There are already ${MAX_VARIANTS} variants. Finish this one and stop.`);
                if (!core.validate().valid) return refuse('This variant does not validate. Fix it, then start the next one.');
                keepVariant();
                core.rollback();
                core.begin();
                restoreTimeline(ui, active);
                active.moved = false;
                edits.length = 0;
                active.replay = [];
                whole = { steps: 0, edits: 0 };
                motion = image = rejected = undefined;
                referenceEdits = 0;
              }
              title = next;
              pushLog(active, { step: ++stepCount, status: 'info', label: `Variant ${active.variants.length + 1}: ${next}` });
              setDraft((old) => ({ ...old, message: `Drawing variant ${active.variants.length + 1}: ${next}`, image: undefined, edits: [], log: [...active.log] }));
              return { kind: 'json', value: { started: active.variants.length + 1 } };
            })()),
            onStage: ({ stage, model, effort }) => {
              if (session.current !== active) return;
              logWords();
              const name = stage === 'build' ? 'Build pass' : 'Review pass';
              pushLog(active, { status: 'info', label: `${name} · ${model}${effort ? ` (${effort})` : ''}` });
              setDraft((old) => ({ ...old, log: [...active.log] }));
            },
            onUsage: (stepUsage) => {
              if (session.current !== active) return;
              usage = {
                inputTokens: (usage?.inputTokens ?? 0) + stepUsage.inputTokens,
                outputTokens: (usage?.outputTokens ?? 0) + stepUsage.outputTokens,
                cachedTokens: (usage?.cachedTokens ?? 0) + stepUsage.cachedTokens,
                elapsedMs: Math.max(0, Math.round(performance.now() - active.startedAt)),
              };
              setDraft((old) => ({ ...old, usage }));
            },
            execute: (name, args) => withNotes(name, ((): AgentToolResult => {
              if (session.current !== active || active.stopped || core.generation !== active.generation) {
                throw new Error('The draft closed before the tool ran.');
              }
              logWords();
              stepCount++;
              const step = stepCount;
              const label = stepLabel(name, args);
              const isEditTool = name === 'apply_commands' || Object.hasOwn(EDITS, name);
              let result: AgentToolResult;
              try {
                if (deepseek && needsDefaultFont(name, args) && core.fonts().length === 0) {
                  try {
                    const font = myStyle.get().font ?? { name: 'Roboto Regular', bytes: defaultRobotoBase64() };
                    // Not through a tool: its arguments stop at 1 MiB, and many fonts are larger.
                    const addFont = () => core.apply([{ op: 'addFont', ...font }]);
                    addFont();
                    active.replay.push(addFont);
                  } catch {
                    // Let addText proceed if default font loading failed.
                  }
                }
                if (REFERENCE_TOOLS.has(name)) {
                  if (name === 'analyze_reference') {
                    if (referenceAnalyses >= 5) throw new EditorError('badQuery', 'This draft has reached its five reference analyses.');
                  } else if (referenceEdits >= MAX_REFERENCE_EDITS) {
                    throw new EditorError('badCommand', 'This draft has reached its four reference edits. Continue with the existing layers.');
                  }
                  const { referenceIndex, ...options } = args;
                  const source = localReference(deepseek, referenceIndex, name);
                  if (name === 'analyze_reference') referenceAnalyses++;
                  else referenceEdits++;
                  result = core.referenceTool(name, options, source);
                  if (isEditTool) active.replay.push(() => core.referenceTool(name, options, source));
                } else if (name === 'quality_report') {
                  const { referenceIndex, ...options } = args;
                  if (referenceIndex !== undefined) {
                    const source = localReference(deepseek, referenceIndex, name);
                    result = core.referenceTool(name, options, source);
                  } else {
                    const still = deepseek?.references.find((frame) => frame.time === undefined && frame.vector === undefined);
                    result = still
                      ? core.referenceTool(name, options, still.source ?? base64Bytes(still.image))
                      : core.callTool(name, options, selection);
                  }
                } else if (name === APPLY_SAVED_MOTION) {
                  result = { kind: 'json', value: applySavedMotion(core, motions, args) };
                  active.replay.push(() => applySavedMotion(core, motions, args));
                } else {
                  result = core.callTool(name, args, selection);
                  if (isEditTool) active.replay.push(() => core.callTool(name, args, selection));
                }
              } catch (error) {
                if (!deepseek || !(error instanceof EditorError)
                  || error.code === 'transactionOpen' || error.code === 'noTransaction') {
                  pushLog(active, { step, status: 'error', label, detail: message(error) });
                  throw error;
                }
                const reason = error.message.slice(0, 512);
                const hint = errorHint(reason);
                if (isEditTool) {
                  rejected = { name, reason };
                }
                pushLog(active, { step, status: 'warn', label, detail: reason });
                if (isEditTool) {
                  setDraft((old) => ({
                    ...old, message: 'The agent is correcting a rejected edit…', log: [...active.log],
                  }));
                } else {
                  setDraft((old) => ({ ...old, log: [...active.log] }));
                }
                return { kind: 'json', value: { error: { code: error.code, message: reason, ...(hint ? { hint } : {}) } } };
              }
              active.abort.signal.throwIfAborted();
              const applied = changes(name, args);
              if (isEditTool && (rejected?.name === name || applied.length > 0)) rejected = undefined;
              if (applied.length) {
                image = undefined;
                edits.push(...applied);
                if (core.validate().valid) whole = { steps: active.replay.length, edits: edits.length };
                const animations = core.animations();
                selectMotion(animations.find(({ id }) => id === motion?.id)
                  ?? animations.find(({ id }) => !existingAnimations.has(id)));
              }
              // Skip baseline frames and keep the animation strip in the panel when a still follows it.
              if (result.kind === 'png' && edits.length > 0) {
                if (name === 'render_strip') {
                  const posed = core.animations().find(({ id }) => id === args.animation);
                  if (posed) selectMotion(posed);
                  image = result.bytes;
                } else if (!motion) image = result.bytes;
              }
              if (name === 'validate' && result.kind === 'json' && typeof result.value === 'object' && result.value !== null) {
                const report = result.value as { valid?: unknown; issues?: unknown[] };
                if (report.valid === false) {
                  const issues = Array.isArray(report.issues) ? report.issues.length : 1;
                  pushLog(active, { step, status: 'warn', label, detail: `${issues} validation issue(s)` });
                } else {
                  pushLog(active, { step, status: 'ok', label, detail: 'valid' });
                }
              } else if (result.kind === 'json' && typeof result.value === 'object' && result.value !== null
                && typeof (result.value as { warning?: unknown }).warning === 'string'
                && (result.value as { warning: string }).warning.trim().length > 0) {
                pushLog(active, { step, status: 'warn', label, detail: (result.value as { warning: string }).warning });
              } else {
                pushLog(active, { step, status: 'ok', label });
              }
              setDraft((old) => ({ ...old, image, edits: [...edits], log: [...active.log], usage }));
              return result;
            })()),
          });
          if (session.current !== active) return;
          if (active.variants.length > 0) {
            const whole = edits.length > 0 && core.validate().valid;
            if (whole) keepVariant();
            offer(active, { beforeImage, usage, checklist, reply: (outcome.reply ?? said).trim() || undefined,
              message: outcome.stepLimitReached ? 'Reached the step limit.' : whole ? '' : `“${title}” was not finished and is left out.` });
            return;
          }
          if (deepseek && !core.validate().valid) throw new Error('The agent produced an invalid draft.');
          const reply = (outcome.reply ?? said).trim() || undefined;
          if (edits.length === 0 && deepseek && reply && !rejected) {
            const log = [...active.log];
            discard();
            setDraft({ ...IDLE, runId, outcome: 'answered', reply, log, usage, checklist });
            return;
          }
          if (edits.length === 0) {
            // The last of the model's thinking may say why.
            const last = (said || thinking).replace(/\s+/g, ' ').trim().slice(-300);
            throw new Error(rejected ? `The agent could not complete the draft. ${rejected.reason}`
              : last ? `The agent did not propose any edits. ${last}` : 'The agent did not propose any edits.');
          }
          const preview = snapshot();
          const unchecked = checklist?.checks.some(({ status }) => status !== 'met');
          if (rejected || outcome.stepLimitReached || unchecked) {
            pushLog(active, {
              status: 'warn',
              label: 'Draft ready with warnings',
            });
            active.ready = true;
            setDraft({ runId: active.runId, phase: 'ready', outcome: 'ready', message: rejected
              ? `Draft ready with a warning: ${rejected.reason}. Review and Accept or Reject.`
              : outcome.stepLimitReached ? 'Reached the step limit. Review the draft on canvas and Accept or Reject.'
                : 'Some draft checks still need review. Inspect the checklist and Accept or Reject.',
              edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist, reply });
            return;
          }
          if (autoApply) {
            pushLog(active, {
              status: 'ok',
              label: 'Animation applied',
            });
            commit(active, {
              runId: active.runId, phase: 'idle', outcome: 'applied', message: 'Animation applied. Undo to revert.',
              edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist, reply,
            });
            return;
          }
          pushLog(active, {
            status: 'ok',
            label: 'Draft ready to review',
          });
          active.ready = true;
          setDraft({
            runId: active.runId, phase: 'ready', outcome: 'ready', message: 'Draft ready to review.',
            edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist, reply,
          });
        } catch (error) {
          if (session.current !== active) return;
          if (active.stopped) {
            try { keepStopped(); } catch { cancel(); }
            return;
          }
          const err = message(error);
          pushLog(active, { status: 'error', label: 'Run failed', detail: err });
          if (active.variants.length > 0) { // finished work stays on offer
            offer(active, { beforeImage, usage, checklist, message: err });
            return;
          }
          const preservedEdits = [...edits];
          const preservedLog = [...active.log];
          discard();
          setDraft({ runId: active.runId, phase: 'error', outcome: 'error', message: err,
            edits: preservedEdits, log: preservedLog, checklist });
        }
      };
      void run();
    });
  };

  /** Puts variant `index` on the canvas by running its edits again on the document of before the run. */
  function show(active: Session, index: number): Pick<Draft, 'variant' | 'edits' | 'image'> {
    const { edits, image, motion, replay } = active.variants[index]!;
    core.rollback();
    core.begin();
    restoreTimeline(ui, active);
    for (const step of replay) step();
    active.edits = edits;
    active.moved = motion !== undefined;
    if (motion !== undefined) ui.set({ animation: motion, time: 0, keys: [], ...(!ui.get().preview && { mode: 'animate', tab: 'timeline' }) });
    return { variant: index, edits: [...edits], image };
  }

  /** Shows variant `index`. One whose edits no longer run is dropped, so the others stay on offer. */
  function present(active: Session, index: number, next: Draft) {
    try {
      const shown = show(active, index);
      const several = active.variants.length > 1;
      setDraft({ ...next, ...shown, variants: several ? active.variants.map(({ title, image }) => ({ title, image })) : undefined });
    } catch (error) {
      const [lost] = active.variants.splice(index, 1);
      const reason = `“${lost!.title}” could not be drawn again (${message(error)}).`;
      pushLog(active, { status: 'error', label: reason });
      if (active.variants.length > 0) {
        present(active, 0, { ...next, log: [...active.log], message: `${reason} Pick another variant.` });
        return;
      }
      discard();
      setDraft({ ...IDLE, runId: active.runId, phase: 'error', outcome: 'error', message: reason, log: [...active.log] });
    }
  }

  /** Ends the run with the finished variants on offer and the first on the canvas. */
  function offer(active: Session, { message: note, ...rest }: Partial<Draft>) {
    const count = active.variants.length;
    pushLog(active, { status: note ? 'warn' : 'ok', label: count > 1 ? `${count} variants ready to compare` : 'Draft ready to review' });
    active.ready = true;
    present(active, 0, {
      ...IDLE, runId: active.runId, phase: 'ready', outcome: 'ready', log: [...active.log], ...rest,
      message: [note, count > 1 ? `${count} variants are ready. Pick one to see it on the canvas, then accept it.` : 'One variant is ready to review.'].filter(Boolean).join(' '),
    });
  }

  const pick = (index: number) => {
    const active = session.current;
    if (!active?.ready || ui.get().preview || !active.variants[index]) return;
    present(active, index, draft);
  };

  const accept = () => {
    const active = session.current;
    if (!active?.ready || ui.get().preview) return;
    pushLog(active, { status: 'ok', label: 'Draft accepted' });
    const picked = active.variants.length > 1 ? active.variants[draft.variant ?? 0] : undefined;
    commit(active, { ...IDLE, runId: active.runId, outcome: 'applied', message: picked ? `Variant accepted: ${picked.title}.` : 'Draft accepted.', image: picked?.image, edits: [...active.edits], log: [...active.log] });
  };
  /** Stops the agent and keeps what it drew for review; with nothing drawn, or a finished draft, discards. */
  const stop = () => {
    const active = session.current;
    if (!active || active.ready || (active.edits.length === 0 && active.variants.length === 0)) return cancel();
    if (active.stopped) return;
    active.stopped = true;
    pushLog(active, { status: 'warn', label: 'Stopped' });
    active.abort.abort();
  };
  /** Tells the working agent something more. */
  const note = (text: string) => {
    const active = session.current;
    if (!active || active.ready || active.stopped || !text.trim()) return;
    pending.current.push(text.trim());
    setNotes((old) => [...old, { text: text.trim(), delivered: false }]);
  };
  /** The notes the run ended without reading, once. */
  const takeUnread = useCallback(() => {
    const unread = pending.current;
    pending.current = [];
    if (unread.length > 0) setNotes((old) => old.filter(({ delivered }) => delivered));
    return unread;
  }, []);
  /** Answers the question the agent is waiting on. */
  const answer = (text: string) => { if (text.trim()) session.current?.answer?.(text.trim()); };
  const asked = draft.questions?.at(-1);
  return { draft, notes, start, accept, pick, cancel, stop, note, takeUnread, clear, locked, answer,
    asking: draft.phase === 'running' && asked !== undefined && asked.answer === undefined,
    active: draft.phase === 'running' || draft.phase === 'ready' };
}
