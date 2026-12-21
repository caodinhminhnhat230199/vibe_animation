/**
 * Routes for the agent CLIs on this computer: each CLI run's MCP endpoint, the CLIs' install and sign-in state,
 * and the fixed install and sign-in jobs (ADR-0018).
 */
import type { IncomingMessage, ServerResponse } from 'node:http';
import type { CliProvider } from './cli-agents.js';
import { MAX_DEEPSEEK_BODY } from './deepseek.js';
import { body, HttpError, json, object } from './http.js';
import { mcpReply, type McpHandler } from './mcp.js';
import { CLI_PROVIDERS, type AgentSetup, type JobKind } from './setup.js';

const MAX_JOB_BODY = 1024;

export interface LocalContext {
  trustedOrigin: boolean;
  /** The MCP endpoints of the running CLI runs, by token. */
  mcpSessions: Map<string, McpHandler>;
  setup: AgentSetup;
}

/** Handles the request when it is one of these routes; false otherwise. */
export async function localRoute(request: IncomingMessage, response: ServerResponse, context: LocalContext): Promise<boolean> {
  const mcp = request.url?.match(/^\/mcp\/([0-9a-f]{48})$/);
  if (mcp) {
    // A CLI of a running run: it sends no Origin, and only it knows the token.
    const handler = context.mcpSessions.get(mcp[1] ?? '');
    if (!handler) throw new HttpError(404, 'notFound');
    if (request.method !== 'POST') throw new HttpError(405, 'methodNotAllowed');
    const { value } = await body(request, MAX_DEEPSEEK_BODY);
    const reply = await mcpReply(value, handler);
    if (reply) json(response, 200, reply);
    else { response.writeHead(202); response.end(); }
    return true;
  }
  if (request.url === '/v1/agent/local' && request.method === 'GET') {
    // The editor's cross-origin fetch always carries its Origin; nothing else may probe this computer.
    if (!context.trustedOrigin) throw new HttpError(403, 'originDenied');
    json(response, 200, { agents: await context.setup.state() });
    return true;
  }
  const job = request.method === 'POST' && request.url?.match(/^\/v1\/agent\/local\/(install|login|update)$/);
  if (job) {
    // Installs and sign-ins start only from the editor page, and only when its origin was set on purpose
    // (the default origin is any Vite dev server's).
    if (!context.trustedOrigin || !process.env.VBIE_AI_ORIGIN) throw new HttpError(403, 'originDenied');
    const { value } = await body(request, MAX_JOB_BODY);
    const provider = object(value) ? value.provider : undefined;
    if (!CLI_PROVIDERS.includes(provider as CliProvider)) throw new HttpError(400, 'badProvider');
    if (!context.setup.start(provider as CliProvider, job[1] as JobKind)) throw new HttpError(409, 'jobRunning');
    response.writeHead(202);
    response.end();
    return true;
  }
  return false;
}
