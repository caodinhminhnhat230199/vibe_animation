import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';

/** Import results and errors, bottom-center over the canvas (Call 22). App clears `ui.toast` after 4 s. */
export function Toast({ ui }: { ui: Store<UiState> }) {
  const text = useStore(ui, (s) => s.toast);
  return text ? <div className="toast" role="status">{text}</div> : null;
}
