import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { panBy } from '../viewport/camera';
import type { PointerIn, Tool } from './tool';

/** Drag pans the camera by the pointer delta. */
export class HandTool implements Tool {
  private last: [number, number] | null = null;

  constructor(private readonly ui: Store<UiState>) {}

  down(p: PointerIn): void {
    this.last = [p.x, p.y];
  }

  move(p: PointerIn): void {
    if (!this.last) return;
    const [lx, ly] = this.last;
    this.last = [p.x, p.y];
    this.ui.set((s) => ({ camera: panBy(s.camera, p.x - lx, p.y - ly) }));
  }

  up(): void {
    this.last = null;
  }

  cancel(): void {
    this.last = null;
  }

  cursor(): string {
    return this.last ? 'grabbing' : 'grab';
  }
}
