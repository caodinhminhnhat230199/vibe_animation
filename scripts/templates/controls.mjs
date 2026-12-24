import { C, template } from './kit.mjs';

const HEART = 'M 0 34 C -8 27 -42 6 -42 -16 C -42 -32 -30 -40 -20 -40 C -11 -40 -4 -35 0 -27 C 4 -35 11 -40 20 -40 C 30 -40 42 -32 42 -16 C 42 6 8 27 0 34 Z';

export function payButton() {
  const t = template('PayButton', 320, 160);
  const button = t.group(t.board, { name: 'Button', x: 160, y: 80 });
  const body = t.rect(button, 0, 0, 240, 64, { fill: C.indigo, radius: 32 }, { name: 'Body' });
  const box = t.child(body, 'Rect');
  const text = t.label(button, 0, 0, 'Thanh toán', 22, C.white, { width: 220 });
  const spinner = t.ellipse(button, 0, 0, 30, 30, { stroke: C.white, thickness: 4 }, { name: 'Spinner', opacity: 0 });
  t.trim(spinner, { end: 0.7 });
  const check = t.path(button, [[-13, 1], [-4, 10], [14, -9]], { stroke: C.ink, thickness: 6, closed: false }, { name: 'Check' });
  const drawn = t.trim(check, { end: 0 });

  const idle = t.clip('Idle', 1, (key) => key(box, 'width', [0, 240]));
  const paying = t.clip('Paying', 1.6, (key) => {
    key(text.id, 'opacity', [0, 1], [0.12, 0, 'out']);
    key(box, 'width', [0, 240], [0.35, 64, 'inOut']);
    key(spinner, 'opacity', [0, 0], [0.3, 0], [0.42, 1, 'linear']);
    key(spinner, 'rotation', [0, 0], [1.6, 760, 'linear']);
  });
  const paid = t.clip('Paid', 0.6, (key) => {
    key(text.id, 'opacity', [0, 0]);
    key(box, 'width', [0, 64], [0.35, 96, 'back']);
    key(t.color(body), 'color', [0, C.indigo], [0.2, C.mint, 'out']);
    key(drawn, 'end', [0, 0], [0.12, 0], [0.4, 1, 'out']);
  });
  const sm = t.machine('Button');
  const tap = sm.trigger('tap');
  sm.listen(body, 'up', tap);
  sm.layer('Payment', [idle, paying, paid], [
    ['Idle', 'Paying', { on: tap }], ['Paying', 'Paid', { after: 1 }], ['Paid', 'Idle', { on: tap, mix: 0.25 }],
  ], { Paying: 'pay', Paid: 'paid' });
  t.pressable(sm, button, body);
  return t;
}

