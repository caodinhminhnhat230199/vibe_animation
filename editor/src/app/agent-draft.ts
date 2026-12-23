import { useCallback, useEffect, useRef, useState } from 'react';
import { runAgent, type DeepSeekRequest } from '../core/agent-client';
import { base64Bytes } from '../core/agent-reference';
import { analyzeReferenceFrame } from '../core/reference-analysis';
import { defaultRobotoBase64, preloadDefaultFont } from '../core/default-font';
import { DEFAULT_GATEWAY_URL, MODEL_LABELS } from '../core/agent-settings';
import type { DraftChecklist } from '../core/draft-checklist';
import type { EditorCore } from '../core/editor-core';
import { EditorError, type AgentToolResult } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import type { Edit } from './edit';

export interface DraftLogEntry {
  id: number;
  step?: number;
  status: 'info' | 'ok' | 'warn' | 'error';
  label: string;
  detail?: string;
  elapsedMs: number;
}
type TimelineState = Pick<UiState, 'mode' | 'animation' | 'time' | 'tab' | 'keys'>;
export type DraftOutcome = 'idle' | 'running' | 'ready' | 'applied' | 'discarded' | 'error';
interface Session {
  runId: number; abort: AbortController; generation: number; ready: boolean; timeline: TimelineState;
  /** The agent opened the timeline to show its motion. */
  moved: boolean;
  startedAt: number; nextLogId: number; log: DraftLogEntry[]; edits: string[];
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
}
const MAX_LOG_ENTRIES = 512;
const IDLE: Draft = { runId: 0, phase: 'idle', outcome: 'idle', message: '', edits: [], log: [] };
const EDITS: Record<string, string> = {
  create_shape: 'Create shape', set_property: 'Set property', add_keyframes: 'Add keyframes',
  set_interpolation: 'Set easing', create_state_machine: 'Create state machine', add_transition: 'Add transition',
  import_svg: 'Import SVG',
  clone_subtree: 'Clone subtree',
  layout_nodes: 'Layout nodes',
  animate_preset: 'Animate preset',
  build_interaction: 'Build interaction',
  morph_path: 'Morph path',
  repeat_node: 'Repeat node',
  particle_burst: 'Particle burst',
  follow_through: 'Follow through',
  motion_blur: 'Motion blur',
  sheen: 'Sheen',
  trace_reference: 'Trace reference',
  import_reference_parts: 'Import reference parts',
  rig_character: 'Rig character',
  import_reference_svg: 'Import reference SVG',
  mesh_image_part: 'Mesh image part',
};
const REFERENCE_TOOLS = new Set(['trace_reference', 'import_reference_parts', 'rig_character', 'analyze_reference', 'import_reference_svg']);
const MAX_REFERENCE_EDITS = 4;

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

function stepLabel(name: string, args: Record<string, unknown>): string {
  if (name === 'apply_commands' && Array.isArray(args.commands)) {
    const ops: string[] = [];
    for (const item of args.commands) {
      if (typeof item === 'object' && item !== null && typeof (item as { op?: unknown }).op === 'string') {
        const op = (item as { op: string }).op;
        if (!ops.includes(op)) ops.push(op);
      }
    }
    const preview = ops.slice(0, 3).join(', ') + (ops.length > 3 ? ', …' : '');
    return ops.length ? `apply_commands (${args.commands.length} ops: ${preview})` : `apply_commands (${args.commands.length} ops)`;
  }
  if (name === 'create_shape' && typeof args.kind === 'string') return `create_shape (${args.kind})`;
  if (name === 'set_property' && args.key !== undefined) return `set_property (id ${String(args.id ?? '?')} · ${String(args.key)})`;
  if (name === 'add_keyframes' && Array.isArray(args.keyframes)) return `add_keyframes (${args.keyframes.length} keys)`;
  if (name === 'render_frame' && args.width && args.height) return `render_frame (${String(args.width)}×${String(args.height)})`;
  if (name === 'render_strip' && args.count) return `render_strip (${String(args.count)} frames)`;
  if (name === 'clone_subtree' && args.count) return `clone_subtree (×${String(args.count)})`;
  if (name === 'layout_nodes' && typeof args.mode === 'string') return `layout_nodes (${args.mode})`;
  if (name === 'render_state_machine' && Array.isArray(args.steps)) return `render_state_machine (${args.steps.length} steps)`;
  if (name === 'animate_preset' && typeof args.preset === 'string') return `animate_preset (${args.preset})`;
  if (name === 'rig_character' && Array.isArray(args.parts)) return `rig_character (${args.parts.length} parts)`;
  return name;
}

