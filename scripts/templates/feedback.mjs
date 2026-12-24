import { C, template } from './kit.mjs';

const each = (key, id, ...keys) => ['scaleX', 'scaleY'].forEach((p) => key(id, p, ...keys));

export function success() {
  const t = template('Success', 320, 320);
  const fly = t.confetti(t.board, 160, 132, 16, 128);
  const badge = t.group(t.board, { name: 'Badge', x: 160, y: 132 });
  t.ellipse(badge, 0, 0, 116, 116, { fill: C.mint }, { name: 'Disc' });
  const check = t.path(badge, [[-26, 2], [-8, 20], [28, -18]], { stroke: C.ink, thickness: 12, closed: false }, { name: 'Check' });
  const drawn = t.trim(check);
  const title = t.label(t.board, 160, 242, 'Xong rồi!', 34, C.ink);
  const note = t.label(t.board, 160, 280, 'Giao dịch đã được ghi nhận', 17, '#FF6A6480');
  t.write(t.clip('Success', 1.6, (key) => {
    each(key, badge, [0, 0], [0.4, 1, 'back']);
    key(drawn, 'end', [0, 0], [0.25, 0], [0.55, 1, 'out']);
    fly(key, 0.3, 1.1);
    [title, note].forEach(({ id }, i) => {
      const y = [242, 280][i];
      key(id, 'opacity', [0, 0], [0.4 + i * 0.1, 0], [0.7 + i * 0.1, 1, 'out']);
      key(id, 'y', [0, y + 16], [0.4 + i * 0.1, y + 16], [0.75 + i * 0.1, y, 'out']);
    });
  }));
  return t;
}

export function failure() {
  const t = template('Failure', 320, 320);
  const badge = t.group(t.board, { name: 'Badge', x: 160, y: 132 });
  t.ellipse(badge, 0, 0, 116, 116, { fill: C.red }, { name: 'Disc' });
  const strokes = [[[-20, -20], [20, 20]], [[20, -20], [-20, 20]]].map((p, i) =>
    t.trim(t.path(badge, p, { stroke: C.white, thickness: 12, closed: false }, { name: `Cross ${i + 1}` })));
  const title = t.label(t.board, 160, 242, 'Chưa được rồi', 34, C.ink);
  const note = t.label(t.board, 160, 280, 'Kiểm tra mạng rồi thử lại nhé', 17, '#FF6A6480');
  t.write(t.clip('Failure', 1.2, (key) => {
    each(key, badge, [0, 0], [0.3, 1, 'back']);
    strokes.forEach((id, i) => key(id, 'end', [0, 0], [0.22 + i * 0.1, 0], [0.36 + i * 0.1, 1, 'out']));
    key(badge, 'x', [0, 160], [0.46, 160], [0.52, 148, 'out'], [0.6, 171, 'inOut'], [0.68, 152, 'inOut'], [0.76, 165, 'inOut'], [0.86, 160, 'out']);
    [title, note].forEach(({ id }, i) => key(id, 'opacity', [0, 0], [0.5 + i * 0.1, 0], [0.8 + i * 0.1, 1, 'out']));
  }));
  return t;
}

