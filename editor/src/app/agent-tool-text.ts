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
};

export function stepLabel(name: string, args: Record<string, unknown>): string {
  if (name === 'apply_commands' && Array.isArray(args.commands)) {
    const ops: string[] = [];
    for (const item of args.commands) {
      if (typeof item === 'object' && item !== null && typeof (item as { op?: unknown }).op === 'string') {
        const op = (item as { op: string }).op;
        if (!ops.includes(op)) ops.push(op);
      }
    }
    const preview = ops.slice(0, 3).join(', ') + (ops.length > 3 ? ', …' : '');
    return ops.length ? `apply_commands (${args.commands.length} ops: ${preview})` : `apply_commands (${args.commands.length} ops)`;
  }
  if (name === 'create_shape' && typeof args.kind === 'string') return `create_shape (${args.kind})`;
  if (name === 'set_property' && args.key !== undefined) return `set_property (id ${String(args.id ?? '?')} · ${String(args.key)})`;
  if (name === 'add_keyframes' && Array.isArray(args.keyframes)) return `add_keyframes (${args.keyframes.length} keys)`;
  if (name === 'render_frame' && args.width && args.height) return `render_frame (${String(args.width)}×${String(args.height)})`;
  if (name === 'render_strip' && args.count) return `render_strip (${String(args.count)} frames)`;
  if (name === 'clone_subtree' && args.count) return `clone_subtree (×${String(args.count)})`;
  if (name === 'layout_nodes' && typeof args.mode === 'string') return `layout_nodes (${args.mode})`;
  if (name === 'render_state_machine' && Array.isArray(args.steps)) return `render_state_machine (${args.steps.length} steps)`;
  if (name === 'animate_preset' && typeof args.preset === 'string') return `animate_preset (${args.preset})`;
  if (name === 'rig_character' && Array.isArray(args.parts)) return `rig_character (${args.parts.length} parts)`;
  return name;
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
