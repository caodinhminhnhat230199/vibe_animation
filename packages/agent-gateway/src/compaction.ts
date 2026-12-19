/** Transcript compaction and provider prompt-caching helpers to keep context tight and fast. */

const SUPERSEDABLE_TOOLS = new Set(['get_document_summary', 'query_nodes', 'get_state_machines', 'get_rig']);
const MAX_ACTIVE_RENDER_IMAGES = 2;
/** The latest edit batches stay verbatim; older ones over this size keep only their command count. */
const KEEP_EDIT_BATCHES = 2;
const MIN_COMPACT_ARGUMENT_CHARS = 2048;

function commandCount(args: unknown): number {
  const value = typeof args === 'string' ? (() => { try { return JSON.parse(args) as unknown; } catch { return null; } })() : args;
  return isObj(value) && Array.isArray(value.commands) ? value.commands.length : 0;
}

function compactedEdit(args: unknown) {
  return { compacted: true, commands: commandCount(args), note: 'Earlier apply_commands batch; its effects are in the document.' };
}

/** Index of each apply_commands call: Responses `function_call` items and Anthropic `tool_use` blocks. */
function editCalls(transcript: readonly unknown[]): number[] {
  const out: number[] = [];
  transcript.forEach((entry, i) => {
    if (!isObj(entry)) return;
    if (entry.type === 'function_call' && entry.name === 'apply_commands') out.push(i);
    else if (entry.role === 'assistant' && Array.isArray(entry.content)
      && entry.content.some((part) => isObj(part) && part.type === 'tool_use' && part.name === 'apply_commands')) out.push(i);
  });
  return out;
}

function compactEditCall(entry: Record<string, unknown>): Record<string, unknown> {
  if (entry.type === 'function_call') {
    const args = entry.arguments;
    return typeof args === 'string' && args.length >= MIN_COMPACT_ARGUMENT_CHARS
      ? { ...entry, arguments: JSON.stringify(compactedEdit(args)) }
      : entry;
  }
  const content = (entry.content as unknown[]).map((part) => {
    if (!isObj(part) || part.type !== 'tool_use' || part.name !== 'apply_commands') return part;
    return JSON.stringify(part.input ?? null).length >= MIN_COMPACT_ARGUMENT_CHARS
      ? { ...part, input: compactedEdit(part.input) }
      : part;
  });
  return { ...entry, content };
}

function isObj(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function hasImageBlock(output: unknown): boolean {
  if (!Array.isArray(output)) return false;
  return output.some((part) => isObj(part)
    && (part.type === 'input_image' || part.type === 'image'));
}

function stripImages(output: unknown, textType: 'input_text' | 'text'): unknown {
  if (!Array.isArray(output)) return output;
  const kept = output.filter((part) => !isObj(part) || (part.type !== 'input_image' && part.type !== 'image'));
  return [...kept, { type: textType, text: '[Earlier draft preview image compacted]' }];
}

/**
 * Returns a compacted shallow copy of `transcript`:
 * - Replaces superseded large read-only snapshots (`get_document_summary`, `query_nodes`, etc.)
 *   when a newer result for the same tool exists later in the transcript.
 * - Retains at most `MAX_ACTIVE_RENDER_IMAGES` recent tool-result preview images.
 * - Replaces the arguments of `apply_commands` calls older than the last `KEEP_EDIT_BATCHES` with a command count.
 */
export function compactTranscript(
  transcript: readonly unknown[],
  callNames: ReadonlyMap<string, string>,
): unknown[] {
  const latestByTool = new Map<string, number>();
  const imageIndices: number[] = [];

  for (let i = 0; i < transcript.length; i++) {
    const entry = transcript[i];
    if (!isObj(entry)) continue;
    if (entry.type === 'function_call_output' && typeof entry.call_id === 'string') {
      const tool = callNames.get(entry.call_id);
      if (tool && SUPERSEDABLE_TOOLS.has(tool)) latestByTool.set(tool, i);
      if (hasImageBlock(entry.output)) imageIndices.push(i);
    } else if (entry.type === 'function_result') {
      if (hasImageBlock(entry.result)) imageIndices.push(i);
    } else if (entry.role === 'user' && Array.isArray(entry.content)) {
      const first = entry.content[0];
      if (isObj(first) && first.type === 'tool_result' && typeof first.tool_use_id === 'string') {
        const tool = callNames.get(first.tool_use_id);
        if (tool && SUPERSEDABLE_TOOLS.has(tool)) latestByTool.set(tool, i);
        if (hasImageBlock(first.content)) imageIndices.push(i);
      }
    }
  }

  const keepImages = new Set(imageIndices.slice(-MAX_ACTIVE_RENDER_IMAGES));
  const oldEdits = new Set(editCalls(transcript).slice(0, -KEEP_EDIT_BATCHES));

  return transcript.map((entry, idx) => {
    if (!isObj(entry)) return entry;
    if (oldEdits.has(idx)) return compactEditCall(entry);
    if (entry.type === 'function_call_output' && typeof entry.call_id === 'string') {
      const tool = callNames.get(entry.call_id);
      if (tool && SUPERSEDABLE_TOOLS.has(tool) && latestByTool.get(tool) !== idx) {
        return {
          ...entry,
          output: `{"compacted":true,"tool":${JSON.stringify(tool)},"note":"Superseded by a newer snapshot."}`,
        };
      }
      if (hasImageBlock(entry.output) && !keepImages.has(idx)) {
        return { ...entry, output: stripImages(entry.output, 'input_text') };
      }
    } else if (entry.type === 'function_result' && hasImageBlock(entry.result) && !keepImages.has(idx)) {
      return { ...entry, result: stripImages(entry.result, 'text') };
    } else if (entry.role === 'user' && Array.isArray(entry.content)) {
      const first = entry.content[0];
      if (isObj(first) && first.type === 'tool_result' && typeof first.tool_use_id === 'string') {
        const tool = callNames.get(first.tool_use_id);
        if (tool && SUPERSEDABLE_TOOLS.has(tool) && latestByTool.get(tool) !== idx) {
          return {
            ...entry,
            content: [{
              ...first,
              content: `{"compacted":true,"tool":${JSON.stringify(tool)},"note":"Superseded by a newer snapshot."}`,
            }],
          };
        }
        if (hasImageBlock(first.content) && !keepImages.has(idx)) {
          return {
            ...entry,
            content: [{ ...first, content: stripImages(first.content, 'text') }],
          };
        }
      }
    }
    return entry;
  });
}

/** Formats Anthropic system instructions with ephemeral prompt caching enabled. */
export function anthropicSystemBlocks(instructions: string) {
  return [{ type: 'text', text: instructions, cache_control: { type: 'ephemeral' } }];
}