export function emptyState() {
  const t = template('EmptyState', 320, 300);
  t.ellipse(t.board, 160, 206, 180, 22, { fill: C.sand }, { name: 'Ground' });
  t.path(t.board, [[92, 118], [160, 140], [160, 206], [92, 180]], { fill: '#FFE3A55B' }, { name: 'Box left' });
  t.path(t.board, [[228, 118], [160, 140], [160, 206], [228, 180]], { fill: '#FFC98B45' }, { name: 'Box right' });
  t.path(t.board, [[92, 118], [160, 98], [228, 118], [160, 140]], { fill: '#FF8E5A2B' }, { name: 'Inside' });
  const left = t.group(t.board, { name: 'Left flap', x: 126, y: 129 });
  t.path(left, [[-34, -11], [34, 11], [8, 34], [-62, 10]], { fill: '#FFF0BC78' }, { name: 'Flap' });
  const right = t.group(t.board, { name: 'Right flap', x: 194, y: 129 });
  t.path(right, [[34, -11], [-34, 11], [-8, 34], [62, 10]], { fill: '#FFDCA05A' }, { name: 'Flap' });
  const glass = t.group(t.board, { name: 'Magnifier', x: 160, y: 66 });
  t.path(glass, [[17, 17], [36, 36]], { stroke: C.ink, thickness: 10, closed: false }, { name: 'Handle' });
  t.ellipse(glass, 0, 0, 48, 48, { fill: '#B3DDF1FF', stroke: C.ink, thickness: 7 }, { name: 'Lens' });
  t.label(t.board, 160, 254, 'Chưa có gì ở đây', 24, C.ink);
  t.write(t.clip('Looking', 4, (key) => {
    key(glass, 'x', [0, 160], [1, 208, 'inOut'], [2, 160, 'inOut'], [3, 112, 'inOut'], [4, 160, 'inOut']);
    key(glass, 'y', [0, 72], [0.5, 58, 'inOut'], [1, 66, 'inOut'], [2, 50, 'inOut'], [3, 66, 'inOut'], [3.5, 58, 'inOut'], [4, 72, 'inOut']);
    key(glass, 'rotation', [0, 0], [1, 14, 'inOut'], [2, 0, 'inOut'], [3, -14, 'inOut'], [4, 0, 'inOut']);
    key(left, 'scaleY', [0, 1], [2, 0.9, 'inOut'], [4, 1, 'inOut']);
    key(right, 'scaleY', [0, 0.9], [2, 1, 'inOut'], [4, 0.9, 'inOut']);
  }, 'loop'));
  return t;
}

export function bell() {
  const t = template('NotificationBell', 240, 240);
  const swing = t.group(t.board, { name: 'Bell', x: 120, y: 58 });
  const clapper = t.group(swing, { name: 'Clapper', y: 30 });
  t.ellipse(clapper, 0, 86, 30, 30, { fill: '#FFE39A12' }, { name: 'Ball' });
  const body = t.curve(swing, 'M -58 98 C -44 82 -42 66 -42 44 C -42 14 -24 -2 0 -2 C 24 -2 42 14 42 44 C 42 66 44 82 58 98 Z',
    { fill: C.yellow, stroke: C.yellow, thickness: 10 }, { name: 'Body' });
  t.ellipse(swing, 0, -10, 20, 20, { stroke: C.yellow, thickness: 8 }, { name: 'Loop' });
  t.curve(swing, 'M -26 48 C -26 26 -18 16 -6 13', { stroke: '#99FFFFFF', thickness: 7 }, { name: 'Shine' });
  const badge = t.group(t.board, { name: 'Badge', x: 164, y: 70 });
  t.ellipse(badge, 0, 0, 52, 52, { fill: C.red }, { name: 'Disc' });
  t.label(badge, 0, 0, '3', 30, C.white, { width: 50 });

  const ring = t.clip('Ring', 1.4, (key) => {
    const turns = [[0, 0], [0.12, 20, 'out'], [0.3, -17, 'inOut'], [0.48, 13, 'inOut'], [0.66, -9, 'inOut'], [0.84, 5, 'inOut'], [1.05, 0, 'inOut']];
    key(swing, 'rotation', ...turns);
    key(clapper, 'rotation', ...turns.map(([time, v, e]) => [time === 0 ? 0 : time + 0.05, -v * 0.9, e]));
    each(key, badge, [0, 0], [0.25, 0], [0.6, 1, 'back']);
  });
  const sm = t.machine('Bell');
  const tap = sm.trigger('ring');
  sm.listen(body, 'down', tap);
  sm.layer('Ringing', [ring, t.clip('Again', ring.duration, (key) => {
    for (const s of ring.slots.values()) if (s.id !== badge) key(s.id, s.prop, ...s.keys.map((k, i) => [k.t, k.v, s.keys[i - 1]?.e]));
    each(key, badge, [0, 1], [0.15, 1.25, 'out'], [0.4, 1, 'inOut']);
  })], [['Ring', 'Again', { on: tap }], ['Again', 'Ring', { on: tap, after: 1 }]], { Ring: 'ring', Again: 'ring again' });
  return t;
}

