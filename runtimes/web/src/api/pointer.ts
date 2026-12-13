export type VbiePointerKind = 'down' | 'up' | 'move' | 'leave';

/** Core `PointerKind` codes. */
export const POINTER_KIND: Record<VbiePointerKind, number> = { down: 0, up: 1, move: 2, leave: 3 };

/**
 * Maps a DOM pointer event to core pointer kinds. A non-mouse `pointerup` also leaves: a finger
 * or pen that lifts has no hover, so the listeners see it exit.
 */
export function pointerKinds(domType: string, pointerType: string): VbiePointerKind[] {
  switch (domType) {
    case 'pointerdown':
      return ['down'];
    case 'pointermove':
      return ['move'];
    case 'pointerup':
      return pointerType === 'mouse' ? ['up'] : ['up', 'leave'];
    case 'pointerleave':
    case 'pointercancel':
      return ['leave'];
    default:
      return [];
  }
}
