export type Matrix = [number, number, number, number, number, number];
export type Rect = [number, number, number, number]; // x, y, w, h
export type Pt2 = [number, number];
export type JsonValue = number | string | boolean;
export type ShapeKind = 'rect' | 'ellipse' | 'polygon' | 'star';
export type BooleanKind = 'union' | 'subtract' | 'intersect' | 'exclude';
export interface NewObject { type: string | number; id?: number; parentId?: number; props?: Record<string, JsonValue>; children?: NewObject[] }
/** In the parent's space; handles are relative to the anchor (default 0). */
export interface VertexIn { x: number; y: number; inX?: number; inY?: number; outX?: number; outY?: number }
/** A Bone weight entry for a `Vertex` (finite non-negative weight). */
export interface WeightIn { boneId: number; weight: number }
export type DistanceMode = 'limit' | 'min' | 'max';
export type ConstraintKind =
  | { type: 'ik'; chainCount?: number; invertDirection?: boolean }
  | { type: 'transform'; copyX?: boolean; copyY?: boolean; copyRotation?: boolean; copyScale?: boolean }
  | { type: 'rotation'; offsetAngle?: number }
  | { type: 'scale'; copyX?: boolean; copyY?: boolean }
  | { type: 'distance'; distance?: number; distanceMode?: DistanceMode }
  | { type: 'followPath'; pathOffset?: number; orient?: boolean; offsetAngle?: number };
export type StateKind = 'entry' | 'any' | 'exit' | 'animation' | 'blend1D';
export type InputType = 'bool' | 'number' | 'trigger';
export type ConditionOp = 'equal' | 'notEqual' | 'less' | 'lessOrEqual' | 'greater' | 'greaterOrEqual';
export type ListenerEvent = 'down' | 'up' | 'enter' | 'exit' | 'move';
export type BoolChange = 'setFalse' | 'setTrue' | 'toggle';
export type ListenerAction =
  | { type: 'setBool'; inputId: number; change?: BoolChange }
  | { type: 'setNumber'; inputId: number; value: number }
  | { type: 'fireTrigger'; inputId: number }
  | { type: 'fireEvent'; eventId: number };
export type ListenerActionInfo = ListenerAction & { id: number };
export type InputInfo =
  | { id: number; type: 'bool'; name: string; value: boolean }
  | { id: number; type: 'number'; name: string; value: number }
  | { id: number; type: 'trigger'; name: string };
export interface StateEventInfo { id: number; eventId: number; when: 'enter' | 'exit' }
export interface BlendInfo { id: number; animationId: number; value: number }
export interface StateInfo { id: number; kind: StateKind; x: number; y: number; animationId?: number; speed?: number; inputId?: number; blend?: BlendInfo[]; events?: StateEventInfo[] }
export type ConditionInfo =
  | { id: number; type: 'bool'; inputId: number; op: ConditionOp }
  | { id: number; type: 'number'; inputId: number; op: ConditionOp; value: number }
  | { id: number; type: 'trigger'; inputId: number };
export interface TransitionInfo { id: number; from: number; to: number; duration: number; exitTime: number; interruptible: boolean; interpolation: Interpolation; conditions: ConditionInfo[] }
export interface LayerInfo { id: number; name: string; states: StateInfo[]; transitions: TransitionInfo[] }
export interface ListenerInfo { id: number; targetId: number; pointerEvent: ListenerEvent; actions: ListenerActionInfo[] }
export interface StateMachineInfo { id: number; name: string; inputs: InputInfo[]; layers: LayerInfo[]; listeners: ListenerInfo[] }
export interface EventInfo { id: number; name: string; payload: string }
export interface EventKeyInfo { id: number; eventId: number; time: number }
export interface LiveInput { name: string; type: InputType; value?: boolean | number }
export interface PlayEvent { name: string; payload: string }
export const POINTER = { down: 0, up: 1, move: 2, leave: 3 } as const;
export type PointerKind = (typeof POINTER)[keyof typeof POINTER];

