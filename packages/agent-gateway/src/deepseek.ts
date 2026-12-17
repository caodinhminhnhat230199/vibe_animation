export interface ReferenceFrame { image: string; time?: number }
export const MAX_DEEPSEEK_BODY = 1024 * 1024;

export function expansionAllowed(commands: unknown): boolean {
  if (!Array.isArray(commands)) return true;
  return commands.every((command) => command?.op !== 'duplicate'
    && (command?.op !== 'keyed' || !Array.isArray(command.commands)
      || command.commands.every((child: { op?: unknown } | null) => child?.op !== 'duplicate')));
}

export function deepseekOptions(input: Record<string, unknown>) {
  const { apiKey, model, references = [] } = input;
  if (typeof apiKey !== 'string' || !/^[!-~]{1,256}$/.test(apiKey)
    || (model !== 'deepseek-flash' && model !== 'deepseek-v4-pro')
    || !Array.isArray(references) || references.length > 5
    || (model !== 'deepseek-flash' && references.length > 0)) return null;
  if (!references.every((frame: unknown) => {
    if (!frame || typeof frame !== 'object' || !('image' in frame) || typeof frame.image !== 'string'
      || frame.image.length > 180_000 || !frame.image.startsWith('data:image/jpeg;base64,/9j/')
      || !/^[A-Za-z0-9+/]+={0,2}$/.test(frame.image.slice('data:image/jpeg;base64,'.length))) return false;
    return !('time' in frame) || (typeof frame.time === 'number'
      && Number.isFinite(frame.time) && frame.time >= 0 && frame.time <= 300);
  })) return null;
  return { key: apiKey, model, references: references as ReferenceFrame[] };
}

export function referenceInput(prompt: string, frames: ReferenceFrame[]) {
  return { role: 'user', content: [
    { type: 'input_text', text: prompt },
    ...frames.flatMap(({ image, time }, index) => [
      { type: 'input_text', text: time === undefined ? `Reference image (index ${index})` : `Video frame at ${time.toFixed(2)} s` },
      { type: 'input_image', image_url: image },
    ]),
  ] };
}
