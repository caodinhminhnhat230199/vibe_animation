import { anthropicSystemBlocks, compactTranscript } from './compaction.js';
import { referenceInput, referenceLabel, REFERENCE_DATA_PREFIX, type ChatHistoryItem, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
import { DraftPlanning, type DraftChecklist } from './draft-checklist.js';
import type { Exchange, Planner, ToolCall } from './planner.js';
import { previewPng, stripMotionDelta } from './png.js';
import { MOTION_RECIPES } from './recipes.js';
import { selectReasoningEffort } from './routing.js';
import { extractUsage, readProviderResponse, type StepUsage, type StreamDelta } from './stream.js';

export type ProviderName = 'openai' | 'anthropic' | 'gemini';
type AdapterName = ProviderName | 'deepseek';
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
  baseUrl?: string;
  stream?: boolean;
  onDelta?: (delta: StreamDelta) => void;
  onUsage?: (usage: StepUsage) => void;
  onChecklist?: (checklist: DraftChecklist) => void;
}
interface PendingCall { id: string; name: string; args?: Record<string, unknown> }
interface Proposal { id: string; proposal: ToolCall }

const MAX_PROVIDER_RESPONSE = 2 * 1024 * 1024;
const MAX_MALFORMED_RETRIES = 2;
const MAX_INCOMPLETE_RETRIES = 2;
const MAX_SELF_CHECK_NUDGES = 2;
/** Render results sent back as images per run; only the latest two stay in context (compaction.ts). */
export const DEFAULT_DRAFT_REVIEWS = 6;
export const MAX_DRAFT_REVIEWS = 12;
const RENDER_TOOLS = new Set(['render_frame', 'render_strip', 'render_state_machine', 'verify_motion']);

const EDIT_TOOL_NAMES = new Set([
  'create_shape', 'set_property', 'add_keyframes', 'set_interpolation',
  'create_state_machine', 'add_transition', 'apply_commands', 'import_svg',
  'clone_subtree', 'layout_nodes', 'animate_preset', 'build_interaction', 'morph_path', 'repeat_node', 'particle_burst', 'follow_through', 'motion_blur', 'sheen', 'trace_reference', 'import_reference_parts', 'import_figma',
]);

function deepseekMaxOutputTokens(effort?: DeepSeekReasoningEffort, retry = 0): number {
  const base = effort === 'max' ? 65_536 : effort === 'high' ? 32_768 : effort === 'low' ? 16_384 : 8_192;
  return retry > 0 ? Math.min(65_536, base * 2) : base;
}
const DRAFT_REVIEW_INSTRUCTIONS =
  ' Before final validation, review the draft in a separate tool turn with an available render tool (render_frame or render_strip).' +
  ' Use render_frame at 320x320 for composition/detail checks and render_strip (3-4 frames at 180x180) to verify visible motion.' +
  ' Compare silhouette, facial details, proportions, colors, clean transparency, alignment, and smooth motion directly against the prompt and attached references.' +
  ' Fix visible differences and render again before validating. Also check perf_report when available.';
const INSTRUCTIONS = 'You edit a vbie animation through the available tools. Inspect before editing when useful. ' +
  'Use at most one tool per turn. Finish after validating the document. Never invent tool results.';
