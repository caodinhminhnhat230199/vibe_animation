import { useEffect } from 'react';
import type { EditorCore } from '../core/editor-core';
import { clipText, readClip } from '../io/clipboard';
import { isImage } from '../io/image';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { editable } from './dom';
import type { Edit } from './edit';
import { pruneSelection, topmost } from './selection';

/** A dialog is open: the document behind it takes no copy or paste. */
const behindDialog = () => document.querySelector('[aria-modal="true"]') !== null;

export function useClipboard(core: EditorCore, ui: Store<UiState>, { edit, importText, importImages, report, agentLocked }: {
  edit: Edit; importText: (svg: string, name: string) => void; importImages: (files: File[]) => Promise<void>; report: (e: unknown) => void; agentLocked: () => boolean;
}): void {
  // ⌘C/⌘V through the DOM clipboard events (Call 22); a focused field keeps the browser's own text copy/paste.
  useEffect(() => {
    const ac = new AbortController();
    window.addEventListener('copy', (e) => {
      // `edit` would discard an open draft, and the text copied then is the chat's.
      if (ui.get().preview || agentLocked() || behindDialog() || editable(e.target) || !e.clipboardData) return;
      try {
        edit(() => {
          const s = ui.get();
          const inTimeline = document.activeElement?.closest('.timeline') !== null;
          if (inTimeline && s.mode === 'animate' && s.keys.length > 0) {
            e.clipboardData?.setData('text/plain', clipText(core.copyKeyframes(s.keys)));
            e.preventDefault();
            return;
          }
          pruneSelection(ui, core); // an undo may have removed some
          const ids = topmost(core.tree(), ui.get().selection);
          if (ids.length === 0) return;
          e.clipboardData?.setData('text/plain', clipText(core.copy(ids, s.mode === 'animate')));
          e.preventDefault();
        });
      } catch (err) {
        report(err);
      }
    }, { signal: ac.signal });
    window.addEventListener('paste', (e) => {
      if (ui.get().preview || behindDialog() || editable(e.target) || !e.clipboardData) return;
      const clip = readClip(e.clipboardData.getData('text/plain'));
      if (!clip) {
        const pictures = [...(e.clipboardData.files ?? [])].filter(isImage); // a screenshot or a copied picture
        if (pictures.length === 0) return; // not ours: ignored
        e.preventDefault();
        void importImages(pictures).catch(report);
        return;
      }
      e.preventDefault();
      try {
        if (clip.kind === 'svg') return importText(clip.svg, 'SVG');
        if (clip.kind === 'keyframes') {
          edit(() => {
            const s = ui.get();
            if (s.mode !== 'animate' || s.animation === null || clip.keyframes.length === 0) return;
            const created = core.apply([{
              op: 'pasteKeyframes',
              animationId: s.animation,
              time: s.time,
              keyframes: clip.keyframes,
            }]);
            if (created.length > 0) ui.set({ keys: created });
          });
          return;
        }
        edit(() => {
          const board = core.artboard();
          if (board) {
            ui.set({
              selection: core.apply([{
                op: 'paste',
                parentId: board.id,
                objects: clip.objects,
                source: clip.source,
                ...(clip.keyframes && { preserveKeyframes: true, keyframes: clip.keyframes }),
              }]),
            });
          }
        });
      } catch (err) {
        report(err);
      }
    }, { signal: ac.signal });
    return () => ac.abort();
  }, [core, ui, edit, importText, importImages, report, agentLocked]);
}
