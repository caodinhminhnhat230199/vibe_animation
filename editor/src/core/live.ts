import type { EditorCore } from './editor-core';
import { EditorError, type Command } from './types';

export type Phase = 'preview' | 'commit';

const opened = new Set<LiveEdit>();

/**
 * Commits every open LiveEdit but `keep`, each as its own undo step. A change from elsewhere (paste, a panel field)
 * must not land inside another edit's transaction, where the next preview would roll it back.
 */
export function commitOpen(keep?: LiveEdit): void {
  for (const live of [...opened]) if (live !== keep) live.commit();
}

/** Whether a gesture or a pen path is in progress. */
export const editing = (): boolean => opened.size > 0;

/**
 * One live gesture (a panel scrub or color drag, a tool drag) as one undo step. Previews re-apply `build()` from the
 * start state inside one transaction (the builder runs after the rollback, so it reads start bounds); commit closes
 * it. A failed apply rolls back: no transaction is ever left open.
 */
export class LiveEdit {
  #open = false;
  #last: Command[] | null = null; // the last batch `drag` applied

  constructor(private readonly core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>) {}

  get open(): boolean { return this.#open; }

  #set(open: boolean): void {
    this.#open = open;
    if (open) opened.add(this);
    else {
      opened.delete(this);
      this.#last = null;
    }
  }

  /** Returns the ids the last apply created. */
  change(build: () => Command[], phase: Phase): number[] {
    if (phase === 'commit' && !this.#open) return this.core.apply(build());
    this.cancel();
    this.core.begin();
    this.#set(true);
    let ids: number[];
    try {
      ids = this.core.apply(build());
    } catch (e) {
      this.cancel();
      throw e;
    }
    if (phase === 'commit') this.commit();
    return ids;
  }

  /** A tool drag's preview: a batch the core rejects keeps the last one that applied (the last valid pose). */
  drag(cmds: Command[]): void {
    const last = this.#last;
    this.cancel();
    this.core.begin();
    this.#set(true);
    try {
      this.core.apply(cmds);
      this.#last = cmds;
    } catch (e) {
      if (!(e instanceof EditorError) || !last) {
        this.cancel();
        if (e instanceof EditorError) return; // nothing valid yet: the start state
        throw e;
      }
      this.core.apply(last); // the rejected batch changed nothing: re-apply the last valid pose
      this.#last = last;
    }
  }

  commit(): void {
    if (!this.#open) return;
    this.#set(false);
    this.core.commit();
  }

  cancel(): void {
    if (!this.#open) return;
    this.#set(false);
    this.core.rollback();
  }
}