function pushLog(active: Session, entry: Omit<DraftLogEntry, 'id' | 'elapsedMs'>): void {
  if (active.log.length >= MAX_LOG_ENTRIES) active.log.shift();
  active.log.push({
    ...entry,
    id: active.nextLogId++,
    elapsedMs: Math.max(0, Math.round(performance.now() - active.startedAt)),
  });
}

function hasDefaultFontlessText(command: unknown): boolean {
  if (typeof command !== 'object' || command === null) return false;
  const item = command as { op?: unknown; fontId?: unknown; commands?: unknown };
  if (item.op === 'addText' && item.fontId == null) return true;
  return item.op === 'keyed' && Array.isArray(item.commands) && item.commands.some(hasDefaultFontlessText);
}

function needsDefaultFont(name: string, args: Record<string, unknown>): boolean {
  return name === 'apply_commands' && Array.isArray(args.commands) && args.commands.some(hasDefaultFontlessText);
}

function errorHint(text: string): string | undefined {
  if (/boolChange/i.test(text)) return 'Use "setTrue", "setFalse", or "toggle" for ListenerAction setBool change.';
  if (/pointerEvent/i.test(text)) return 'Use "down", "up", "enter", "exit", or "move" for pointerEvent.';
  if (/\b(op|operator)\b/i.test(text) && /enum/i.test(text)) {
    return 'Use "equal", "notEqual", "less", "lessOrEqual", "greater", or "greaterOrEqual" for condition operator.';
  }
  if (/\bloop\b/i.test(text) && /enum/i.test(text)) return 'Use "oneShot", "loop", or "pingPong" for animation loop.';
  if (/Shape has no property/i.test(text)) {
    return 'Shape is a container; use setSize in apply_commands or set width/height/cornerRadius on its child geometry ID from get_document_summary.';
  }
  if (/expects a color/i.test(text)) return 'Colors must be #RRGGBB or #AARRGGBB (alpha first, e.g. #402EFF7B).';
  return undefined;
}

