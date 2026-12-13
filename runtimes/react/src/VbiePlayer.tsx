import { forwardRef, useEffect, useImperativeHandle, useInsertionEffect, useRef, type CanvasHTMLAttributes } from 'react';
import { VbiePlayer as WebPlayer, type VbieEvent, type VbieFit, type VbieInput } from '@vbie/web';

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
}

export interface VbiePlayerProps extends Omit<CanvasHTMLAttributes<HTMLCanvasElement>, 'src'> {
  src: string;
  artboard?: string;
  stateMachine?: string;
  fit?: VbieFit;
  onEvent?: (e: VbieEvent) => void;
}

type Call = (p: WebPlayer) => void;

export const VbiePlayer = forwardRef<VbieHandle, VbiePlayerProps>(function VbiePlayer(
  { src, artboard, stateMachine, fit, onEvent, ...canvasProps },
  ref,
) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const player = useRef<WebPlayer>();
  // Calls made before the player exists, replayed in order. undefined while no effect is live
  // (unmounted, between a cleanup and the next effect, or create failed): calls are dropped.
  const queue = useRef<Call[] | undefined>([]);
  const onEventRef = useRef(onEvent);
  useInsertionEffect(() => {
    onEventRef.current = onEvent; // read at delivery, so a new handler applies without recreating the player
  });

  useImperativeHandle(ref, () => {
    const run = (call: Call) => (player.current ? call(player.current) : void queue.current?.push(call));
    return {
      play: () => run((p) => p.play()),
      pause: () => run((p) => p.pause()),
      reset: () => run((p) => p.reset()),
      setBool: (name, value) => run((p) => p.setBool(name, value)),
      setNumber: (name, value) => run((p) => p.setNumber(name, value)),
      fireTrigger: (name) => run((p) => p.fireTrigger(name)),
      getBool: (name) => player.current?.getBool(name),
      getNumber: (name) => player.current?.getNumber(name),
      inputs: () => player.current?.inputs() ?? [],
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let cancelled = false;
    queue.current ??= []; // keeps mount-time calls; a recreated player starts empty (cleanup cleared it)
    WebPlayer.create({ canvas, src, artboard, stateMachine, fit }).then(
      (p) => {
        if (cancelled) return p.destroy();
        player.current = p;
        p.on('event', (e) => onEventRef.current?.(e));
        const calls = queue.current ?? [];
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
    };
  }, [src, artboard, stateMachine, fit]);

  return <canvas ref={canvasRef} {...canvasProps} />;
});