export type Command =
  | { op: 'create'; object: NewObject; index?: number }
  | { op: 'delete'; id: number }
  | { op: 'set'; id: number; key: string | number; value: JsonValue }
  | { op: 'unset'; id: number; key: string | number }
  | { op: 'move'; id: number; parentId?: number; index?: number }
  | { op: 'transform'; ids: number[]; matrix: Matrix }
  | { op: 'addShape'; parentId: number; kind: ShapeKind; rect: Rect; index?: number }
  | { op: 'addPath'; parentId: number; vertices: VertexIn[]; closed?: boolean; index?: number }
  | { op: 'addFont'; name?: string; bytes: string }
  | { op: 'addText'; parentId: number; rect: Rect; text?: string; fontId?: number; fontSize?: number; color?: string; index?: number }
  | { op: 'addBone'; parentId: number; x: number; y: number; boneLength?: number; rotation?: number; name?: string; index?: number }
  | { op: 'bindSkin'; pathId: number; boneIds: number[] }
  | { op: 'setVertexWeights'; vertexId: number; weights: WeightIn[] }
  | { op: 'addConstraint'; parentId: number; targetId: number; kind: ConstraintKind; strength?: number }
  | { op: 'place'; ids: number[]; parentId: number; index?: number }
  | { op: 'group'; ids: number[] }
  | { op: 'ungroup'; ids: number[] }
  | { op: 'duplicate'; ids: number[]; preserveKeyframes?: boolean }
  | { op: 'booleanOp'; ids: number[]; kind: BooleanKind }
  | { op: 'addArtboard'; name?: string; width: number; height: number }
  | { op: 'deleteArtboard'; id: number }
  /** `source`: the clip's; outside references bind only when it is the core's clip source. */
  | {
      op: 'paste';
      parentId: number;
      objects: NewObject[];
      index?: number;
      source?: string;
      preserveKeyframes?: boolean;
      keyframes?: CopiedTrack[];
    }
  | { op: 'setSize'; ids: number[]; width?: number; height?: number }
  | { op: 'addAnimation'; name?: string; duration: number; loop?: LoopMode; speed?: number }
  | { op: 'deleteAnimation'; id: number }
  | { op: 'setKeyframe'; animationId: number; id: number; key: string | number; time: number; value: number | string; interpolation?: InterpolationInput }
  | { op: 'deleteKeyframe'; ids: number[] }
  | { op: 'moveKeyframe'; ids: number[]; delta: number }
  | { op: 'scaleKeyframes'; ids: number[]; anchor: number; factor: number }
  | { op: 'staggerKeyframes'; animationId: number; ids: number[]; delay: number }
  | { op: 'pasteKeyframes'; animationId: number; time: number; keyframes: CopiedKeyframe[] }
  | { op: 'setInterpolation'; ids: number[]; interpolation: Interpolation }
  | { op: 'addStateMachine'; name?: string }
  | { op: 'addLayer'; stateMachineId: number; name?: string }
  | { op: 'addState'; layerId: number; kind: StateKind; x: number; y: number; animationId?: number; inputId?: number }
  | { op: 'addInput'; stateMachineId: number; kind: InputType; name?: string; value?: boolean | number }
  | { op: 'addListener'; stateMachineId: number; targetId: number; pointerEvent?: ListenerEvent; actions?: ListenerAction[] }
  | { op: 'addListenerAction'; listenerId: number; action: ListenerAction }
  | { op: 'addEvent'; name?: string; payload?: string }
  | { op: 'addTransition'; fromId: number; toId: number; duration?: number; exitTime?: number; interruptible?: boolean }
  | { op: 'addCondition'; transitionId: number; inputId: number; operator?: ConditionOp; value?: number }
  | { op: 'addEventKey'; animationId: number; eventId: number; time: number }
  /** Animate-mode routing: animatable sets, `transform` and `setSize` become keyframes at `time`. */
  | { op: 'keyed'; animationId: number; time: number; commands: Command[] };
export type LoopMode = 'oneShot' | 'loop' | 'pingPong';
/** The `animations` query fills every elastic/spring parameter; commands may omit them. */
export type Interpolation =
  | { type: 'linear' } | { type: 'hold' }
  | { type: 'cubic'; x1: number; y1: number; x2: number; y2: number }
  | { type: 'elastic'; amplitude?: number; period?: number; easing?: 'easeIn' | 'easeOut' | 'easeInOut' }
  | { type: 'spring'; mass?: number; stiffness?: number; damping?: number; settle?: boolean };
