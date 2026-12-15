import { createGateway } from './gateway.js';

const raw = Number(process.env.VBIE_AI_PORT ?? 8787);
if (!Number.isInteger(raw) || raw < 1 || raw > 65535) throw new Error('VBIE_AI_PORT must be 1..65535');
createGateway().listen(raw, '127.0.0.1');