export function likeButton() {
  const t = template('LikeButton', 240, 240);
  const heart = t.group(t.board, { name: 'Heart', x: 120, y: 122 });
  const ring = t.ellipse(t.board, 120, 120, 90, 90, { stroke: C.red, thickness: 6 }, { name: 'Ring', opacity: 0 });
  const dots = Array.from({ length: 8 }, (_, i) =>
    t.ellipse(t.board, 120, 120, 11, 11, { fill: [C.yellow, C.mint, C.lilac, C.red][i % 4] }, { name: `Spark ${i + 1}`, opacity: 0 }));
  const outline = t.curve(heart, HEART, { fill: C.white, stroke: C.ink, thickness: 6 }, { name: 'Outline' });
  const fill = t.curve(heart, HEART, { fill: C.red, stroke: C.red, thickness: 6 }, { name: 'Fill', opacity: 0 });

  const on = t.clip('Like', 0.7, (key) => {
    for (const prop of ['scaleX', 'scaleY']) key(heart, prop, [0, 1], [0.1, 0.7, 'out'], [0.3, 1.18, 'out'], [0.5, 1, 'inOut']);
    key(fill, 'opacity', [0, 0], [0.1, 0], [0.14, 1, 'linear']);
    for (const prop of ['scaleX', 'scaleY']) key(ring, prop, [0, 0.5], [0.12, 0.5], [0.5, 1.7, 'out']);
    key(ring, 'opacity', [0, 0], [0.12, 0.9], [0.5, 0, 'out']);
    dots.forEach((id, i) => {
      const a = ((i + 0.5) / 8) * Math.PI * 2;
      key(id, 'x', [0, 120], [0.14, 120 + Math.cos(a) * 36], [0.6, 120 + Math.cos(a) * 92, 'out']);
      key(id, 'y', [0, 120], [0.14, 120 + Math.sin(a) * 36], [0.6, 120 + Math.sin(a) * 92, 'out']);
      key(id, 'opacity', [0, 0], [0.14, 1], [0.4, 1], [0.65, 0, 'in']);
    });
  });
  const off = t.clip('Unlike', 0.25, (key) => {
    for (const prop of ['scaleX', 'scaleY']) key(heart, prop, [0, 1], [0.1, 0.86, 'out'], [0.25, 1, 'out']);
    key(fill, 'opacity', [0, 1], [0.12, 0, 'out']);
  });
  const sm = t.machine('Like');
  const liked = sm.bool('liked');
  sm.listen(outline, 'down', liked, 'toggle');
  sm.layer('Heart', [t.clip('Rest', 1, () => {}), on, off], [
    ['Rest', 'Like', { on: [liked, true] }], ['Like', 'Unlike', { on: [liked, false], mix: 0.05 }], ['Unlike', 'Like', { on: [liked, true], mix: 0.05 }],
  ], { Like: 'liked', Unlike: 'unliked' });
  return t;
}

export function dayNight() {
  const t = template('DayNight', 280, 180);
  const track = t.rect(t.board, 140, 90, 176, 88, { fill: '#FF8FD3FF', radius: 44 }, { name: 'Sky' });
  const cloud = t.group(t.board, { name: 'Cloud', x: 178, y: 98 });
  for (const [x, y, s] of [[-14, 6, 24], [2, -2, 32], [18, 6, 24]]) t.ellipse(cloud, x, y, s, s, { fill: C.white }, { name: 'Puff' });
  t.rect(cloud, 2, 12, 52, 14, { fill: C.white, radius: 7 }, { name: 'Base' });
  const stars = [[92, 72, 9], [116, 104, 6], [128, 68, 6]].map(([x, y, s], i) =>
    t.path(t.board, [[0, -s], [s * 0.28, -s * 0.28], [s, 0], [s * 0.28, s * 0.28], [0, s], [-s * 0.28, s * 0.28], [-s, 0], [-s * 0.28, -s * 0.28]],
      { fill: C.yellow }, { name: `Star ${i + 1}`, x, y, scaleX: 0, scaleY: 0 }));
  const knob = t.group(t.board, { name: 'Knob', x: 96, y: 90 });
  const face = t.ellipse(knob, 0, 0, 70, 70, { fill: C.yellow }, { name: 'Sun and moon' });
  const craters = t.group(knob, { name: 'Craters', opacity: 0 });
  for (const [x, y, s] of [[-12, -10, 16], [12, 6, 20], [-8, 16, 10]]) t.ellipse(craters, x, y, s, s, { fill: '#FFC9C6DC' }, { name: 'Crater' });

  const sides = { Night: 1, Day: 0 };
  const clips = Object.entries(sides).map(([name, night]) => t.clip(name, 0.5, (key) => {
    const go = (a, b, ...rest) => (night ? [a, b, ...rest] : [b, a, ...rest]);
    const move = (id, prop, day, dark, from, to, ease) => {
      const [a, z] = go(day, dark);
      key(id, prop, [0, a], [from, a], [to, z, ease]);
    };
    move(knob, 'x', 96, 184, 0, 0.4, 'inOut');
    move(knob, 'rotation', 0, 180, 0, 0.4, 'inOut');
    move(t.color(track), 'color', '#FF8FD3FF', '#FF241B5C', 0.05, 0.4, 'inOut');
    move(t.color(face), 'color', C.yellow, '#FFF1EFFA', 0.1, 0.35, 'linear');
    move(craters, 'opacity', 0, 1, 0.12, 0.35, 'linear');
    move(cloud, 'x', 178, 214, 0, 0.35, 'inOut');
    move(cloud, 'opacity', 1, 0, 0, 0.22, 'linear');
    stars.forEach((id, i) => ['scaleX', 'scaleY'].forEach((p) => move(id, p, 0, 1, 0.12 + i * 0.06, 0.34 + i * 0.06, night ? 'back' : 'in')));
  }));
  const sm = t.machine('Switch');
  const night = sm.bool('night');
  for (const id of [track, face]) sm.listen(id, 'down', night, 'toggle');
  sm.layer('Sky', [t.clip('Start', 1, () => {}), ...clips], [
    ['Start', 'Night', { on: [night, true] }], ['Night', 'Day', { on: [night, false], mix: 0.08 }], ['Day', 'Night', { on: [night, true], mix: 0.08 }],
  ], { Night: 'night', Day: 'day' });
  return t;
}

