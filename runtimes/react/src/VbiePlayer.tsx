import { forwardRef, useEffect, useImperativeHandle, useInsertionEffect, useRef, type CanvasHTMLAttributes } from 'react';
import { VbiePlayer as WebPlayer, type VbieEvent, type VbieFit, type VbieInput, type VbieViewModel } from '@vbie/web';

/** ViewModel operations available while the React player loads. */
export type VbieViewModelHandle = Pick<VbieViewModel, keyof VbieViewModel>;

export interface VbieHandle {
  play(): void;
  pause(): void;
  reset(): void;
  setBool(name: string, value: boolean): void;
  setNumber(name: string, value: number): void;
  fireTrigger(name: string): void;
  getBool(name: string): boolean | undefined;
  getNumber(name: string): number | undefined;
  inputs(): VbieInput[];
  setText(name: string, value: string): void;
  getText(name: string): string | undefined;
  key(keyCode: string, down: boolean): void;
  viewModel(): VbieViewModelHandle | undefined;
  /** The current pose as a PNG; undefined before the player has loaded. */
  toBlob(width: number, height: number): Promise<Blob> | undefined;
}

export interface VbiePlayerProps extends Omit<CanvasHTMLAttributes<HTMLCanvasElement>, 'src'> {
  src: string;
  artboard?: string;
  stateMachine?: string;
  fit?: VbieFit;
  /** Playback rate 0..=8; default 1. Changing it does not recreate the player. */
  speed?: number;
  onEvent?: (e: VbieEvent) => void;
}

type Call = (p: WebPlayer) => void;

/** Queue key of play/pause: the last one wins. */
const PLAYING = Symbol('playing');

export const VbiePlayer = forwardRef<VbieHandle, VbiePlayerProps>(function VbiePlayer(
  { src, artboard, stateMachine, fit, speed = 1, onEvent, ...canvasProps },
  ref,
) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const speedRef = useRef(speed);
  const player = useRef<WebPlayer>();
  const viewModel = useRef<VbieViewModel>();
  // Calls made before the player exists, replayed in insertion order. Like Flutter, sets keep only
  // the last value per (kind, name) at the place of the first, play/pause the last one, and a reset
  // drops the inputs queued before it. undefined while no effect is live (unmounted, between a
  // cleanup and the next effect, or create failed): calls are dropped.
  const queue = useRef<Map<unknown, Call> | undefined>(new Map());
  const onEventRef = useRef(onEvent);
  useInsertionEffect(() => {
    onEventRef.current = onEvent; // read at delivery, so a new handler applies without recreating the player
  });

  useImperativeHandle(ref, () => {
    // A fresh object key never collapses (triggers, reset).
    const run = (call: Call, key: unknown = {}) =>
      player.current ? call(player.current) : void queue.current?.set(key, call);
    const model: VbieViewModelHandle = {
      properties: () => viewModel.current?.properties() ?? [],
      setNumber: (name, value) => {
        // A non-finite number should not replace a valid pending value.
        if (viewModel.current || Number.isFinite(value)) {
          run(() => viewModel.current?.setNumber(name, value), `vmNumber ${name}`);
        }
      },
      getNumber: (name) => viewModel.current?.getNumber(name),
      setBool: (name, value) => run(() => viewModel.current?.setBool(name, value), `vmBool ${name}`),
      getBool: (name) => viewModel.current?.getBool(name),
      setString: (name, value) => run(() => viewModel.current?.setString(name, value), `vmString ${name}`),
      getString: (name) => viewModel.current?.getString(name),
      setColor: (name, value) => run(() => viewModel.current?.setColor(name, value), `vmColor ${name}`),
      getColor: (name) => viewModel.current?.getColor(name),
      fireTrigger: (name) => run(() => viewModel.current?.fireTrigger(name)),
    };
    return {
      play: () => run((p) => p.play(), PLAYING),
      pause: () => run((p) => p.pause(), PLAYING),
      reset: () => {
        const q = player.current ? undefined : queue.current;
        for (const key of q?.keys() ?? []) if (key !== PLAYING) q?.delete(key);
        run((p) => p.reset());
      },
      setBool: (name, value) => run((p) => p.setBool(name, value), `bool ${name}`),
      setNumber: (name, value) => run((p) => p.setNumber(name, value), `number ${name}`),
      fireTrigger: (name) => run((p) => p.fireTrigger(name)),
      getBool: (name) => player.current?.getBool(name),
      getNumber: (name) => player.current?.getNumber(name),
      inputs: () => player.current?.inputs() ?? [],
      setText: (name, value) => run((p) => p.setText(name, value), `text ${name}`),
      getText: (name) => player.current?.getText(name),
      key: (keyCode, down) => run((p) => p.key(keyCode, down)),
      viewModel: () => model,
      toBlob: (width, height) => player.current?.toBlob(width, height),
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let cancelled = false;
    queue.current ??= new Map(); // keeps mount-time calls; a recreated player starts empty (cleanup cleared it)
    WebPlayer.create({ canvas, src, artboard, stateMachine, fit }).then(
      (p) => {
        if (cancelled) return p.destroy();
        player.current = p;
        p.speed = speedRef.current;
        viewModel.current = p.viewModel();
        p.on('event', (e) => onEventRef.current?.(e));
        const calls = [...(queue.current?.values() ?? [])];
        queue.current = undefined;
        for (const call of calls) call(p);
      },
      (e) => {
        if (cancelled) return;
        queue.current = undefined;
        console.error('vbie: failed to create player', e);
      },
    );
    return () => {
      cancelled = true;
      queue.current = undefined;
      player.current?.destroy();
      player.current = undefined;
      viewModel.current = undefined;
    };
  }, [src, artboard, stateMachine, fit]);

  useEffect(() => {
    speedRef.current = speed;
    if (player.current) player.current.speed = speed;
  }, [speed]);

  return <canvas ref={canvasRef} {...canvasProps} />;
});