export function giftBox() {
  const t = template('GiftBox', 360, 360, {});
  t.background('#FF2B1D8F');
  const model = t.viewModel('Gift', { points: 500 });
  Object.assign(t.objects[0], { viewModelId: model });
  const rays = t.group(t.board, { name: 'Rays', x: 180, y: 150, opacity: 0 });
  for (let i = 0; i < 10; i++) t.path(rays, [[0, 0], [-26, -230], [26, -230]], { fill: '#24FFC531' }, { name: 'Ray', rotation: i * 36 });
  const fly = t.confetti(t.board, 180, 210, 18, 160, [C.yellow, C.red, C.lilac, C.mint]);
  const prize = t.group(t.board, { name: 'Prize', x: 180, y: 210, scaleX: 0, scaleY: 0 });
  const amount = t.label(prize, 0, 0, '+', 64, C.yellow);
  const count = t.bind(t.add('TextRun', amount.id, { ...amount.style, name: 'points', text: '500' }), 'points', 'text', { decimals: 0, groupSeparator: '.' });
  t.label(prize, 0, 48, 'điểm thưởng', 22, C.white);
  const box = t.group(t.board, { name: 'Box', x: 180, y: 300 });
  const body = t.rect(box, 0, -48, 132, 96, { fill: C.red, radius: 8 }, { name: 'Body' });
  t.rect(box, 0, -48, 26, 96, { fill: C.yellow }, { name: 'Ribbon' });
  const lid = t.group(box, { name: 'Lid', y: -96 });
  t.curve(lid, 'M 0 -26 C -14 -62 -54 -58 -44 -36 C -38 -24 -14 -24 0 -26 C 14 -24 38 -24 44 -36 C 54 -58 14 -62 0 -26 Z', { stroke: C.yellow, thickness: 11 }, { name: 'Bow' });
  t.rect(lid, 0, -13, 152, 30, { fill: '#FFFF7A62', radius: 8 }, { name: 'Top' });
  t.rect(lid, 0, -13, 26, 30, { fill: C.yellow }, { name: 'Ribbon' });
  const hint = t.label(t.board, 180, 332, 'Chạm để mở quà', 18, C.lilac);

  const wait = t.clip('Waiting', 2.4, (key) => {
    key(box, 'rotation', [0, 0], [1.5, 0], [1.6, -5, 'out'], [1.72, 5, 'inOut'], [1.84, -4, 'inOut'], [1.96, 3, 'inOut'], [2.1, 0, 'out']);
    key(box, 'scaleY', [0, 1], [1.4, 1], [1.52, 0.94, 'out'], [1.7, 1.03, 'out'], [2.1, 1, 'inOut']);
  }, 'loop');
  const open = t.clip('Open', 2.2, (key) => {
    key(hint.id, 'opacity', [0, 1], [0.1, 0, 'out']);
    key(box, 'scaleY', [0, 1], [0.16, 0.84, 'out'], [0.34, 1.06, 'out'], [0.55, 1, 'inOut']);
    key(lid, 'y', [0, -96], [0.16, -96], [0.55, -330, 'out'], [1.1, -300, 'in']);
    key(lid, 'x', [0, 0], [0.16, 0], [1.1, 96, 'out']);
    key(lid, 'rotation', [0, 0], [0.16, 0], [1.1, 150, 'out']);
    key(lid, 'opacity', [0, 1], [0.6, 1], [1, 0, 'in']);
    key(prize, 'y', [0, 210], [0.24, 210], [0.7, 128, 'back']);
    each(key, prize, [0, 0], [0.24, 0], [0.7, 1, 'back']);
    key(count, 'progress', [0, 0], [0.3, 0], [1.4, 1, 'out']);
    key(rays, 'opacity', [0, 0], [0.25, 0], [0.7, 1, 'out']);
    key(rays, 'rotation', [0, 0], [2.2, 44, 'linear']);
    fly(key, 0.24, 1.3);
  });
  const sm = t.machine('Gift');
  const tap = sm.trigger('open');
  sm.listen(body, 'down', tap);
  sm.layer('Box', [wait, open], [['Waiting', 'Open', { on: tap }], ['Open', 'Waiting', { on: tap, after: 1, mix: 0.2 }]], { Open: 'opened' });
  return t;
}

