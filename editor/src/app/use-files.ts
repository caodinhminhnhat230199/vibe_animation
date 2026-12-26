import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { EditorCore } from '../core/editor-core';
import { editing } from '../core/live';
import { EditorError, type Pt2 } from '../core/types';
import { importMessage, MAX_SVG_BYTES, TOO_BIG } from '../io/clipboard';
import { exportName, FileTooLarge, isAbort, openFile, saveFile, saveName, SOURCE_TYPES } from '../io/files';
import { FIGMA_TOO_BIG, figmaImportMessage, MAX_FIGMA_BYTES } from '../io/figma';
import { IMAGE_TOO_BIG, imageBytes, isImage, MAX_IMAGE_FILE_BYTES } from '../io/image';
import { MAX_PSD_BYTES, PSD_TOO_BIG, psdImportMessage } from '../io/psd';
import { savedView, viewBlock } from '../io/view';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { pruneAnimation } from './animate';
import type { Edit } from './edit';
import { pruneMachine } from './machine';
import { pruneSelection } from './selection';
import type { FileActions } from './Toolbar';

export interface SavedRevision { revision: number; set: (revision: number) => void; dirty: boolean }

/** The document revision last saved or opened. While it differs from the current one, leaving the page asks first. */
export function useSavedRevision(core: EditorCore, ui: Store<UiState>, docRevision: number): SavedRevision {
  const [openedRevision] = useState(() => core.docRevision);
  useEffect(() => {
    if (ui.get().savedRevision === undefined) ui.set({ savedRevision: openedRevision });
  }, [ui, openedRevision]);
  const revision = useStore(ui, (s) => s.savedRevision ?? openedRevision);
  const set = useCallback((next: number) => ui.set({ savedRevision: next }), [ui]);
  const dirty = docRevision !== revision;
  useEffect(() => {
    if (!dirty) return;
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = '';
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, [dirty]);
  return useMemo(() => ({ revision, set, dirty }), [revision, set, dirty]);
}

/** Open, save, export and every import (menu, drop, paste). `importText` and the menu imports are one undo step each. */
export function useFiles(core: EditorCore, ui: Store<UiState>, { edit, toast, report, cancelDraft, agentLocked, saved }: {
  edit: Edit; toast: (text: string) => void; report: (e: unknown) => void; cancelDraft: () => void; agentLocked: () => boolean; saved: SavedRevision;
}) {
  const openingRef = useRef(false);
  /** Imports SVG text as one undo step, selects it and reports in a toast; a bad SVG's error goes to the toast too. */
  const importText = useMemo(() => {
    return (svg: string, name: string, at?: Pt2) => edit(() => {
      if (svg.length > MAX_SVG_BYTES) return toast(TOO_BIG); // the core would refuse it after the copy
      try {
        const { id, report } = core.importSvg(svg, name, at);
        ui.set({ selection: [id] });
        toast(importMessage(report));
      } catch (e) {
        if (!(e instanceof EditorError)) throw e;
        toast(e.message);
      }
    });
  }, [core, ui, edit, toast]);
  const importFigmaText = useMemo(() => {
    return (json: string, name: string, at?: Pt2) => edit(() => {
      if (json.length > MAX_FIGMA_BYTES) return toast(FIGMA_TOO_BIG);
      try {
        const { id, report } = core.importFigma(json, name, at);
        ui.set({ selection: [id] });
        toast(figmaImportMessage(report));
      } catch (e) {
        if (!(e instanceof EditorError)) throw e;
        toast(e.message);
      }
    });
  }, [core, ui, edit, toast]);
  /**
   * Waits after a slow read: `edit` would cut a drag in two, end a pen path, discard an agent draft or be refused in
   * Preview. False when another document was opened meanwhile.
   */
  const settled = useMemo(() => async (generation: number) => {
    if (ui.get().preview || agentLocked()) toast('The import waits until you leave Preview or close the draft');
    while (core.generation === generation && (ui.get().preview || ui.get().pressed || editing() || agentLocked())) {
      await new Promise((done) => setTimeout(done, 50));
    }
    return core.generation === generation;
  }, [core, ui, agentLocked, toast]);
  /** Places pictures (a menu pick, a drop, a paste), one undo step each. */
  const importImages = useMemo(() => async (pictures: File[], at?: Pt2) => {
    const generation = core.generation;
    for (const f of pictures) {
      if (f.size > MAX_IMAGE_FILE_BYTES) {
        toast(IMAGE_TOO_BIG); // checked before the file is read
        continue;
      }
      let bytes: Uint8Array;
      try {
        bytes = await imageBytes(f);
      } catch (e) {
        toast(e instanceof Error ? e.message : String(e));
        continue;
      }
      if (!await settled(generation)) return;
      edit(() => {
        try {
          ui.set({ selection: [core.importImage(bytes, f.name.replace(/\.(png|jpe?g)$/i, ''), at)] });
        } catch (e) {
          if (!(e instanceof EditorError)) throw e;
          toast(e.message);
        }
      });
    }
  }, [core, ui, edit, toast, settled]);
  const files = useMemo<FileActions>(() => {
    // A cancelled picker is silent; any other failure goes to the status line.
    const guard = (f: () => Promise<void>) => () => edit(() => {
      void f().catch((e: unknown) => isAbort(e) || ui.set({ status: e instanceof Error ? e.message : String(e) }));
    });
    const save = async (choose = false) => {
      pruneSelection(ui, core);
      const s = ui.get();
      const name = saveName(s.fileName);
      const json = core.saveJson(viewBlock(s));
      const h = await saveFile(json, name, choose ? undefined : s.fileHandle, undefined, SOURCE_TYPES);
      // As on open: ⌘S only rewrites a source file.
      ui.set({ fileHandle: h?.name.endsWith('.vbie.json') ? h : undefined });
      const savedName = h?.name ?? name;
      saved.set(core.docRevision);
      ui.set({ fileName: savedName, status: `Saved ${savedName}` });
    };
    return {
      open: guard(async () => {
        if (openingRef.current) return;
        if (core.docRevision !== saved.revision && typeof window.confirm === 'function') {
          let confirmed: boolean | undefined = true;
          try {
            confirmed = window.confirm('You have unsaved changes. Discard them and open another file?');
          } catch {
            confirmed = true;
          }
          if (confirmed === false) return;
        }
        openingRef.current = true;
        try {
          const f = await openFile();
          if (!f) return;
          cancelDraft(); // another draft may have started while the picker was open
          try {
            core.open(f.bytes);
          } catch (e) {
            if (e instanceof EditorError) return ui.set({ status: e.message }); // the document is untouched
            throw e;
          }
          saved.set(core.docRevision);
          core.setClipSource(crypto.randomUUID());
          ui.set({ fileHandle: f.name.endsWith('.vbie.json') ? f.handle : undefined }); // ⌘S never writes JSON into a .vbie
          // Without a restored view the viewport zooms to fit (new core generation). The camera must be set
          // synchronously right after core.open: setting it is what cancels the viewport's pending fit.
          const view = savedView(core);
          // Ids restart per document: an old key or animation id may name something else now.
          ui.set({
            fileName: f.name, status: '', selection: view?.selection ?? [], locked: view?.locked ?? [], hiddenOpacity: view?.hiddenOpacity ?? {}, editing: null, keys: [], animation: null,
            machine: null, layer: null, graphSel: null, ...(view && { camera: view.camera }),
          });
          pruneAnimation(ui, core.animations()); // the first animation, or Design mode
          pruneMachine(ui, core.stateMachines());
        } finally {
          openingRef.current = false;
        }
      }),
      save: guard(() => save()),
      saveAs: guard(() => save(true)),
      importSvg: guard(async () => {
        let f;
        try {
          f = await openFile(undefined, 'svg', MAX_SVG_BYTES); // checked before the file is read
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(TOO_BIG);
          throw e;
        }
        if (f) importText(new TextDecoder().decode(f.bytes), f.name.replace(/\.svg$/i, ''));
      }),
      importFigma: guard(async () => {
        let f;
        try {
          f = await openFile(undefined, 'figma', MAX_FIGMA_BYTES);
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(FIGMA_TOO_BIG);
          throw e;
        }
        if (f) importFigmaText(new TextDecoder().decode(f.bytes), f.name.replace(/\.json$/i, ''));
      }),
      importImage: guard(async () => {
        let f;
        try {
          f = await openFile(undefined, 'raster', MAX_IMAGE_FILE_BYTES);
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(IMAGE_TOO_BIG);
          throw e;
        }
        if (f) await importImages([new File([f.bytes as Uint8Array<ArrayBuffer>], f.name)]);
      }),
      importPsd: guard(async () => {
        const generation = core.generation;
        let f: Awaited<ReturnType<typeof openFile>>;
        try {
          f = await openFile(undefined, 'psd', MAX_PSD_BYTES);
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(PSD_TOO_BIG);
          throw e;
        }
        if (!f || core.generation !== generation) return;
        const { bytes, name } = f;
        edit(() => {
          try {
            const { id, report } = core.importPsd(bytes, name.replace(/\.psd$/i, ''));
            ui.set({ selection: [id] });
            toast(psdImportMessage(report));
          } catch (e) {
            if (!(e instanceof EditorError)) throw e;
            toast(e.message);
          }
        });
      }),
      importArtwork: (kind) => guard(async () => {
        const generation = core.generation;
        const file = await openFile(undefined, 'raster', 4 * 1024 * 1024);
        if (!file || core.generation !== generation) return;
        edit(() => {
          const name = file.name.replace(/\.(png|jpe?g)$/i, '');
          const result = kind === 'trace'
            ? core.referenceTool('trace_reference', { name }, file.bytes)
            : core.referenceTool('import_reference_parts', { name, regions: [] }, file.bytes);
          if (result.kind !== 'json') return;
          const report = result.value as { id: number; parts?: Array<{ imageId: number }> };
          ui.set({ selection: [report.id] });
          toast(report.parts ? `Imported ${report.parts.length} rigged part(s)` : 'Imported editable paths');
        });
      })(),
      export: guard(async () => {
        const name = exportName(ui.get().fileName);
        const bytes = core.exportBinary() as Uint8Array<ArrayBuffer>; // wasm-bindgen copies into a fresh ArrayBuffer
        const h = await saveFile(bytes, name, undefined);
        ui.set({ status: `Exported ${h?.name ?? name}` });
      }),
    };
  }, [core, ui, edit, importText, importFigmaText, importImages, toast, cancelDraft, saved]);
  const drop = (files: File[], at: Pt2) => {
    void importImages(files.filter(isImage), at).catch(report);
    for (const f of files.filter((x) => !isImage(x))) {
      if (f.size > MAX_SVG_BYTES) toast(TOO_BIG); // checked before the file is read
      else {
        const generation = core.generation;
        void f.text().then(async (svg) => {
          if (await settled(generation)) importText(svg, f.name.replace(/\.svg$/i, ''), at);
        }).catch(report);
      }
    }
  };
  return { files, importText, importImages, drop };
}
