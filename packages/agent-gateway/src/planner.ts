/** Tool proposals contain arguments only. The browser owns and executes the document. */
export interface ToolCall { name: string; args: Record<string, unknown> }
export interface Exchange extends ToolCall { result: unknown }
export interface Planner {
  describe(prompt: string): string;
  next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null>;
}

/** Small deterministic planner used by the HTTP loop tests; more patterns follow in P6b. */
export class BuiltInPlanner implements Planner {
  describe(prompt: string): string { return `Offline plan for: ${prompt.slice(0, 120)}`; }

  async next(prompt: string, history: readonly Exchange[]): Promise<ToolCall | null> {
    if (!/\b(box|rectangle|rect)\b/i.test(prompt)) return null;
    if (history.length === 0) {
      return { name: 'create_shape', args: { parentId: 1, kind: 'rect', rect: [80, 80, 120, 80] } };
    }
    if (history.length === 1) return { name: 'validate', args: {} };
    return null;
  }
}
