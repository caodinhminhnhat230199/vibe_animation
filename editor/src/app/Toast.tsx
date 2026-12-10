import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';

/**
 * Import results and errors, bottom-center over the canvas (Call 22). App clears `ui.toast` after 4 s. The live region
 * stays mounted (only its text changes), so screen readers announce each toast; empty, it draws nothing.
 */
export function Toast({ ui }: { ui: Store<UiState> }) {
  return <div className="toast" role="status">{useStore(ui, (s) => s.toast)}</div>;
}
