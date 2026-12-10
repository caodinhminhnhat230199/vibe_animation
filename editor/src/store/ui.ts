export interface Camera { x: number; y: number; zoom: number }
export type ToolName = 'select' | 'hand' | 'rect' | 'ellipse' | 'polygon' | 'star' | 'pen';
export interface UiState { tool: ToolName; selection: number[]; camera: Camera; fileName: string; status: string;
  editing: number | null; // the Shape in path edit mode
  toast: string; // '' = none
}

export const initialUi: UiState = { tool: 'select', selection: [], camera: { x: 0, y: 0, zoom: 1 }, fileName: 'Untitled', status: '', editing: null, toast: '' };
