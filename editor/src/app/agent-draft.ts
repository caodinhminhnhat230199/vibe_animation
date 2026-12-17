import { useCallback, useEffect, useRef, useState } from 'react';
import { runAgent, type DeepSeekRequest } from '../core/agent-client';
import type { EditorCore } from '../core/editor-core';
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
      const state = ui.get();
      if (active && (state.preview || state.playing || state.mode !== active.mode)) cancel();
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

  const start = (prompt: string, deepseek?: DeepSeekRequest) => {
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
      const run = async () => {
        try {
          await runAgent({
            url: import.meta.env.VITE_VBIE_AGENT_URL ?? 'http://127.0.0.1:8787',
            prompt: prompt.trim(), deepseek, signal: active.abort.signal, tools: core.toolDefinitions().map(({ name }) => name),
            onPlan: (text) => {
              if (session.current === active) setDraft((old) => ({ ...old, message: text }));
            },
            execute: (name, args) => {
              if (session.current !== active || core.generation !== active.generation || ui.get().preview) {
                throw new Error('The draft closed before the tool ran.');
              }
              const result = core.callTool(name, args, selection);
              active.abort.signal.throwIfAborted();
              const applied = changes(name, args);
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
          if (edits.length === 0) throw new Error('The agent did not propose any edits.');
          const preview = motion ? core.renderStrip({ animation: motion.id, from: 0, to: motion.duration,
            count: 3, width: 128, height: 128 }) : image ?? core.renderFrame(128, 128);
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
    if (!session.current?.ready || ui.get().preview) return;
    edit(() => {
      session.current = null;
      try {
        core.commit();
        setDraft({ ...IDLE, message: 'Draft accepted.' });
      } catch (error) {
        setDraft({ ...IDLE, phase: 'error', message: message(error) });
      }
    });
  };
  return { draft, start, accept, cancel, locked, active: draft.phase === 'running' || draft.phase === 'ready' };
}
