import type { EditorCore } from '../core/editor-core';
import type { Command } from '../core/types';

export type Phase = 'preview' | 'commit';

/**
 * One field edit as one undo step. Previews re-apply `build()` from the start state inside one transaction (the
 * builder runs after the rollback, so it reads start bounds); commit closes it. A failed apply rolls back: no
 * transaction is ever left open.
 */
export class LiveEdit {
  #open = false;

  constructor(private readonly core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>) {}

  get open(): boolean { return this.#open; }

  change(build: () => Command[], phase: Phase): void {
    if (phase === 'commit' && !this.#open) {
      this.core.apply(build());
      return;
    }
    this.cancel();
    this.core.begin();
    this.#open = true;
    try {
      this.core.apply(build());
    } catch (e) {
      this.cancel();
      throw e;
    }
    if (phase === 'commit') {
      this.#open = false;
      this.core.commit();
    }
  }

  cancel(): void {
    if (!this.#open) return;
    this.#open = false;
    this.core.rollback();
  }
}
