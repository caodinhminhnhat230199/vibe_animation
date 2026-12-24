import { useRef, useState, type RefObject } from 'react';
import type { VbieHandle } from './VbiePlayer';

/** A stable handle for `<VbiePlayer ref={vbie.ref} />`; calls before load are queued by the player. */
export function useVbie(): VbieHandle & { ref: RefObject<VbieHandle> } {
  const ref = useRef<VbieHandle>(null);
  const [vbie] = useState(() => ({
    ref,
    play: () => ref.current?.play(),
    pause: () => ref.current?.pause(),
    reset: () => ref.current?.reset(),
    setBool: (name: string, value: boolean) => ref.current?.setBool(name, value),
    setNumber: (name: string, value: number) => ref.current?.setNumber(name, value),
    fireTrigger: (name: string) => ref.current?.fireTrigger(name),
    getBool: (name: string) => ref.current?.getBool(name),
    getNumber: (name: string) => ref.current?.getNumber(name),
    inputs: () => ref.current?.inputs() ?? [],
    setText: (name: string, value: string) => ref.current?.setText(name, value),
    getText: (name: string) => ref.current?.getText(name),
    key: (keyCode: string, down: boolean) => ref.current?.key(keyCode, down),
    viewModel: () => ref.current?.viewModel(),
    toBlob: (width: number, height: number) => ref.current?.toBlob(width, height),
  }));
  return vbie;
}
