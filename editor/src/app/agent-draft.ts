import { useCallback, useEffect, useRef, useState } from 'react';
import { runAgent, type DeepSeekRequest } from '../core/agent-client';
import { defaultRobotoBase64, preloadDefaultFont } from '../core/default-font';
import type { EditorCore } from '../core/editor-core';
import { EditorError, type AgentToolResult } from '../core/types';
import type { Store } from '../store/store';
import type { Mode, UiState } from '../store/ui';
import type { Edit } from './edit';

type TimelineState = Pick<UiState, 'mode' | 'animation' | 'time' | 'tab' | 'keys'>;
interface Session { abort: AbortController; generation: number; mode: Mode; ready: boolean; timeline: TimelineState }
interface Draft { phase: 'idle' | 'running' | 'ready' | 'error'; message: string; edits: string[]; image?: Uint8Array }
const IDLE: Draft = { phase: 'idle', message: '', edits: [] };
const EDITS: Record<string, string> = {
  create_shape: 'Create shape', set_property: 'Set property', add_keyframes: 'Add keyframes',
  set_interpolation: 'Set easing', create_state_machine: 'Create state machine', add_transition: 'Add transition',
};
const message = (error: unknown) => error instanceof Error ? error.message : String(error);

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

export function useAgentDraft(core: EditorCore, ui: Store<UiState>, edit: Edit) {
  const session = useRef<Session | null>(null);
  const runningTool = useRef(false);
  const [draft, setDraft] = useState(IDLE);
  const locked = useCallback(() => session.current !== null, []);
  const discard = useCallback(() => {
    const active = session.current;
    if (!active) return;
    session.current = null;
    active.abort.abort();
    if (core.generation === active.generation) {
      core.rollback();
      ui.set(active.timeline);
    }
  }, [core, ui]);
  const cancel = useCallback(() => {
    if (!session.current) return;
    discard();
    setDraft({ ...IDLE, message: 'Draft discarded.' });
  }, [discard]);

  useEffect(() => {
    const stop = core.subscribe(() => {
      const active = session.current;
      if (active && core.generation !== active.generation) cancel();
    });
    const stopUi = ui.subscribe(() => {
      const active = session.current;
      if (!active) return;
      const state = ui.get();
      if (state.preview || state.playing) {
        cancel();
        return;
      }
      if (state.mode !== active.mode) {
        if (runningTool.current) {
          active.mode = state.mode;
          return;
        }
        cancel();
      }
    });
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || !locked()) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      cancel();
    };
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('keydown', escape, true);
      stop();
      stopUi();
      discard();
    };
  }, [core, ui, cancel, discard, locked]);

  function commit(active: Session, completed: Draft) {
    edit(() => {
      if (session.current !== active) return;
      session.current = null;
      try {
        core.commit();
        setDraft(completed);
      } catch (error) {
        ui.set(active.timeline);
        setDraft({ ...IDLE, phase: 'error', message: message(error) });
      }
    });
  }

  const start = (prompt: string, deepseek?: DeepSeekRequest, autoApply = false) => {
    if (locked() || ui.get().preview || !prompt.trim()) return;
    edit(() => {
      try { core.begin(); } catch (error) {
        setDraft({ ...IDLE, phase: 'error', message: message(error) });
        return;
      }
      const { mode, animation, time, tab, keys } = ui.get();
      const active: Session = { abort: new AbortController(), generation: core.generation,
        mode, ready: false, timeline: { mode, animation, time, tab, keys } };
      session.current = active;
      setDraft({ ...IDLE, phase: 'running', message: 'Preparing draft…' });
      const selection = [...ui.get().selection];
      const existingAnimations = new Set(core.animations().map(({ id }) => id));
      let motion: ReturnType<EditorCore['animations']>[number] | undefined;
      const selectMotion = (next: typeof motion) => {
        if (next && next.id !== motion?.id) {
          active.mode = 'animate';
          ui.set({ mode: 'animate', animation: next.id, time: 0, tab: 'timeline', keys: [] });
        }
        motion = next;
      };
      const edits: string[] = [];
      let image: Uint8Array | undefined;
      let rejected: { name: string; reason: string } | undefined;
      const fontReady = deepseek ? preloadDefaultFont() : null;
      const run = async () => {
        try {
          if (fontReady) await fontReady.catch(() => null);
          const outcome = await runAgent({
            url: import.meta.env.VITE_VBIE_AGENT_URL ?? 'http://127.0.0.1:8787',
            prompt: prompt.trim(), deepseek, signal: active.abort.signal, tools: core.toolDefinitions().map(({ name }) => name),
            onPlan: (text) => {
              if (session.current === active) setDraft((old) => ({ ...old, message: text }));
            },
            execute: (name, args) => {
              if (session.current !== active || core.generation !== active.generation || ui.get().preview) {
                throw new Error('The draft closed before the tool ran.');
              }
              const isEditTool = name === 'apply_commands' || Object.hasOwn(EDITS, name);
              let result: AgentToolResult;
              try {
                runningTool.current = true;
                if (deepseek && needsDefaultFont(name, args) && core.fonts().length === 0) {
                  try {
                    core.callTool('apply_commands', {
                      commands: [{ op: 'addFont', name: 'Roboto Regular', bytes: defaultRobotoBase64() }],
                    }, selection);
                  } catch {
                    // Let addText proceed if default font loading failed.
                  }
                }
                result = core.callTool(name, args, selection);
              } catch (error) {
                if (!deepseek || !(error instanceof EditorError)
                  || error.code === 'transactionOpen' || error.code === 'noTransaction') throw error;
                const reason = error.message.slice(0, 512);
                const hint = errorHint(reason);
                if (isEditTool) {
                  rejected = { name, reason };
                  setDraft((old) => ({ ...old, message: 'The agent is correcting a rejected edit…' }));
                }
                return { kind: 'json', value: { error: { code: error.code, message: reason, ...(hint ? { hint } : {}) } } };
              } finally {
                runningTool.current = false;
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
              setDraft((old) => ({ ...old, image, edits: [...edits] }));
              return result;
            },
          });
          if (session.current !== active) return;
          if (deepseek && !core.validate().valid) throw new Error('The agent produced an invalid draft.');
          if (edits.length === 0) {
            throw new Error(rejected ? `The agent could not complete the draft. ${rejected.reason}` : 'The agent did not propose any edits.');
          }
          const preview = motion ? core.renderStrip({ animation: motion.id, from: 0, to: motion.duration,
            count: 3, width: 128, height: 128 }) : image ?? core.renderFrame(128, 128);
          if (rejected || outcome.stepLimitReached) {
            active.ready = true;
            setDraft({ phase: 'ready', message: rejected
              ? `Draft ready with a warning: ${rejected.reason}. Review and Accept or Reject.`
              : 'Reached the step limit. Review the draft on canvas and Accept or Reject.',
              edits, image: preview });
            return;
          }
          if (autoApply) {
            commit(active, { phase: 'idle', message: 'Animation applied. Undo to revert.', edits, image: preview });
            return;
          }
          active.ready = true;
          setDraft({ phase: 'ready', message: 'Draft ready to review.', edits, image: preview });
        } catch (error) {
          if (session.current !== active) return;
          discard();
          setDraft({ ...IDLE, phase: 'error', message: message(error) });
        }
      };
      void run();
    });
  };

  const accept = () => {
    const active = session.current;
    if (active?.ready && !ui.get().preview) commit(active, { ...IDLE, message: 'Draft accepted.' });
  };
  return { draft, start, accept, cancel, locked, active: draft.phase === 'running' || draft.phase === 'ready' };
}
