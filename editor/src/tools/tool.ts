import type { Camera } from '../store/ui';

/** Canvas CSS px; `mod` = ⌘ or Ctrl. */
export interface PointerIn { x: number; y: number; shift: boolean; alt: boolean; mod: boolean; down: boolean }
export interface KeyIn { key: string; code: string; shift: boolean; alt: boolean; mod: boolean }

/** One pointer state machine per tool. */
export interface Tool {
  down(p: PointerIn): void;
  move(p: PointerIn): void;
  up(p: PointerIn): void;
  cancel(): void;
  key?(k: KeyIn): boolean; // true = handled
  finish?(): void; // ends a multi-gesture session (pen path), committing its work
  dblclick?(p: PointerIn): void;
  cursor(p: PointerIn): string;
  overlay?(ctx: CanvasRenderingContext2D, camera: Camera): void; // screen space, CSS px
}
