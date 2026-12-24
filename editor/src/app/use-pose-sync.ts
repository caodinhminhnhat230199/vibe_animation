import { useEffect } from 'react';
import type { EditorCore } from '../core/editor-core';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { poseOf, pruneAnimation } from './animate';
import { pruneMachine } from './machine';

/** Keeps the core's pose, and the UI's animation and machine, valid against each other. */
export function usePoseSync(core: EditorCore, ui: Store<UiState>, { exitPreview, restartPreview, agentLocked, agentActive, preview }: {
  exitPreview: (status?: string) => void; restartPreview: () => void; agentLocked: () => boolean; agentActive: boolean; preview: boolean;
}): void {
  // The pose follows the UI (Call 8). Every core notification first prunes the UI against the document, in the
  // same call stack: the core drops a pose whose animation went away (undo, open), and no later UI change may set
  // it back. setPose is a no-op when equal, so the nested notifications settle.
  useEffect(() => {
    const sync = () => { if (!ui.get().preview) core.setPose(poseOf(ui.get())); };
    let lastDocRev = core.docRevision;
    const unsubUi = ui.subscribe(sync);
    const unsubCore = core.subscribe(() => {
      if (ui.get().preview && !core.playing) {
        // A running agent edits the document under the preview: play the new version.
        if (agentLocked()) restartPreview();
        else exitPreview('Preview stopped');
      }
      if (core.docRevision !== lastDocRev) {
        lastDocRev = core.docRevision;
        pruneAnimation(ui, core.animations(), agentLocked());
        pruneMachine(ui, core.stateMachines());
      }
      sync();
    });
    pruneAnimation(ui, core.animations());
    pruneMachine(ui, core.stateMachines());
    sync();
    return () => {
      unsubUi();
      unsubCore();
    };
  }, [core, ui, exitPreview, restartPreview, agentLocked]);
  // Once a draft or a preview ends, Animate needs an animation again.
  useEffect(() => {
    if (!agentActive && !preview) pruneAnimation(ui, core.animations());
  }, [core, ui, agentActive, preview]);
}
