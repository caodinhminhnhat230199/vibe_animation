import { C, template } from './kit.mjs';

export function spinner() {
  const t = template('Spinner', 200, 200);
  t.ellipse(t.board, 100, 100, 108, 108, { stroke: C.grey, thickness: 14 }, { name: 'Track' });
  const arc = t.ellipse(t.board, 100, 100, 108, 108, { stroke: C.indigo, thickness: 14 }, { name: 'Arc' });
  const part = t.trim(arc, { end: 0.12 });
  t.write(t.clip('Spin', 1.6, (key) => {
    key(arc, 'rotation', [0, 0], [1.6, 720, 'linear']);
    key(part, 'end', [0, 0.12], [0.8, 0.72, 'inOut'], [1.6, 0.12, 'inOut']);
  }, 'loop'));
  return t;
}

export function bouncingDots() {
  const t = template('BouncingDots', 280, 180);
  const colors = [C.red, C.yellow, C.mint, C.indigo];
  const dots = colors.map((fill, i) => {
    const x = 65 + i * 50;
    const shadow = t.ellipse(t.board, x, 138, 28, 7, { fill: '#221B1433' }, { name: `Shadow ${i + 1}` });
    const pivot = t.group(t.board, { name: `Dot ${i + 1}`, x, y: 134 });
    t.ellipse(pivot, 0, -15, 30, 30, { fill }, { name: 'Ball' });
    return { shadow, pivot };
  });
  t.write(t.clip('Bounce', 1.2, (key) => dots.forEach(({ shadow, pivot }, i) => {
    const s = i * 0.12;
    key(pivot, 'y', [0, 134], [s, 134], [s + 0.3, 70, 'out'], [s + 0.6, 134, 'in']);
    key(pivot, 'scaleX', [0, 1], [s, 1.18], [s + 0.08, 0.92, 'out'], [s + 0.3, 1, 'out'], [s + 0.6, 1], [s + 0.66, 1.18, 'out'], [s + 0.8, 1, 'out']);
    key(pivot, 'scaleY', [0, 1], [s, 0.8], [s + 0.08, 1.1, 'out'], [s + 0.3, 1, 'out'], [s + 0.6, 1], [s + 0.66, 0.8, 'out'], [s + 0.8, 1, 'out']);
    for (const p of ['scaleX', 'scaleY']) key(shadow, p, [0, 1], [s, 1], [s + 0.3, 0.55, 'out'], [s + 0.6, 1, 'in']);
  }), 'loop'));
  return t;
}

export function skeleton() {
  const t = template('Skeleton', 320, 220);
  const blocks = t.group(t.board, { name: 'Blocks' });
  const bar = (name, x, y, w, h, radius) => t.rect(blocks, x + w / 2, y + h / 2, w, h, { fill: C.grey, radius }, { name });
  bar('Avatar', 24, 24, 56, 56, 28);
  bar('Name', 96, 30, 140, 16, 8);
  bar('Detail', 96, 58, 88, 14, 7);
  bar('Line 1', 24, 108, 272, 16, 8);
  bar('Line 2', 24, 138, 272, 16, 8);
  bar('Line 3', 24, 168, 176, 16, 8);
  // The light is the same blocks, brighter, seen through a moving band.
  const band = t.path(t.board, [[-46, -20], [26, -20], [-18, 240], [-90, 240]], {}, { name: 'Light band', x: -60 });
  const light = t.group(t.board, { name: 'Light' });
  t.add('ClipPath', light, { sourceId: band });
  for (const [x, y, w, h, radius] of [[24, 24, 56, 56, 28], [96, 30, 140, 16, 8], [96, 58, 88, 14, 7], [24, 108, 272, 16, 8], [24, 138, 272, 16, 8], [24, 168, 176, 16, 8]])
    t.rect(light, x + w / 2, y + h / 2, w, h, { fill: '#FFF4F2F9', radius }, { name: 'Lit block' });
  t.write(t.clip('Shimmer', 1.5, (key) => key(band, 'x', [0, -60], [1.1, 420, 'inOut'], [1.5, 420]), 'loop'));
  return t;
}

export function progressCount() {
  const t = template('ProgressCount', 320, 200);
  const model = t.viewModel('Goal', { percent: 72 });
  Object.assign(t.objects[0], { viewModelId: model });
  t.label(t.board, 160, 44, 'Mục tiêu tiết kiệm', 18, C.ink);
  const number = t.label(t.board, 160, 92, '72', 56, C.indigo);
  const count = [t.bind(number.run, 'percent', 'text', { decimals: 0, progress: 1 })];
  t.add('TextRun', number.id, { ...number.style, text: '%' });
  t.rect(t.board, 160, 150, 256, 24, { fill: C.grey, radius: 12 }, { name: 'Track' });
  const mask = t.rect(t.board, 160, 150, 256, 24, { radius: 12 }, { name: 'Track outline' });
  const fill = t.group(t.board, { name: 'Fill' });
  t.add('ClipPath', fill, { sourceId: mask });
  // 1% of the track wide, drawn from its left edge; the view model scales it.
  const bar = t.path(fill, [[0, 0], [2.56, 0], [2.56, 24], [0, 24]], { fill: C.mint }, { name: 'Bar', x: 32, y: 138, scaleX: 72 });
  count.push(t.bind(bar, 'percent', 'scaleX'));
  t.write(t.clip('Count', 1.6, (key) => {
    for (const id of count) key(id, 'progress', [0, 0], [1.4, 1, 'out']);
    for (const p of ['scaleX', 'scaleY']) key(number.id, p, [0, 1], [1.3, 1], [1.4, 1.08, 'out'], [1.6, 1, 'out']);
  }));
  return t;
}
