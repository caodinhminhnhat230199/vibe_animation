import type { PlayEvent } from '../core/types';

export interface Camera { x: number; y: number; zoom: number }
export type ToolName = 'select' | 'hand' | 'rect' | 'ellipse' | 'polygon' | 'star' | 'line' | 'arrow' | 'pen' | 'brush' | 'text' | 'bone' | 'weights' | 'eyedropper';
export type Mode = 'design' | 'animate';
export type BottomTab = 'timeline' | 'stateMachine';
export type GraphSel = { kind: 'state' | 'transition'; id: number } | null;
export interface ReferenceOverlay { url: string; name: string; opacity: number; visible: boolean }
export interface ViewOptions { rulers: boolean; pixelGrid: boolean; showBones: boolean; showConstraints: boolean; onionSkin?: boolean; showPerfHud?: boolean }
export const defaultViewOptions: ViewOptions = { rulers: false, pixelGrid: false, showBones: true, showConstraints: true, onionSkin: false, showPerfHud: false };
export const BRUSH_KINDS = [['ink', 'Ink'], ['marker', 'Marker'], ['pencil', 'Pencil'], ['dry', 'Dry brush']] as const;
/** `width` in artboard units, `wobble` 0..1, `fill` paints the inside of closed strokes, `boil` makes the line shimmer. */
export interface BrushSettings { kind: (typeof BRUSH_KINDS)[number][0]; color: string; width: number; wobble: number; fill: string | null; boil: boolean }
export const defaultBrush: BrushSettings = { kind: 'ink', color: '#1a1a1a', width: 6, wobble: 0.2, fill: null, boil: false };
/** The weight brush: `boneId` null = the first bone of the skin, `radius` in artboard units, `strength` 0..1. */
export interface WeightSettings { boneId: number | null; radius: number; strength: number; mode: 'add' | 'subtract' | 'smooth' }
export const defaultWeights: WeightSettings = { boneId: null, radius: 40, strength: 0.4, mode: 'add' };
/** A dialog that makes something to place on the artboard. */
export type InsertDialog = 'icons' | 'pixels' | 'rig';
export interface UiState { tool: ToolName; selection: number[]; camera: Camera; fileName: string; status: string;
  editing: number | null; // the Shape in path edit mode
  toast: string; // '' = none
  mode: Mode;
  animation: number | null; // the selected Animation id; kept valid by pruneAnimation
  time: number; // the playhead, seconds within [0, duration]
  playing: boolean;
  keys: number[]; // the selected keyframe ids
  tab: BottomTab;
  machine: number | null;
  layer: number | null;
  graphSel: GraphSel;
  preview: boolean;
  log: PlayEvent[];
  locked?: number[];
  /** The opacity each layer had when its eye button hid it (hiding sets it to 0); saved with the file. */
  hiddenOpacity?: Record<number, number>;
  viewOptions?: ViewOptions;
  brush?: BrushSettings;
  weights?: WeightSettings;
  dialog?: InsertDialog | null;
  /** A press on the canvas is in progress. */
  pressed?: boolean;
  referenceOverlay?: ReferenceOverlay | null;
  workAreas?: Record<number, { start: number; end: number }>;
  dopeSheet?: boolean;
  /** The document revision last saved or opened; unset until the App mounts. Kept here so it survives project tab switches. */
  savedRevision?: number;
  /** Where ⌘S writes a .vbie.json source file. */
  fileHandle?: FileSystemFileHandle;
}

export const initialUi: UiState = {
  tool: 'select', selection: [], camera: { x: 0, y: 0, zoom: 1 }, fileName: 'Untitled', status: '', editing: null, toast: '',
  mode: 'design', animation: null, time: 0, playing: false, keys: [],
  tab: 'timeline', machine: null, layer: null, graphSel: null,
  preview: false, log: [], locked: [], viewOptions: defaultViewOptions, referenceOverlay: null,
  workAreas: {}, dopeSheet: false,
};