/** What commands accept: an Interpolation or a named easing the core stores as its cubic. */
export type InterpolationInput = Interpolation
  | { type: 'preset'; name: 'easeIn' | 'easeOut' | 'easeInOut' | 'easeInBack' | 'easeOutBack' | 'easeInOutBack' | 'anticipate' | 'overshoot' };
/** `value`: a number, or `#AARRGGBB` for color keys. */
export interface KeyframeInfo { id: number; time: number; value: number | string; interpolation: Interpolation }
/** `nodeId`: the nearest Group/Bone/Shape/Image/Text at or above `objectId`, null if none. */
export interface KeyedInfo { id: number; objectId: number; nodeId: number | null; objectType: string; key: string; keyframes: KeyframeInfo[] }
export interface AnimationInfo { id: number; name: string; duration: number; loop: LoopMode; speed: number; properties: KeyedInfo[]; events: EventKeyInfo[] }
/** An Animation object id and a time in seconds; null pose = base values. */
export interface Pose { animation: number; time: number }
export interface CopiedKeyframe {
  targetId: number;
  key: string;
  offset: number;
  value: JsonValue;
  interpolation?: Interpolation;
}
export interface CopiedTrack {
  animationId: number;
  animationName: string;
  objectId: number;
  key: string;
  keyframes: CopiedKeyframe[];
}
export interface KeyframeClip { vbie: 'keyframes'; version: 1; keyframes: CopiedKeyframe[] }
export interface Clip { vbie: 'nodes'; version: 1; source: string; objects: NewObject[]; keyframes?: CopiedTrack[] }
export interface StopInfo { id: number; position: number; color: string }
export type PaintInfo =
  | { id: number; type: 'SolidColor'; color: string }
  | { id: number; type: 'LinearGradient'; startX: number; startY: number; endX: number; endY: number; stops: StopInfo[] }
  | { id: number; type: 'RadialGradient'; centerX: number; centerY: number; radius: number; stops: StopInfo[] };
export interface TrimInfo { id: number; start: number; end: number; offset: number; mode: 'sequential' | 'synchronized' }
export interface DashInfo { id: number; offset: number; segments: { id: number; length: number }[] }
export interface StrokeInfo {
  id: number; index: number; thickness: number; cap: 'butt' | 'round' | 'square'; join: 'miter' | 'round' | 'bevel'; miterLimit: number;
  paint: PaintInfo | null; trim: TrimInfo | null; dash: DashInfo | null;
}
export interface ShapeInfo {
  box: [number, number, number, number] | null; // x0, y0, x1, y1 in shape-local space
  geometry: { id: number; type: string }[];
  fills: { id: number; index: number; fillRule: 'nonzero' | 'evenodd'; paint: PaintInfo | null }[]; // index: among all the Shape's children
  strokes: StrokeInfo[];
}
export interface VertexInfo { id: number; x: number; y: number; inX: number; inY: number; outX: number; outY: number; cubic: boolean }
export interface ImportReport { width: number; height: number; paths: number; skipped: Record<string, number> }
export interface FigmaImportReport { width: number; height: number; nodes: number; effects: number; layouts: number; skipped: Record<string, number> }
export interface PsdImportReport {
  width: number; height: number; layers: { name: string; imageId: number; boneId: number }[];
  skipped: Record<string, number>; simplified: Record<string, number>;
}
export interface PathInfo { world: Matrix | null; paths: { id: number; closed: boolean; vertices: VertexInfo[] }[] }
export interface FontInfo { id: number; name: string; byteLength: number }
export type TextAlign = 'left' | 'center' | 'right';
export type TextWrap = 'noWrap' | 'wrap';
export type TextOverflow = 'visible' | 'clip';
export interface TextRunInfo { id: number; name: string; text: string; fontId: number | null; fontSize: number; color: string }
export interface TextInfo {
  id: number; name: string; width: number; height: number;
  align: TextAlign; wrap: TextWrap; overflow: TextOverflow;
  lineHeight: number; letterSpacing: number; blendMode: string;
  /** The Shape whose path the text follows, moved along it by `textPathOffset` of its length. */
  textPathId: number | null; textPathOffset: number;
  runs: TextRunInfo[];
}
export interface BoneInfo {
  id: number; parentId: number | null; name: string;
  boneLength: number; rotation: number; world: Matrix; start: Pt2; tip: Pt2;
}
export interface SkinWeightInfo { boneId: number; weight: number }
export interface SkinVertexInfo { id: number; weights: SkinWeightInfo[] }
export interface SkinInfo { id: number; pathId: number; shapeId: number; boneIds: number[]; vertices: SkinVertexInfo[] }
export type ConstraintInfo =
  | { id: number; parentId: number; type: 'ik'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; chainCount: number; invertDirection: boolean; poleTargetId?: number | null; polePos?: Pt2 | null }
  | { id: number; parentId: number; type: 'transform'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; copyX: boolean; copyY: boolean; copyRotation: boolean; copyScale: boolean }
  | { id: number; parentId: number; type: 'rotation'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; offsetAngle: number }
  | { id: number; parentId: number; type: 'scale'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; copyX: boolean; copyY: boolean }
  | { id: number; parentId: number; type: 'distance'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; distance: number; distanceMode: DistanceMode }
  | { id: number; parentId: number; type: 'followPath'; targetId: number; strength: number; parentPos: Pt2; targetPos: Pt2; pathOffset: number; orient: boolean; offsetAngle: number };
