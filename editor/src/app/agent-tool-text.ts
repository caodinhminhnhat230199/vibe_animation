/** How an agent run's tool calls read in the chat: step names, change names and hints for rejected calls. */
export const EDITS: Record<string, string> = {
  create_shape: 'Create shape', set_property: 'Set property', add_keyframes: 'Add keyframes',
  set_interpolation: 'Set easing', create_state_machine: 'Create state machine', add_transition: 'Add transition',
  import_svg: 'Import SVG',
  import_figma: 'Import Figma',
  clone_subtree: 'Clone subtree',
  layout_nodes: 'Layout nodes',
  animate_preset: 'Animate preset',
  build_interaction: 'Build interaction',
  morph_path: 'Morph path',
  repeat_node: 'Repeat node',
  particle_burst: 'Particle burst',
  follow_through: 'Follow through',
  motion_blur: 'Motion blur',
  sheen: 'Sheen',
  trace_reference: 'Trace reference',
  import_reference_parts: 'Import reference parts',
  rig_character: 'Rig character',
  import_reference_svg: 'Import reference SVG',
  mesh_image_part: 'Mesh image part',
  draw_pixels: 'Draw pixel art',
  brush_stroke: 'Draw brush strokes',
  place_icon: 'Place icon',
  draw_line: 'Draw line',
  arrange_nodes: 'Arrange layers',
  copy_style: 'Copy style',
  apply_saved_motion: 'Apply saved motion',
};

/** What a batch of edit commands does, by the start of the command's name; the first match counts. */
const WORK: [RegExp, string][] = [
  [/keyframe|animation|interpolation|^keyed|^addEventKey/i, 'Animate'],
  [/^addStateMachine|^add(Layer|State|Input|Listener|Event|Transition|Condition)/, 'Add interaction'],
  [/^addBone|^bindSkin|^setVertexWeights|^addConstraint/, 'Rig'],
  [/^(create|add|duplicate|paste|boolean)/, 'Draw'],
  [/^(move|transform|place|group|ungroup)/, 'Arrange'],
  [/^delete/, 'Remove'],
];
const LOOKS: Record<string, string> = {
  render_frame: 'Look at the drawing', render_strip: 'Watch the motion', render_state_machine: 'Try the interaction',
  validate: 'Check the file', quality_report: 'Check the quality', analyze_reference: 'Study the reference',
  get_document_summary: 'Read the document', query_nodes: 'Read the layers', get_state_machines: 'Read the interactions', get_rig: 'Read the rig',
};

/** A tool call in plain words, for the progress the user follows. */
export function stepLabel(name: string, args: Record<string, unknown>): string {
  if (name === 'apply_commands' && Array.isArray(args.commands)) {
    const work = args.commands.map((command: unknown) => {
      const op = typeof command === 'object' && command !== null ? String((command as { op?: unknown }).op) : '';
      return WORK.find(([pattern]) => pattern.test(op))?.[1] ?? 'Adjust';
    });
    return [...new Set(work)].join(' · ') || 'Edit';
  }
  if (Object.hasOwn(EDITS, name)) return EDITS[name]!;
  if (Object.hasOwn(LOOKS, name)) return LOOKS[name]!;
  const words = name.replaceAll('_', ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function hasDefaultFontlessText(command: unknown): boolean {
  if (typeof command !== 'object' || command === null) return false;
  const item = command as { op?: unknown; fontId?: unknown; commands?: unknown };
  if (item.op === 'addText' && item.fontId == null) return true;
  return item.op === 'keyed' && Array.isArray(item.commands) && item.commands.some(hasDefaultFontlessText);
}

export function needsDefaultFont(name: string, args: Record<string, unknown>): boolean {
  return name === 'apply_commands' && Array.isArray(args.commands) && args.commands.some(hasDefaultFontlessText);
}

export function errorHint(text: string): string | undefined {
  if (/boolChange/i.test(text)) return 'Use "setTrue", "setFalse", or "toggle" for ListenerAction setBool change.';
  if (/pointerEvent/i.test(text)) return 'Use "down", "up", "enter", "exit", or "move" for pointerEvent.';
  if (/\b(op|operator)\b/i.test(text) && /enum/i.test(text)) {
    return 'Use "equal", "notEqual", "less", "lessOrEqual", "greater", or "greaterOrEqual" for condition operator.';
  }
  if (/\bloop\b/i.test(text) && /enum/i.test(text)) return 'Use "oneShot", "loop", or "pingPong" for animation loop.';
  if (/Shape has no property/i.test(text)) {
    return 'Shape is a container; use setSize in apply_commands or set width/height/cornerRadius on its child geometry ID from get_document_summary.';
  }
  if (/expects a color/i.test(text)) return 'Colors must be #RRGGBB or #AARRGGBB (alpha first, e.g. #402EFF7B).';
  return undefined;
}

export function changes(name: string, args: Record<string, unknown>): string[] {
  if (Object.hasOwn(EDITS, name)) return [EDITS[name]!];
  if (name !== 'apply_commands' || !Array.isArray(args.commands)) return [];
  return args.commands.map((command: { op: string }) => {
    const label = command.op.replace(/[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`);
    return label.charAt(0).toUpperCase() + label.slice(1);
  });
}
