import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { IconDialog } from './IconDialog';
import { PixelDialog } from './PixelDialog';
import { RigDialog } from './RigDialog';

/** The open dialog of the Insert menu. */
export function InsertDialogs(props: { core: EditorCore; ui: Store<UiState>; edit: Edit }) {
  const { ui } = props;
  const dialog = useStore(ui, (s) => s.dialog ?? null);
  const onClose = () => ui.set({ dialog: null });
  if (dialog === 'icons') return <IconDialog {...props} onClose={onClose} />;
  if (dialog === 'pixels') return <PixelDialog {...props} onClose={onClose} />;
  if (dialog === 'rig') return <RigDialog {...props} onClose={onClose} />;
  return null;
}
