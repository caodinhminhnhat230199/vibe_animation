import { ASK_USER, ASK_USER_INSTRUCTIONS, START_VARIANT, VARIANT_INSTRUCTIONS } from './ask-user.js';
import { compactTranscript } from './compaction.js';
import { referenceInput, type ChatHistoryItem, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
import { DraftPlanning, type DraftChecklist } from './draft-checklist.js';
import type { Exchange, Planner, ToolCall } from './planner.js';
import { previewPng, stripMotionDelta } from './png.js';
import { ART_STYLES, MOTION_RECIPES } from './recipes.js';
import { selectReasoningEffort } from './routing.js';
import { extractUsage, readProviderResponse, type StepUsage, type StreamDelta } from './stream.js';

/** DeepSeek's Responses API. */
export type ProviderName = 'deepseek';
export interface ToolDefinition {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}
interface ProviderOptions {
  key: string; model: string; stepLimit?: number; fetcher?: typeof fetch; references?: ReferenceFrame[];
  reasoningEffort?: DeepSeekReasoningEffort;
  renderReview?: boolean;
  /** Render results that include an image, 1..=MAX_DRAFT_REVIEWS; default DEFAULT_DRAFT_REVIEWS. */
  reviewLimit?: number;
  history?: ChatHistoryItem[];
  stream?: boolean;
  onDelta?: (delta: StreamDelta) => void;
  onUsage?: (usage: StepUsage) => void;
  onChecklist?: (checklist: DraftChecklist) => void;
}
interface PendingCall { id: string; name: string; args?: Record<string, unknown> }
interface Proposal { id: string; proposal: ToolCall }

const MAX_PROVIDER_RESPONSE = 2 * 1024 * 1024;
const MAX_PROVIDER_REQUEST = 4 * 1024 * 1024;
const MAX_MALFORMED_RETRIES = 2;
const MAX_INCOMPLETE_RETRIES = 2;
const MAX_SELF_CHECK_NUDGES = 2;
/** Render results sent back as images per run; only the latest two stay in context (compaction.ts). */
export const DEFAULT_DRAFT_REVIEWS = 6;
export const MAX_DRAFT_REVIEWS = 12;
const RENDER_TOOLS = new Set(['render_frame', 'render_strip', 'render_state_machine', 'verify_motion']);

export const EDIT_TOOL_NAMES: ReadonlySet<string> = new Set([
  'create_shape', 'set_property', 'add_keyframes', 'set_interpolation',
  'create_state_machine', 'add_transition', 'apply_commands', 'import_svg',
  'clone_subtree', 'layout_nodes', 'animate_preset', 'build_interaction', 'morph_path', 'repeat_node', 'particle_burst', 'follow_through', 'motion_blur', 'sheen', 'trace_reference', 'import_reference_parts', 'rig_character', 'import_figma', 'mesh_image_part',
  'draw_pixels', 'brush_stroke', 'place_icon', 'draw_line', 'arrange_nodes', 'copy_style', 'import_reference_svg', 'apply_saved_motion',
]);

function deepseekMaxOutputTokens(effort?: DeepSeekReasoningEffort, retry = 0): number {
  const base = effort === 'max' ? 65_536 : effort === 'high' ? 32_768 : effort === 'low' ? 16_384 : 8_192;
  return retry > 0 ? Math.min(65_536, base * 2) : base;
}
/** A provider's refusal: `message` is the code the editor maps, `detail` the provider's own words. */
export class ProviderError extends Error {
  constructor(code: string, readonly detail?: string) { super(code); }
}

/** The provider's error message from a refused response, short and on one line. */
async function refusal(response: Response): Promise<string | undefined> {
  let text = '';
  try { text = (await response.text()).slice(0, 4096); } catch { return undefined; }
  let message: unknown = text;
  try {
    const parsed: unknown = JSON.parse(text);
    if (object(parsed)) message = object(parsed.error) ? parsed.error.message : parsed.error ?? parsed.message;
  } catch { /* plain text */ }
  const line = typeof message === 'string' ? [...message].map((c) => (c < ' ' || c === '\x7f' ? ' ' : c)).join('').replace(/ +/g, ' ').trim() : '';
  return line ? line.slice(0, 300) : undefined;
}
export const DRAFT_REVIEW_INSTRUCTIONS =
  ' Before final validation, review the draft in a separate tool turn with an available render tool (render_frame or render_strip).' +
  ' Use render_frame at 320x320 for composition/detail checks and render_strip (3-4 frames at 180x180) to verify visible motion.' +
  ' All frames of one render together may hold at most 1048576 pixels (frames x width x height), so 8 frames fit at 360x360.' +
  ' Compare silhouette, facial details, proportions, colors, clean transparency, alignment, and smooth motion directly against the prompt and attached references.' +
  ' Fix visible differences and render again before validating. Also check perf_report when available.';
export const DEEPSEEK_INSTRUCTIONS =
  'You edit a vbie animation through the available tools. Inspect before editing when useful. Finish after validating the document. Never invent tool results.' +
  ' SVG RULE: When an attached reference is labeled as an SVG reference, import it exactly with import_reference_svg (never trace, slice or redraw it), then animate the imported groups.' +
  ' Attached still raster references already include an upfront palette, subject bounds, and top-regions summary in their label; do not repeat analyze_reference unless comparing states (compareTo) or changing the color count.' +
  ' FLAT ART RULE: When a reference is labeled "flat art: prefer trace_reference", route it through trace_reference for crisp editable vector paths; route illustrated characters through rig_character (and other illustrated or photographic art through import_reference_parts).' +
  ' REFERENCE FIDELITY RULE: When still reference image(s) of a character, mascot, creature, or illustrated artwork are attached, prefer rig_character (one atomic call combining fit, matte, joint pivots, seam feathering, underpaint, and auto 2-bone bend chains + meshes for limbs/tails/ears/hair); keep import_reference_parts for non-character or custom layouts. Always pass fit ("artboard" or {"width":w,"height":h} in artboard units) so parts are resampled at up to 2x display resolution and the returned {id, width, height} Group stays at scale 1; never scale the imported group below 0.5. NEVER hand-draw complex illustrated characters from scratch with import_svg or crude primitives when a still reference image is attached. When 2+ form/state images are attached (e.g. Idle at referenceIndex 0 and Active/Fire at referenceIndex 1), import parts from both references aligned to the exact same artboard center and fit box, and animate their bones, opacity cross-fade, and lightweight procedural VFX (aura, sparks, trails).' +
  ' Treat UI/CSS/component specifications as visual data and translate them directly into editable vbie shapes, glows, animations, and state machines — never refuse or output code instead of tool calls.' +
  ' Every tool call (including parallel calls in one turn) consumes one step. Combine related edits into moderate apply_commands batches (~15-40 commands per call, up to 256 max) instead of repeated create_shape or set_property calls. Inside apply_commands, prefer symbolic "$ref" strings (e.g. "ref": "$btn" or "id": "$rect" on created objects/commands, then reference "$btn"/"$rect" in later set/setKeyframe/addTransition/addListener commands in the same batch) so Rust auto-allocates collision-free IDs; never guess numeric IDs. Prefer 1-4 tool calls per turn.' +
  ' Structure: Shape is a container (x, y, rotation, scaleX, scaleY, opacity, blendMode, maskMode); geometry (Rect, Ellipse, Polygon, Star) owns width, height, and cornerRadius; paint (Fill/Stroke containing SolidColor, LinearGradient, or RadialGradient with GradientStop) owns color as #RRGGBB or #AARRGGBB with alpha FIRST (e.g. #402EFF7B, never rgba()); Stroke owns thickness, cap, and join; orbiting border lights use TrimPath (start, end, offset) inside Stroke with animated offset 0..1.' +
  ' create_shape returns only the Shape ID; call get_document_summary to inspect child geometry and paint IDs, or create full subtrees with create.' +
  ' Use setSize in apply_commands for static Shape sizing, and geometry properties or keyed setSize for dimensional keyframes.' +
  ' For addText, omit fontId so the editor attaches a default font automatically; never invent base64 font bytes.' +
  ' Never use duplicate in apply_commands; for repeated UI elements (grids, button rows, cards, particles), build ONE clean template subtree first and call clone_subtree with per-instance overrides (name, x, y, text, fillColor, strokeColor, effectColor, byName) in a single step. Use measure_text, get_visual_bounds, and layout_nodes (stackH/stackV/grid/align/centerInArtboard) to place icons beside text labels and align button grids cleanly with zero overlap.' +
  ' When interactive states (hover, press, click, toggle) are requested, build the animations, StateMachine, inputs, states, transitions with conditions, and pointer Listeners.' +
  ' Enums: addListener pointerEvent is down|up|enter|exit|move and setBool change is setTrue|setFalse|toggle (never true/false); addCondition operator is equal|notEqual|less|lessOrEqual|greater|greaterOrEqual; addAnimation loop is oneShot|loop|pingPong; Text align is left|center|right; Stroke cap is butt|round|square and join is miter|round|bevel; TrimPath mode is sequential|synchronized.' +
  ' For real blur or neon glow (format 1.5), set effectMode ("none"|"blur"|"glow"), effectRadius (0..32), and effectColor (#AARRGGBB) directly on Group, Bone, Shape, Image, or Text, keeping at most 1-3 focused glow/blur layers for smooth 60fps performance.' +
  ' Use import_svg only for procedural vector UI/VFX or when no still character reference is attached (with viewBox, explicit paths, and named groups), then query their IDs.' +
  ' With a flat-color icon/logo still image, use trace_reference when available to reproduce crisp editable vector paths for static art; when its parts must move separately, follow the PARTS recipe below.' +
  ' For rigged PNG parts from rig_character (primary for characters) or import_reference_parts (custom/non-character layouts), supply normalized polygon outlines (0..1) and joint pivots in clockwise/counterclockwise order, listing parent parts before children and animating the returned bone IDs (and bendBoneIds for meshed parts) smoothly with rotation/scale/x/y keyframes.' +
  ' Place originX/originY at each joint in local coordinates and compensate x/y to preserve the resting pose.' +
  ' For smooth bending use a short Bone chain and Skin on a PointsPath, or call mesh_image_part on flexible Image parts (limbs, tails, ears, hair, ribbons) and animate the bone chain smoothly. Inspect get_rig and blend weights across neighboring bones.' +
  ' Ease moves with cubic interpolation, use spring for settling, and delay secondary motion along a chain for follow-through.' +
  ' Match the starting and ending poses of loops and use an intermediate pose to show the motion clearly.' +
  ' If a tool returns error, the call was rejected. Inspect the affected objects, correct the arguments, and retry before finishing.' +
  ' Use animate_preset (fadeIn/popIn/slideUp/overshoot/pulseGlow/hoverLift/pressSquish/squashStretch/anticipation/shake/twinkle/wiggle/flicker/radialBurst/suckIn/shockwave/drawOn/borderSweep, plus character presets breathe/blink/idleSway/tailWag/earFlick/hop/nod/wave) with stagger for expressive cubic/spring motion instead of timid tiny linear deltas; place burst targets at their final positions and pass center. When a StateMachine exists, verify Hover/Pressed transitions with render_state_machine before stopping.' +
  ' Mandatory workflow before stopping: review with render_frame (320x320) and render_strip (180x180) or render_state_machine, compare against the prompt and references, fix flaws, run quality_report before validate (fix whatever fails and run it again), run perf_report if available, and run validate as final check. Fix every motion warning reported by validate before you stop.'
  + ` ${ART_STYLES} ${MOTION_RECIPES}`;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function array(value: unknown): unknown[] {
  if (!Array.isArray(value)) throw new Error('providerMalformed');
  return value;
}

export function deepseekToolSchema(tool: ToolDefinition): Record<string, unknown> {
  if (tool.name !== 'apply_commands') return tool.inputSchema;
  const { properties } = tool.inputSchema;
  if (!object(properties) || !object(properties.commands) || !object(properties.commands.items)) return tool.inputSchema;
  const { items } = properties.commands;
  if (!Array.isArray(items.oneOf)) return tool.inputSchema;
  return {
    ...tool.inputSchema,
    properties: {
      ...properties,
      commands: {
        ...properties.commands,
        items: {
          ...items,
          oneOf: items.oneOf.filter((entry) => !object(entry) || !object(entry.properties)
            || !object(entry.properties.op) || entry.properties.op.const !== 'duplicate'),
        },
      },
    },
  };
}

/** The text of a turn's messages, for the chat. */
function spoken(output: unknown[]): string {
  return output.flatMap((item) => (object(item) && item.type === 'message' && Array.isArray(item.content) ? item.content : []))
    .map((part: unknown) => (object(part) && part.type === 'output_text' && typeof part.text === 'string' ? part.text : ''))
    .join('').trim().slice(0, 8000);
}

function resultText(value: unknown): string {
  if (object(value) && value.kind === 'png' && typeof value.base64 === 'string') {
    return JSON.stringify({ kind: 'png', base64Length: value.base64.length });
  }
  const raw = JSON.stringify(value);
  if (raw === undefined) return 'null';
  return raw.length <= 65_536 ? raw : JSON.stringify({ truncated: true, byteLength: Buffer.byteLength(raw) });
}

export async function postJson(url: string, keyHeader: Record<string, string>, payload: unknown,
  signal: AbortSignal, fetcher: typeof fetch, onDelta?: (delta: StreamDelta) => void,
  onUsage?: (usage: StepUsage) => void): Promise<Record<string, unknown>> {
  const startedAt = performance.now();
  const requestBody = JSON.stringify(payload);
  if (Buffer.byteLength(requestBody) > MAX_PROVIDER_REQUEST) throw new Error('providerContextTooLarge');
  let response: Response;
  try {
    response = await fetcher(url, { method: 'POST', headers: {
      'content-type': 'application/json', ...keyHeader,
    }, body: requestBody, signal, redirect: 'error' });
  } catch {
    throw new Error(signal.aborted ? 'providerAborted' : 'providerUnavailable');
  }
  if (!response.ok) throw new ProviderError(`providerHttp${response.status}`, await refusal(response));
  const parsed = await readProviderResponse(response, MAX_PROVIDER_RESPONSE, onDelta);
  const usage = extractUsage(parsed, performance.now() - startedAt);
  if (usage) onUsage?.(usage);
  return parsed;
}

/** A fresh planner is created for each run; only call IDs and bounded model context live here. */
export class ProviderPlanner implements Planner {
  private transcript: unknown[] = [];
  private callNames = new Map<string, string>();
  private lastTool?: string;
  private pending?: PendingCall;
  private processed = 0;
  private queued: Proposal[] = [];
  private malformedRetries = 0;
  private incompleteRetries = 0;
  private retryInstruction = '';
  private draftReviews = 0;
  private hasEdited = false;
  private reviewedAny = false;
  private validatedSinceEdit = false;
  private selfCheckNudges = 0;
  private planning?: DraftPlanning;
  private checklistRetries = 0;
  /** What the model said in the turn that ended without a tool call. */
  private said = '';
  private answered?: string;

  constructor(private readonly provider: ProviderName, private readonly tools: ToolDefinition[],
    private readonly options: ProviderOptions) {
    if (options.onChecklist) this.planning = new DraftPlanning(options.onChecklist);
  }

  describe(): string { return `Plan with ${this.provider}`; }

  reply(): string | undefined { return this.answered; }

  private canAsk(): boolean { return this.tools.some(({ name }) => name === ASK_USER); }

  /**
   * Whether a turn in words alone ends the run: in a chat the user may only have asked something. The model gets
   * one chance to act instead, in case it announced work and stopped.
   */
  private answersInWords(): boolean {
    if (!this.canAsk() || this.hasEdited || this.planning?.hasPlan()) return false;
    if (this.answered) return true;
    if (!this.said) return false;
    this.answered = this.said;
    if (!this.planning) return true;
    this.retryInstruction = 'You ended your turn in words. If they answer the user and nothing needs drawing or changing, reply only "ok".'
      + ' Otherwise do the work now: call plan_draft, or ask_user first when a choice is the user\'s.';
    return false;
  }

  checklistPending(): boolean { return this.planning !== undefined && !this.planning.complete(); }

  async next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null> {
    if (history.length !== this.processed && history.length !== this.processed + 1) {
      throw new Error('providerHistoryMismatch');
    }
    if (history.length === this.processed + 1) {
      if (!this.pending) throw new Error('providerHistoryMismatch');
      const exchange = history.at(-1);
      if (!exchange || exchange.name !== this.pending.name) throw new Error('providerHistoryMismatch');
      this.appendResult(this.pending, exchange.result);
      this.planning?.recordToolResult(this.pending.name, exchange.result);
      const rejected = object(exchange.result) && exchange.result.kind === 'json'
        && object(exchange.result.value) && 'error' in exchange.result.value;
      if (rejected || this.pending.name === ASK_USER) {
        for (const { id, proposal } of this.queued) {
          this.appendResult({ id, name: proposal.name, args: proposal.args }, { kind: 'json',
            value: { error: { code: 'skipped', message: rejected ? 'Replan after the previous rejected tool call.'
              : 'Written before the user answered. Call it again if it still fits the answer.' } } });
        }
        this.queued = [];
      }
      this.pending = undefined;
      this.processed++;
    } else if (this.pending) {
      throw new Error('providerHistoryMismatch');
    }
    if (this.transcript.length === 0) {
      for (const item of this.options.history ?? []) {
        this.transcript.push({ role: item.role, content: item.text });
      }
      this.transcript.push(referenceInput(prompt, this.options.references ?? []));
    }
    for (;;) {
      signal.throwIfAborted();
      const outcome = this.queued.shift() ?? this.readCall(await this.request(signal));
      if (outcome === 'retry') continue;
      if (!outcome) {
        if (this.answersInWords()) return null;
        if (this.checklistPending() && this.checklistRetries++ < 4) continue;
        if (this.planning && !this.planning.hasPlan()) throw new Error('draftChecklistIncomplete');
        return null;
      }
      const { id, proposal } = outcome;
      this.answered = undefined;
      const planned = this.planning?.process(proposal, this.validatedSinceEdit);
      if (planned !== undefined) {
        if (planned !== true && this.checklistRetries++ >= 4) {
          if (this.validatedSinceEdit && this.planning?.hasPlan() && !this.planning.hasOpenIssues()) return null;
          throw new Error('draftChecklistIncomplete');
        }
        this.appendResult({ id, name: proposal.name }, { kind: 'json', value: planned === true
          ? { recorded: true } : { error: { code: 'draftChecklist', message: planned } } });
        continue;
      }
      this.pending = { id, name: proposal.name, args: proposal.args };
      return proposal;
    }
  }

  private deepseekInstructions(): string {
    const instructions = DEEPSEEK_INSTRUCTIONS + (this.canAsk() ? ASK_USER_INSTRUCTIONS : '')
      + (this.tools.some(({ name }) => name === START_VARIANT) ? VARIANT_INSTRUCTIONS : '') + this.reviewInstructions() + (this.planning?.instruction() ?? '')
      + (this.retryInstruction ? ` ${this.retryInstruction}` : '');
    if (this.options.stepLimit === undefined) return instructions;
    const remaining = this.options.stepLimit - this.processed;
    if (this.planning && remaining <= 16) {
      return `${instructions} ${Math.max(0, remaining)} document calls remain. Reserve one for validate if validation is still needed. `
        + 'The checklist calls are separate from the document budget.';
    }
    if (remaining <= 2) {
      return `${instructions} Final steps remaining: run validate now if needed, then stop calling tools.`;
    }
    if (remaining <= 16) {
      return `${instructions} Only ${remaining} tool calls remain. Batch all remaining edits into one apply_commands call, run validate, and stop.`;
    }
    return instructions;
  }

  private appendResult(pending: PendingCall, result: unknown): void {
    this.callNames.set(pending.id, pending.name);
    this.lastTool = pending.name;
    const failed = object(result) && result.kind === 'json' && object(result.value) && 'error' in result.value;
    if (!failed) {
      if (EDIT_TOOL_NAMES.has(pending.name) || pending.name === START_VARIANT) {
        this.hasEdited = true;
        this.validatedSinceEdit = false;
      } else if (RENDER_TOOLS.has(pending.name) && object(result) && result.kind === 'png') {
        this.reviewedAny = true;
      } else if (pending.name === 'validate') {
        this.validatedSinceEdit = !this.planning
          || (object(result) && object(result.value) && result.value.valid === true);
      }
    }
    const image = this.draftImage(pending.name, result);
    let motionNote = '';
    if ((pending.name === 'render_strip' || pending.name === 'render_state_machine')
      && object(result) && result.kind === 'png' && typeof result.base64 === 'string') {
      const count = pending.name === 'render_strip'
        ? Number(pending.args?.count)
        : (Array.isArray(pending.args?.steps) ? pending.args.steps.length : 0);
      const metric = stripMotionDelta(result.base64, count);
      if (metric) {
        motionNote = metric.staticFrames
          ? ` WARNING: Frames show almost no visible motion (maxMeanDiff=${metric.maxMeanDiff}). Amplify keyframe deltas, easing contrast, or verify state machine transitions.`
          : ` Measured visible motion delta across frames: maxMeanDiff=${metric.maxMeanDiff}.`;
      }
    }
    const text = image
      ? `Current draft preview from ${pending.name}${motionNote}`
      : `${resultText(result)}${motionNote}`;
    const output = image ? [
      { type: 'input_text', text },
      { type: 'input_image', image_url: `data:image/png;base64,${image}` },
    ] : text;
    this.transcript.push({ type: 'function_call_output', call_id: pending.id, output });
  }

  private reviewsRenders(): boolean {
    return this.options.renderReview !== false && this.options.model === 'deepseek-flash';
  }

  private reviewLimit(): number {
    const limit = this.options.reviewLimit;
    return limit !== undefined && Number.isInteger(limit) ? Math.min(MAX_DRAFT_REVIEWS, Math.max(1, limit)) : DEFAULT_DRAFT_REVIEWS;
  }

  private reviewInstructions(): string {
    return this.reviewsRenders()
      && this.tools.some(({ name }) => RENDER_TOOLS.has(name))
      ? `${DRAFT_REVIEW_INSTRUCTIONS} Up to ${this.reviewLimit()} render results include an image; spend them on the moments that matter.` : '';
  }

  private draftImage(name: string, result: unknown): string | null {
    if (!this.reviewsRenders() || this.draftReviews >= this.reviewLimit()
      || !RENDER_TOOLS.has(name) || !object(result)
      || result.kind !== 'png' || typeof result.base64 !== 'string') return null;
    const image = previewPng(result.base64);
    if (!image) return null;
    this.draftReviews++;
    return image;
  }

  private async request(signal: AbortSignal): Promise<Record<string, unknown>> {
    const { key, model, fetcher = fetch } = this.options;
    const compacted = compactTranscript(this.transcript, this.callNames);
    const tools = this.planning ? [...this.tools, ...this.planning.tools()] : this.tools;
    const stream = this.options.stream ? { stream: true } : {};
    const effectiveEffort = selectReasoningEffort({
      baseEffort: this.options.reasoningEffort ?? 'none',
      processedSteps: this.processed,
      remainingSteps: this.options.stepLimit === undefined ? undefined : this.options.stepLimit - this.processed,
      lastTool: this.lastTool,
      validatedSinceEdit: this.validatedSinceEdit,
    });
    return postJson('https://api.deepseek.com/responses', { Authorization: `Bearer ${key}` }, {
      model, instructions: this.deepseekInstructions(),
      input: compacted, reasoning: { effort: effectiveEffort },
      max_output_tokens: deepseekMaxOutputTokens(effectiveEffort, this.incompleteRetries),
      tools: tools.map((tool) => ({ type: 'function', name: tool.name, description: tool.description,
        parameters: deepseekToolSchema(tool) })),
      ...stream,
    }, signal, fetcher, this.options.onDelta, this.options.onUsage);
  }

  private readCall(response: Record<string, unknown>): { id: string; proposal: ToolCall } | 'retry' | null {
    if (response.status !== undefined && response.status !== 'completed') {
      const truncated = response.status === 'incomplete' && object(response.incomplete_details)
        && response.incomplete_details.reason === 'max_output_tokens';
      if (truncated && this.incompleteRetries < MAX_INCOMPLETE_RETRIES) {
        this.incompleteRetries++;
        this.retryInstruction =
          'Your previous turn hit the output token limit before completing. Keep reasoning concise and split large SVGs or apply_commands batches into smaller tool calls.';
        return 'retry';
      }
      throw new Error('providerIncomplete');
    }
    const output = array(response.output);
    const calls = output.filter((item) => object(item) && item.type === 'function_call');
    this.said = calls.length ? '' : spoken(output);
    if (calls.length > 32) throw new Error('providerParallelCalls');
    const ids = new Set<string>();
    const parsed = calls.map((call) => {
      if (!object(call) || typeof call.call_id !== 'string' || ids.has(call.call_id)
        || typeof call.name !== 'string') throw new Error('providerMalformed');
      ids.add(call.call_id);
      let args: unknown;
      if (object(call.arguments)) args = call.arguments;
      else if (typeof call.arguments === 'string') {
        const rawArgs = call.arguments.trim();
        try { args = rawArgs ? JSON.parse(rawArgs) : {}; } catch { args = null; }
      }
      return object(args)
        ? { id: call.call_id, name: call.name, proposal: { name: call.name, args } }
        : { id: call.call_id, name: call.name, proposal: null };
    });
    if (parsed.some(({ proposal }) => !proposal)) {
      if (this.malformedRetries >= MAX_MALFORMED_RETRIES) throw new Error('providerMalformed');
      this.malformedRetries++;
      this.transcript.push(...output);
      for (const { id, name, proposal } of parsed) {
        this.appendResult({ id, name }, { kind: 'json', value: { error: proposal
          ? { code: 'skipped', message: 'Replan after malformed tool arguments.' }
          : { code: 'badArguments', message: 'Invalid JSON arguments for tool call. Emit valid JSON and retry with a smaller apply_commands batch.' } } });
      }
      return 'retry';
    }
    this.malformedRetries = 0;
    this.incompleteRetries = 0;
    this.retryInstruction = '';
    if (parsed.length === 0 && this.hasEdited) {
      const remaining = this.options.stepLimit === undefined ? 10 : this.options.stepLimit - this.processed;
      const hasRenderTool = this.tools.some(({ name }) => RENDER_TOOLS.has(name));
      const hasValidateTool = this.tools.some(({ name }) => name === 'validate');
      if (this.reviewsRenders() && hasRenderTool && !this.reviewedAny && this.selfCheckNudges < MAX_SELF_CHECK_NUDGES && remaining >= 2) {
        this.selfCheckNudges++;
        this.transcript.push(...output);
        this.retryInstruction =
          'Do not stop yet: inspect your work visually using render_frame, render_strip, render_state_machine, or verify_motion with output strip. Compare against the prompt and attached references, fix any visual/animation issues, then run validate.';
        return 'retry';
      }
      if (hasValidateTool && !this.validatedSinceEdit && this.selfCheckNudges < MAX_SELF_CHECK_NUDGES && remaining >= 1) {
        this.selfCheckNudges++;
        this.transcript.push(...output);
        this.retryInstruction =
          'Before finishing, run validate (and perf_report if available) to confirm the document has no issues.';
        return 'retry';
      }
    }
    this.queued = parsed.map(({ id, proposal }) => ({ id, proposal: proposal! }));
    this.transcript.push(...output);
    return this.queued.shift() ?? null;
  }
}
