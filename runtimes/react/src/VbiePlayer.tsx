import { useEffect, useRef, type CSSProperties } from 'react';
import { VbiePlayer as WebPlayer, type VbieFit } from '@vbie/web';

export interface VbiePlayerProps {
  src: string;
  artboard?: string;
  stateMachine?: string;
  fit?: VbieFit;
  style?: CSSProperties;
  className?: string;
}

export function VbiePlayer({ src, artboard, stateMachine, fit, style, className }: VbiePlayerProps) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    let cancelled = false;
    let player: WebPlayer | undefined;
    WebPlayer.create({ canvas, src, artboard, stateMachine, fit }).then(
      (p) => {
        if (cancelled) p.destroy();
        else player = p;
      },
      (e) => {
        if (!cancelled) console.error('vbie: failed to create player', e);
      },
    );
    return () => {
      cancelled = true;
      player?.destroy();
    };
  }, [src, artboard, stateMachine, fit]);

  return <canvas ref={ref} style={style} className={className} />;
}