function changes(name: string, args: Record<string, unknown>): string[] {
  if (Object.hasOwn(EDITS, name)) return [EDITS[name]!];
  if (name !== 'apply_commands' || !Array.isArray(args.commands)) return [];
  return args.commands.map((command: { op: string }) => {
    const label = command.op.replace(/[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`);
    return label.charAt(0).toUpperCase() + label.slice(1);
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
      if (event.key !== 'Escape' || !locked() || ui.get().preview) return;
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
        startedAt: performance.now(), nextLogId: 1, log: [], edits: [],
      };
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
      let streamText = '';
      let usage: DraftUsage | undefined;
      let rejected: { name: string; reason: string } | undefined;
      let stepCount = 0;
      let referenceEdits = 0;
      let referenceAnalyses = 0;
      let checklist: DraftChecklist | undefined;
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
          const outcome = await runAgent({
            url: gatewayUrl || DEFAULT_GATEWAY_URL,
            prompt: prompt.trim(), deepseek: preparedDeepseek, signal: active.abort.signal,
            tools: core.toolDefinitions().map(({ name }) => name)
              .filter((name) => (hasStill || !REFERENCE_TOOLS.has(name)) && (hasSvg || name !== 'import_reference_svg')),
            onPlan: (text) => {
              if (session.current !== active) return;
              pushLog(active, { status: 'info', label: text });
              setDraft((old) => ({ ...old, message: text, log: [...active.log] }));
            },
            onChecklist: (value) => {
              if (session.current !== active) return;
              checklist = value;
              setDraft((old) => ({ ...old, checklist }));
            },
            onDelta: (_channel, text) => {
              if (session.current !== active) return;
              streamText = (streamText + text).slice(-2000);
              setDraft((old) => ({ ...old, streamText }));
            },
            onStage: ({ stage, model, effort }) => {
              if (session.current !== active) return;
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
            execute: (name, args) => {
              if (session.current !== active || core.generation !== active.generation) {
                throw new Error('The draft closed before the tool ran.');
              }
              stepCount++;
              const step = stepCount;
              const label = stepLabel(name, args);
              const isEditTool = name === 'apply_commands' || Object.hasOwn(EDITS, name);
              let result: AgentToolResult;
              try {
                if (deepseek && needsDefaultFont(name, args) && core.fonts().length === 0) {
                  try {
                    core.callTool('apply_commands', {
                      commands: [{ op: 'addFont', name: 'Roboto Regular', bytes: defaultRobotoBase64() }],
                    }, selection);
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
                } else {
                  result = core.callTool(name, args, selection);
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
              setDraft((old) => ({ ...old, image, edits: [...edits], log: [...active.log], streamText, usage }));
              return result;
            },
          });
          if (session.current !== active) return;
          if (deepseek && !core.validate().valid) throw new Error('The agent produced an invalid draft.');
          if (edits.length === 0) {
            // A live model that answered in words: its own words say why (a question, a quota notice).
            const said = streamText.replace(/\s+/g, ' ').trim().slice(-300);
            throw new Error(rejected ? `The agent could not complete the draft. ${rejected.reason}`
              : said ? `The agent did not propose any edits. ${said}` : 'The agent did not propose any edits.');
          }
          const preview = motion ? core.renderStrip({ animation: motion.id, from: 0, to: motion.duration,
            count: 3, width: 128, height: 128 }) : image ?? core.renderFrame(128, 128);
          const unchecked = checklist?.checks.some(({ status }) => status !== 'met');
          if (rejected || outcome.stepLimitReached || unchecked) {
            pushLog(active, {
              status: 'warn',
              label: 'Draft ready with warnings',
              detail: `${stepCount} step(s), ${edits.length} change(s)`,
            });
            active.ready = true;
            setDraft({ runId: active.runId, phase: 'ready', outcome: 'ready', message: rejected
              ? `Draft ready with a warning: ${rejected.reason}. Review and Accept or Reject.`
              : outcome.stepLimitReached ? 'Reached the step limit. Review the draft on canvas and Accept or Reject.'
                : 'Some draft checks still need review. Inspect the checklist and Accept or Reject.',
              edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist });
            return;
          }
          if (autoApply) {
            pushLog(active, {
              status: 'ok',
              label: 'Animation applied',
              detail: `${stepCount} step(s), ${edits.length} change(s)`,
            });
            commit(active, {
              runId: active.runId, phase: 'idle', outcome: 'applied', message: 'Animation applied. Undo to revert.',
              edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist,
            });
            return;
          }
          pushLog(active, {
            status: 'ok',
            label: 'Draft ready to review',
            detail: `${stepCount} step(s), ${edits.length} change(s)`,
          });
          active.ready = true;
          setDraft({
            runId: active.runId, phase: 'ready', outcome: 'ready', message: 'Draft ready to review.',
            edits: [...edits], log: [...active.log], image: preview, beforeImage, usage, checklist,
          });
        } catch (error) {
          if (session.current !== active) return;
          const err = message(error);
          pushLog(active, { status: 'error', label: 'Run failed', detail: err });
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

  const accept = () => {
    const active = session.current;
    if (!active?.ready || ui.get().preview) return;
    pushLog(active, { status: 'ok', label: 'Draft accepted' });
    commit(active, { ...IDLE, runId: active.runId, outcome: 'applied', message: 'Draft accepted.', edits: [...active.edits], log: [...active.log] });
  };
  return { draft, start, accept, cancel, clear, locked, active: draft.phase === 'running' || draft.phase === 'ready' };
}
