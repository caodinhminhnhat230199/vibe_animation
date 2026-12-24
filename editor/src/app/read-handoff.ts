import type { EditorCore } from '../core/editor-core';
import type { HandoffSpec } from '../panels/handoff';

/** What the Code tab documents: `base` plus the text run names and view models read from the document. */
export function readHandoff(core: EditorCore, base: Omit<HandoffSpec, 'textRuns' | 'viewModels'>): HandoffSpec {
  const textRuns = new Set<string>();
  try {
    for (const node of core.queryNodes({ typeName: 'Text' })) {
      try {
        for (const run of core.text(node.id).runs) {
          if (run.name) textRuns.add(run.name);
        }
      } catch { /* ignore unreadable text node */ }
    }
  } catch { /* ignore query errors */ }
  const viewModels = typeof core.viewModels === 'function' ? core.viewModels() : { viewModels: [], bindings: [] };
  return { ...base, textRuns: [...textRuns].sort(), viewModels };
}
