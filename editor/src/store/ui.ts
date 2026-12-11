export interface Camera { x: number; y: number; zoom: number }
export type ToolName = 'select' | 'hand' | 'rect' | 'ellipse' | 'polygon' | 'star' | 'pen';
export type Mode = 'design' | 'animate';
export interface UiState { tool: ToolName; selection: number[]; camera: Camera; fileName: string; status: string;
  editing: number | null; // the Shape in path edit mode
  toast: string; // '' = none
  mode: Mode;
  animation: number | null; // the selected Animation id; kept valid by pruneAnimation
  time: number; // the playhead, seconds within [0, duration]
  playing: boolean;
  keys: number[]; // the selected keyframe ids
}

export const initialUi: UiState = {
  tool: 'select', selection: [], camera: { x: 0, y: 0, zoom: 1 }, fileName: 'Untitled', status: '', editing: null, toast: '',
  mode: 'design', animation: null, time: 0, playing: false, keys: [],
};