const DEEPSEEK_INSTRUCTIONS =
  'You edit a vbie animation through the available tools. Inspect before editing when useful. Finish after validating the document. Never invent tool results.' +
  ' REFERENCE FIDELITY RULE: When still reference image(s) of a character, mascot, creature, or illustrated artwork are attached and import_reference_parts is available, ALWAYS use import_reference_parts to slice the actual reference artwork into cleanly rigged transparent PNG layers (head, torso, ears, individual tails/limbs with pivots at joints), then position/scale the returned {id, width, height} Group nicely centered on the artboard. NEVER hand-draw complex illustrated characters from scratch with import_svg or crude primitives when a still reference image is attached. When 2+ form/state images are attached (e.g. Idle at referenceIndex 0 and Active/Fire at referenceIndex 1), import parts from both references aligned to the exact same artboard center and scale, and animate their bones, opacity cross-fade, and lightweight procedural VFX (aura, sparks, trails).' +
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
  ' For rigged PNG parts from import_reference_parts, supply normalized polygon outlines (0..1) and joint pivots in clockwise/counterclockwise order, importing parent parts before children and animating the returned bone IDs smoothly with rotation/scale/x/y keyframes.' +
  ' Place originX/originY at each joint in local coordinates and compensate x/y to preserve the resting pose.' +
  ' For smooth bending use a short Bone chain and Skin on a PointsPath. Inspect get_rig and blend weights across neighboring bones.' +
  ' Ease moves with cubic interpolation, use spring for settling, and delay secondary motion along a chain for follow-through.' +
  ' Match the starting and ending poses of loops and use an intermediate pose to show the motion clearly.' +
  ' If a tool returns error, the call was rejected. Inspect the affected objects, correct the arguments, and retry before finishing.' +
  ' Use animate_preset (fadeIn/popIn/slideUp/overshoot/pulseGlow/hoverLift/pressSquish/squashStretch/anticipation/shake/twinkle/wiggle/flicker/radialBurst/suckIn/shockwave/drawOn/borderSweep) with stagger for expressive cubic/spring motion instead of timid tiny linear deltas; place burst targets at their final positions and pass center. When a StateMachine exists, verify Hover/Pressed transitions with render_state_machine before stopping.' +
  ' Mandatory workflow before stopping: review with render_frame (320x320) and render_strip (180x180) or render_state_machine, compare against the prompt and references, fix flaws, run perf_report if available, and run validate as final check.'
  + ` ${MOTION_RECIPES}`;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function array(value: unknown): unknown[] {
  if (!Array.isArray(value)) throw new Error('providerMalformed');
  return value;
}

function toolCall(name: unknown, args: unknown): ToolCall {
  if (typeof name !== 'string' || !object(args)) throw new Error('providerMalformed');
  return { name, args };
}