export function download() {
  const t = template('Download', 240, 240);
  const button = t.group(t.board, { name: 'Button', x: 120, y: 120 });
  const disc = t.ellipse(button, 0, 0, 136, 136, { fill: C.sand }, { name: 'Disc' });
  const ring = t.ellipse(button, 0, 0, 136, 136, { stroke: C.indigo, thickness: 9 }, { name: 'Progress' });
  const progress = t.trim(ring, { end: 0 });
  const tray = t.path(button, [[-30, 16], [-30, 32], [30, 32], [30, 16]], { stroke: C.ink, thickness: 8, closed: false }, { name: 'Tray' });
  const arrow = t.group(button, { name: 'Arrow' });
  t.path(arrow, [[0, -36], [0, 12]], { stroke: C.ink, thickness: 8, closed: false }, { name: 'Shaft' });
  t.path(arrow, [[-18, -5], [0, 13], [18, -5]], { stroke: C.ink, thickness: 8, closed: false }, { name: 'Head' });
  const check = t.path(button, [[-26, 2], [-8, 20], [28, -18]], { stroke: C.white, thickness: 11, closed: false }, { name: 'Check' });
  const drawn = t.trim(check, { end: 0 });

  const loading = t.clip('Loading', 2.2, (key) => {
    key(arrow, 'y', [0, 0], [0.18, -8, 'out'], [0.5, 0, 'in'], [0.8, -8, 'out'], [1.1, 0, 'in'], [1.4, -8, 'out'], [1.7, 0, 'in']);
    key(progress, 'end', [0, 0], [0.2, 0], [0.8, 0.35, 'inOut'], [1.3, 0.55, 'inOut'], [2.1, 1, 'inOut']);
  });
  const done = t.clip('Done', 0.7, (key) => {
    key(progress, 'end', [0, 1]);
    key(t.color(ring, 'Stroke'), 'color', [0, C.indigo], [0.25, C.green, 'out']);
    key(t.color(disc), 'color', [0, C.sand], [0.25, C.green, 'out']);
    for (const id of [arrow, tray]) key(id, 'opacity', [0, 1], [0.12, 0, 'out']);
    key(drawn, 'end', [0, 0], [0.15, 0], [0.45, 1, 'out']);
  });
  const sm = t.machine('Download');
  const tap = sm.trigger('tap');
  sm.listen(disc, 'up', tap);
  sm.layer('Progress', [t.clip('Ready', 1, () => {}), loading, done], [
    ['Ready', 'Loading', { on: tap }], ['Loading', 'Done', { after: 1 }], ['Done', 'Ready', { on: tap, mix: 0.2 }],
  ], { Loading: 'download', Done: 'done' });
  t.pressable(sm, button, disc);
  return t;
}