export function levelBadge() {
  const t = template('LevelBadge', 320, 320);
  t.background(C.lilac);
  const rays = t.group(t.board, { name: 'Rays', x: 160, y: 142 });
  for (let i = 0; i < 12; i++) t.path(rays, [[0, 0], [-19, -260], [19, -260]], { fill: '#3DFFFFFF' }, { name: 'Ray', rotation: i * 30 });
  const badge = t.group(t.board, { name: 'Badge', x: 160, y: 142 });
  for (const [x, turn] of [[-34, 14], [34, -14]])
    t.path(badge, [[-20, 0], [20, 0], [20, 78], [0, 62], [-20, 78]], { fill: C.red }, { name: 'Ribbon', x, y: 34, rotation: turn });
  const medal = t.add('Shape', badge, { name: 'Medal' });
  t.add('Star', medal, { width: 164, height: 164, points: 14, innerRadius: 0.86, cornerRadius: 6 });
  t.add('SolidColor', t.add('Fill', medal), { color: C.yellow });
  t.ellipse(badge, 0, 0, 112, 112, { fill: C.indigo }, { name: 'Face' });
  t.label(badge, 0, -24, 'CẤP', 18, C.yellow, { width: 100 });
  t.label(badge, 0, 12, '5', 60, C.white, { width: 100 });
  const title = t.label(t.board, 160, 276, 'Lên cấp rồi!', 30, C.ink);
  const sm = t.machine('Badge');
  sm.layer('Entrance', [t.clip('Pop', 1.1, (key) => {
    each(key, badge, [0, 0], [0.5, 1, 'back']);
    key(badge, 'rotation', [0, -40], [0.6, 0, 'back']);
    key(title.id, 'opacity', [0, 0], [0.45, 0], [0.8, 1, 'out']);
    key(title.id, 'y', [0, 292], [0.45, 292], [0.9, 276, 'out']);
  })]);
  sm.layer('Light', [t.clip('Rays', 12, (key) => key(rays, 'rotation', [0, 0], [12, 360, 'linear']), 'loop')]);
  return t;
}

export function countdown() {
  const t = template('Countdown', 320, 320);
  t.background(C.indigo);
  const ring = t.ellipse(t.board, 160, 160, 220, 220, { stroke: C.yellow, thickness: 12 }, { name: 'Ring' });
  const left = t.trim(ring);
  const words = ['3', '2', '1', 'Đi!'].map((word) => t.label(t.board, 160, 160, word, word.length > 1 ? 92 : 140, C.white, { opacity: 0 }));
  t.write(t.clip('Countdown', 4, (key) => {
    words.forEach(({ id }, i) => {
      const last = i === words.length - 1;
      each(key, id, [0, 0.3], [i, 0.3], [i + 0.3, 1, 'back'], ...(last ? [] : [[i + 0.8, 1], [i + 1, 1.5, 'in']]));
      key(id, 'opacity', [0, 0], [i, 0], [i + 0.12, 1, 'linear'], ...(last ? [] : [[i + 0.8, 1], [i + 0.98, 0, 'linear']]));
    });
    const sweep = [[0, 1]];
    for (let i = 0; i < 3; i++) sweep.push([i + 0.94, 0, 'linear'], [i + 1, 1, 'out']);
    key(left, 'end', ...sweep);
    each(key, ring, [0, 1], [3, 1], [3.3, 1.12, 'out'], [3.6, 1, 'inOut']);
  }));
  return t;
}