function deepseekToolSchema(tool: ToolDefinition): Record<string, unknown> {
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

function resultText(value: unknown): string {
  if (object(value) && value.kind === 'png' && typeof value.base64 === 'string') {
    return JSON.stringify({ kind: 'png', base64Length: value.base64.length });
  }
  const raw = JSON.stringify(value);
  if (raw === undefined) return 'null';
  return raw.length <= 65_536 ? raw : JSON.stringify({ truncated: true, byteLength: Buffer.byteLength(raw) });
}

async function postJson(url: string, keyHeader: Record<string, string>, payload: unknown,
  signal: AbortSignal, fetcher: typeof fetch, onDelta?: (delta: StreamDelta) => void,
  onUsage?: (usage: StepUsage) => void): Promise<Record<string, unknown>> {
  const startedAt = performance.now();
  const requestBody = JSON.stringify(payload);
  if (Buffer.byteLength(requestBody) > MAX_PROVIDER_RESPONSE) throw new Error('providerContextTooLarge');
  let response: Response;
  try {
    response = await fetcher(url, { method: 'POST', headers: {
      'content-type': 'application/json', ...keyHeader,
    }, body: requestBody, signal, redirect: 'error' });
  } catch {
    throw new Error(signal.aborted ? 'providerAborted' : 'providerUnavailable');
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`providerHttp${response.status}`);
  }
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

  constructor(private readonly provider: AdapterName, private readonly tools: ToolDefinition[],
    private readonly options: ProviderOptions) {
    if (options.onChecklist) this.planning = new DraftPlanning(options.onChecklist);
  }

  describe(): string { return `Plan with ${this.provider}`; }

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
      if (this.provider === 'deepseek' && object(exchange.result) && exchange.result.kind === 'json'
        && object(exchange.result.value) && 'error' in exchange.result.value) {
        for (const { id, proposal } of this.queued) {
          this.appendResult({ id, name: proposal.name, args: proposal.args }, { kind: 'json',
            value: { error: { code: 'skipped', message: 'Replan after the previous rejected tool call.' } } });
        }
        this.queued = [];
      }
      this.pending = undefined;
      this.processed++;
    } else if (this.pending) {
      throw new Error('providerHistoryMismatch');
    }
    if (this.transcript.length === 0) {
      if (this.provider === 'deepseek') {
        for (const item of this.options.history ?? []) {
          this.transcript.push({ role: item.role, content: item.text });
        }
        this.transcript.push(referenceInput(prompt, this.options.references ?? []));
      } else this.transcript.push(this.referenceMessage(prompt));
    }
    for (;;) {
      signal.throwIfAborted();
      const outcome = this.queued.shift() ?? this.readCall(await this.request(signal));
      if (outcome === 'retry') continue;
      if (!outcome) {
        if (this.checklistPending() && this.checklistRetries++ < 4) continue;
        if (this.planning && !this.planning.hasPlan()) throw new Error('draftChecklistIncomplete');
        return null;
      }
      const { id, proposal } = outcome;
      const planned = this.planning?.process(proposal, this.validatedSinceEdit);
      if (planned !== undefined) {
        if (planned !== true && this.checklistRetries++ >= 4) {
          if (this.validatedSinceEdit && this.planning?.hasPlan()) return null;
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

  private referenceMessage(prompt: string): unknown {
    const frames = this.options.references ?? [];
    if (this.provider === 'openai') return frames.length ? referenceInput(prompt, frames) : { role: 'user', content: prompt };
    const content = [
      { type: 'text', text: prompt },
      ...frames.flatMap((frame, index) => {
        const data = frame.image.slice(REFERENCE_DATA_PREFIX.length);
        const image = this.provider === 'anthropic'
          ? { type: 'image', source: { type: 'base64', media_type: 'image/jpeg', data } }
          : { type: 'image', mime_type: 'image/jpeg', data };
        return [{ type: 'text', text: referenceLabel(frame, index) }, image];
      }),
    ];
    return this.provider === 'anthropic'
      ? { role: 'user', content: frames.length ? content : prompt }
      : { type: 'user_input', content };
  }

  private deepseekInstructions(): string {
    const instructions = DEEPSEEK_INSTRUCTIONS + this.reviewInstructions() + (this.planning?.instruction() ?? '')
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
      if (EDIT_TOOL_NAMES.has(pending.name)) {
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
    if (this.provider === 'openai' || this.provider === 'deepseek') {
      const output = image ? [
        { type: 'input_text', text },
        { type: 'input_image', image_url: `data:image/png;base64,${image}` },
      ] : text;
      this.transcript.push({ type: 'function_call_output', call_id: pending.id, output });
    } else if (this.provider === 'anthropic') {
      const content = image ? [
        { type: 'text', text },
        { type: 'image', source: { type: 'base64', media_type: 'image/png', data: image } },
      ] : text;
      this.transcript.push({ role: 'user', content: [{ type: 'tool_result',
        tool_use_id: pending.id, content }] });
    } else {
      const content = [{ type: 'text', text }];
      this.transcript.push({ type: 'function_result', name: pending.name, call_id: pending.id,
        result: image ? [...content, { type: 'image', mime_type: 'image/png', data: image }] : content });
    }
  }

  private reviewsRenders(): boolean {
    return this.provider === 'deepseek'
      ? this.options.model === 'deepseek-flash' && this.options.renderReview !== false
      : this.options.renderReview === true;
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
    const instructions = INSTRUCTIONS + this.reviewInstructions() + (this.planning?.instruction() ?? '');
    const compacted = compactTranscript(this.transcript, this.callNames);
    const tools = this.planning ? [...this.tools, ...this.planning.tools()] : this.tools;
    const functions = tools.map(({ name, description, inputSchema }) => ({
      name, description, parameters: inputSchema,
    }));
    if (this.provider === 'deepseek') {
      const deepseekTools = tools.map((tool) => ({
        type: 'function',
        name: tool.name,
        description: tool.description,
        parameters: deepseekToolSchema(tool),
      }));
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
        tools: deepseekTools,
        ...(this.options.stream ? { stream: true } : {}),
      }, signal, fetcher, this.options.onDelta, this.options.onUsage);
    }
    if (this.provider === 'openai') {
      const endpoint = this.options.baseUrl ? `${this.options.baseUrl}/responses` : 'https://api.openai.com/v1/responses';
      return postJson(endpoint, { Authorization: `Bearer ${key}` }, {
        model, store: false, instructions, input: compacted,
        parallel_tool_calls: false, tools: functions.map((tool) => ({ type: 'function', ...tool, strict: false })),
        ...(this.options.stream ? { stream: true } : {}),
      }, signal, fetcher, this.options.onDelta, this.options.onUsage);
    }
    if (this.provider === 'anthropic') {
      return postJson('https://api.anthropic.com/v1/messages', {
        'x-api-key': key, 'anthropic-version': '2023-06-01',
      }, { model, max_tokens: 2048, system: anthropicSystemBlocks(instructions), messages: compacted,
        tool_choice: { type: 'auto', disable_parallel_tool_use: true },
        tools: tools.map(({ name, description, inputSchema }) => ({
          name, description, input_schema: inputSchema,
        })),
        ...(this.options.stream ? { stream: true } : {}),
      }, signal, fetcher, this.options.onDelta, this.options.onUsage);
    }
    return postJson('https://generativelanguage.googleapis.com/v1beta/interactions', {
      'x-goog-api-key': key, 'Api-Revision': '2026-05-20',
    }, { model, store: false, system_instruction: instructions,
      input: compacted, tools: functions.map((tool) => ({ type: 'function', ...tool })),
    }, signal, fetcher, this.options.onDelta, this.options.onUsage);
  }

  private readCall(response: Record<string, unknown>): { id: string; proposal: ToolCall } | 'retry' | null {
    if (this.provider === 'deepseek') {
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
    if (this.provider === 'openai') {
      if (response.status !== undefined && response.status !== 'completed') throw new Error('providerIncomplete');
      const output = array(response.output);
      const calls = output.filter((item) => object(item) && item.type === 'function_call');
      if (calls.length > 1) throw new Error('providerParallelCalls');
      const ids = new Set<string>();
      this.queued = calls.map((call) => {
        if (!object(call) || typeof call.call_id !== 'string' || ids.has(call.call_id)
          || typeof call.arguments !== 'string') throw new Error('providerMalformed');
        ids.add(call.call_id);
        const rawArgs = call.arguments.trim();
        let args: unknown;
        try { args = rawArgs ? JSON.parse(rawArgs) : {}; } catch { throw new Error('providerMalformed'); }
        return { id: call.call_id, proposal: toolCall(call.name, args) };
      });
      this.transcript.push(...output);
      return this.queued.shift() ?? null;
    }
    if (this.provider === 'anthropic') {
      if (response.stop_reason === 'max_tokens') throw new Error('providerIncomplete');
      const content = array(response.content);
      const calls = content.filter((item) => object(item) && item.type === 'tool_use');
      if (calls.length > 1) throw new Error('providerParallelCalls');
      this.transcript.push({ role: 'assistant', content });
      if (!calls.length) return null;
      const call = calls[0];
      if (!object(call) || typeof call.id !== 'string') throw new Error('providerMalformed');
      return { id: call.id, proposal: toolCall(call.name, call.input) };
    }
    if (response.status !== undefined && response.status !== 'completed'
      && response.status !== 'requires_action') throw new Error('providerIncomplete');
    const steps = array(response.steps);
    const calls = steps.filter((item) => object(item) && item.type === 'function_call');
    if (calls.length > 1) throw new Error('providerParallelCalls');
    this.transcript.push(...steps);
    if (!calls.length) return null;
    const call = calls[0];
    if (!object(call) || typeof call.id !== 'string') throw new Error('providerMalformed');
    return { id: call.id, proposal: toolCall(call.name, call.arguments) };
  }
}
