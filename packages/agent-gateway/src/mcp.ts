/**
 * The smallest MCP server the local agent CLIs need (Streamable HTTP, JSON responses only): initialize,
 * tools/list and tools/call. Each run gets its own endpoint; see cli-planner.ts.
 */

export interface McpTool { name: string; description: string; inputSchema: Record<string, unknown> }
export type McpContent = { type: 'text'; text: string } | { type: 'image'; data: string; mimeType: string };
export interface McpToolResult { content: McpContent[]; isError?: boolean }
export interface McpHandler {
  tools: readonly McpTool[];
  call(name: string, args: Record<string, unknown>): Promise<McpToolResult>;
}

const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05'];

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function failure(id: unknown, code: number, message: string) {
  return { jsonrpc: '2.0', id: id ?? null, error: { code, message } };
}

/** The JSON-RPC reply to one client message, or null for a notification or a response (HTTP 202). */
export async function mcpReply(message: unknown, handler: McpHandler): Promise<Record<string, unknown> | null> {
  if (!object(message) || message.jsonrpc !== '2.0') return failure(null, -32600, 'Invalid request');
  const { id, method, params } = message;
  if (typeof method !== 'string') return 'result' in message || 'error' in message ? null : failure(id, -32600, 'Invalid request');
  if (id === undefined) return null;
  if (method === 'initialize') {
    const asked = object(params) ? params.protocolVersion : undefined;
    return { jsonrpc: '2.0', id, result: {
      protocolVersion: typeof asked === 'string' && VERSIONS.includes(asked) ? asked : VERSIONS[0],
      capabilities: { tools: {} },
      serverInfo: { name: 'vbie', version: '1' },
    } };
  }
  if (method === 'ping') return { jsonrpc: '2.0', id, result: {} };
  if (method === 'tools/list') return { jsonrpc: '2.0', id, result: { tools: handler.tools } };
  if (method === 'tools/call') {
    if (!object(params) || typeof params.name !== 'string') return failure(id, -32602, 'Invalid params');
    const args = params.arguments === undefined ? {} : params.arguments;
    if (!object(args)) return failure(id, -32602, 'Invalid params');
    if (!handler.tools.some((tool) => tool.name === params.name)) return failure(id, -32602, `Unknown tool: ${params.name}`);
    return { jsonrpc: '2.0', id, result: await handler.call(params.name, args) };
  }
  return failure(id, -32601, 'Method not found');
}