export interface RigInfo { bones: BoneInfo[]; skins: SkinInfo[]; constraints: ConstraintInfo[] }
export interface AgentToolDefinition { name: string; description: string; inputSchema: Record<string, unknown> }
export type AgentToolResult = { kind: 'json'; value: unknown } | { kind: 'png'; bytes: Uint8Array };
export interface AgentNode { id: number; type: string; name: string; parentId: number | null; bounds: Rect | null }
export interface ValidationReport {
  valid: boolean; minRuntime: { major: number; minor: number };
  objectCount: number; artboardCount: number; issues: string[];
}
export interface PerfReport {
  drawListBytes: number; drawCalls: number; pathsDefined: number; pathsUpdated: number;
  masks: number; saveLayers: number; maxLayerDepth: number; clipCalls: number;
  vertices: number; warnings: string[];
}
export interface TreeNode { id: number; type: string; name: string; mask?: 'alpha' | 'luminance'; hidden?: boolean; children: TreeNode[] }
export interface ArtboardInfo { id: number; name: string; width: number; height: number; active?: boolean; viewModelId?: number | null }
export interface ComponentOverrideInfo {
  id: number;
  vmPropertyId: number | null;
  numberValue?: number | null;
  boolDefault?: boolean | null;
  stringValue?: string | null;
  colorDefault?: string | null;
}
export interface ComponentInstanceInfo {
  id: number;
  parentId: number | null;
  name: string;
  artboardId: number | null;
  stateMachineName: string;
  viewModelId: number | null;
  x: number;
  y: number;
  overrides: ComponentOverrideInfo[];
}
export interface ComponentsInfo {
  artboards: ArtboardInfo[];
  instances: ComponentInstanceInfo[];
}
export type ViewModelPropKind = 'number' | 'boolean' | 'string' | 'color' | 'trigger' | 'enumKind';
export interface ViewModelPropertyInfo {
  id: number;
  name: string;
  vmKind: ViewModelPropKind;
  numberValue: number;
  boolDefault: boolean;
  stringValue: string;
  colorDefault: string;
  enumValues: string;
}
export interface ViewModelInfo { id: number; name: string; properties: ViewModelPropertyInfo[] }
export interface PropertyBindingInfo {
  id: number;
  parentId: number | null;
  parentType: string;
  vmPropertyId: number | null;
  targetProperty: string;
  bindingDir: 'vmToTarget' | 'targetToVm' | 'twoWay';
}
export interface ViewModelsInfo { viewModels: ViewModelInfo[]; bindings: PropertyBindingInfo[] }
export interface LiveVmProperty {
  name: string;
  kind: ViewModelPropKind;
  value: number | boolean | string | null;
  enumValues?: string[];
}
export type LayoutDirection = 'row' | 'column';
export type LayoutAlign = 'start' | 'center' | 'end' | 'stretch';
export type LayoutAlignSelf = 'auto' | LayoutAlign;
export type LayoutJustify = 'start' | 'center' | 'end' | 'spaceBetween' | 'spaceAround' | 'spaceEvenly';
export type LayoutSizingMode = 'fixed' | 'hug' | 'fill';
export interface LayoutContainerInfo {
  id: number;
  direction: LayoutDirection;
  gap: number;
  padTop: number;
  padRight: number;
  padBottom: number;
  padLeft: number;
  alignItems: LayoutAlign;
  justifyContent: LayoutJustify;
  layoutWrap: boolean;
}
export interface LayoutSizingInfo {
  id: number;
  widthMode: LayoutSizingMode;
  heightMode: LayoutSizingMode;
  minWidth: number;
  maxWidth: number;
  minHeight: number;
  maxHeight: number;
  flexGrow: number;
  alignSelf: LayoutAlignSelf;
}
export interface LayoutInfo {
  container: LayoutContainerInfo | null;
  sizing: LayoutSizingInfo | null;
}
export type NodeEffectType = 'DropShadow' | 'InnerShadow' | 'LayerBlur' | 'OuterGlow' | 'BackgroundBlur';
export interface NodeEffectInfo {
  id: number;
  type: NodeEffectType;
  index: number;
  enabled: boolean;
  blurRadius: number;
  offsetX?: number;
  offsetY?: number;
  spread?: number;
  effectTint?: string;
}
export interface SwatchAsset { color: string; count: number; objectIds: number[] }
export interface FontAssetInfo { id: number; name: string; byteLength: number; usageCount: number }
export interface ImageAssetInfo { id: number; name: string; mime: string; byteLength: number; usageCount: number }
export interface AssetsInfo { swatches: SwatchAsset[]; fonts: FontAssetInfo[]; images: ImageAssetInfo[] }
export interface PropInfo { value: JsonValue | null; mixed: boolean; animated: boolean }
export interface Bounds { aabb: Rect; obb: { corners: [Pt2, Pt2, Pt2, Pt2]; width: number; height: number; rotation: number } }
export interface EditorBlock { version: 1; selection: number[]; view: { x: number; y: number; zoom: number }; locked?: number[]; hiddenOpacity?: Record<number, number> }
export interface MotionPathSample { time: number; x: number; y: number }
export interface MotionPathKeyframe { time: number; x: number; y: number; keyXId: number | null; keyYId: number | null }
export interface MotionPathInfo {
  animationId: number;
  nodeId: number;
  duration: number;
  samples: MotionPathSample[];
  keyframes: MotionPathKeyframe[];
}

/** `EditError::code()` of vbie-editor-core. */
export type ErrorCode =
  | 'badCommand' | 'badQuery' | 'unknownId' | 'unknownType' | 'unknownProperty' | 'notOwned' | 'wrongKind' | 'nonFinite'
  | 'wrongParent' | 'noParentAllowed' | 'duplicateId' | 'readOnlyKey' | 'requiredKey' | 'cycle' | 'notTransformable' | 'notShape'
  | 'notAnimation' | 'notAnimatable' | 'notKeyframe' | 'notStateMachine' | 'notPlaying' | 'badSvg' | 'badFigma' | 'render' | 'noArtboard' | 'transactionOpen' | 'noTransaction'
  | 'invalid' | 'badFile' | 'badEditorBlock';

export class EditorError extends Error {
  constructor(readonly code: ErrorCode, message: string) {
    super(message);
    this.name = 'EditorError';
  }
}

/** Every id in the tree. */
export function treeIds(tree: TreeNode | null): Set<number> {
  const ids = new Set<number>();
  const walk = (n: TreeNode) => {
    ids.add(n.id);
    n.children.forEach(walk);
  };
  if (tree) walk(tree);
  return ids;
}
