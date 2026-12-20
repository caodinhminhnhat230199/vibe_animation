/** HTTP helpers shared by the gateway routes. */
import type { IncomingMessage, ServerResponse } from 'node:http';

export class HttpError extends Error {
  constructor(readonly status: number, readonly code: string) { super(code); }
}

export async function body(request: IncomingMessage, limit: number): Promise<{ value: unknown; bytes: number }> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    let size = 0;
    let stopped = false;
    request.on('data', (chunk: Buffer) => {
      if (stopped) return;
      size += chunk.length;
      if (size > limit) {
        stopped = true;
        chunks.length = 0;
        reject(new HttpError(413, 'requestTooLarge'));
        return;
      }
      chunks.push(chunk);
    });
    request.on('end', () => {
      if (stopped) return;
      try { resolve({ value: JSON.parse(Buffer.concat(chunks).toString('utf8')) as unknown, bytes: size }); }
      catch { reject(new HttpError(400, 'badJson')); }
    });
    request.on('error', reject);
    request.on('close', () => {
      if (!request.complete && !stopped) {
        stopped = true;
        reject(new HttpError(400, 'clientClosed'));
      }
    });
  });
}

export function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function json(response: ServerResponse, status: number, value: unknown): void {
  response.writeHead(status, { 'content-type': 'application/json; charset=utf-8' });
  response.end(JSON.stringify(value));
}
