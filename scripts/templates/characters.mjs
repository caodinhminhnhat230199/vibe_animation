import { C, template } from './kit.mjs';

export function cat() {
  const t = template('Cat', 360, 360);
  t.background('#FFFFE3D3');
  t.ellipse(t.board, 180, 312, 210, 24, { fill: '#FFF3C6AE' }, { name: 'Shadow' });
  const hop = t.group(t.board, { name: 'Cat', x: 180, y: 312 });
  const tail = t.group(hop, { name: 'Tail', x: 58, y: -22 });
  t.curve(tail, 'M 0 0 C 44 4 62 -26 44 -58', { stroke: C.ink, thickness: 22 }, { name: 'Tail' });
  const body = t.curve(hop, 'M -72 0 C -84 -62 -52 -122 0 -122 C 52 -122 84 -62 72 0 Z', { fill: C.ink }, { name: 'Body' });
  t.ellipse(hop, 0, -34, 70, 74, { fill: '#FF3B3158' }, { name: 'Belly' });
  for (const x of [-32, 32]) t.ellipse(hop, x, -8, 44, 24, { fill: C.white }, { name: 'Paw' });
  const head = t.group(hop, { name: 'Head', y: -132 });
  const ears = [-1, 1].map((side) => {
    const ear = t.group(head, { name: side < 0 ? 'Left ear' : 'Right ear', x: side * 46, y: -30 });
    t.path(ear, [[-side * 24, 6], [side * 18, -50], [side * 26, 14]], { fill: C.ink, stroke: C.ink, thickness: 10 }, { name: 'Ear' });
    t.path(ear, [[-side * 8, -4], [side * 13, -32], [side * 16, 2]], { fill: C.red }, { name: 'Inner ear' });
    return ear;
  });
  const face = t.ellipse(head, 0, 0, 156, 124, { fill: C.ink }, { name: 'Face' });
  const eyes = [-36, 36].map((x) => {
    const eye = t.group(head, { name: 'Eye', x, y: -4 });
    t.ellipse(eye, 0, 0, 36, 40, { fill: C.yellow }, { name: 'Iris' });
    t.ellipse(eye, 0, 0, 14, 30, { fill: C.ink }, { name: 'Pupil' });
    t.ellipse(eye, 5, -9, 8, 8, { fill: C.white }, { name: 'Glint' });
    return eye;
  });
  const happy = [-36, 36].map((x) => t.curve(head, 'M -15 6 C -10 -12 10 -12 15 6', { stroke: C.yellow, thickness: 7 }, { name: 'Happy eye', x, y: -4, opacity: 0 }));
  t.path(head, [[-7, 20], [7, 20], [0, 28]], { fill: C.red, stroke: C.red, thickness: 4 }, { name: 'Nose' });
  t.curve(head, 'M -14 34 C -10 42 -2 40 0 32 C 2 40 10 42 14 34', { stroke: C.white, thickness: 4 }, { name: 'Mouth' });
  for (const side of [-1, 1]) for (const [y, dy] of [[24, -4], [34, 4]])
    t.path(head, [[side * 48, y], [side * 88, y + dy]], { stroke: '#99FFFFFF', thickness: 3, closed: false }, { name: 'Whisker' });
  const heart = t.curve(t.board, 'M 0 17 C -4 13 -21 3 -21 -8 C -21 -16 -15 -20 -10 -20 C -5 -20 -2 -17 0 -13 C 2 -17 5 -20 10 -20 C 15 -20 21 -16 21 -8 C 21 3 4 13 0 17 Z',
    { fill: C.red }, { name: 'Heart', x: 276, y: 110, opacity: 0 });

  const sm = t.machine('Cat');
  const pet = sm.trigger('pet');
  for (const id of [body, face]) sm.listen(id, 'down', pet);
  sm.layer('Mood', [
    t.clip('Sit', 4, (key) => {
      key(head, 'y', [0, -132], [2, -129, 'inOut'], [4, -132, 'inOut']);
      for (const id of eyes) key(id, 'scaleY', [0, 1], [1.2, 1], [1.28, 0.08, 'in'], [1.4, 1, 'out'], [3.1, 1], [3.18, 0.08, 'in'], [3.3, 1, 'out']);
      key(ears[1], 'rotation', [0, 0], [2.3, 0], [2.4, 12, 'out'], [2.5, 0, 'inOut'], [2.6, 9, 'out'], [2.75, 0, 'inOut']);
    }, 'loop'),
    t.clip('Happy', 1.5, (key) => {
      key(hop, 'scaleY', [0, 1], [0.12, 0.86, 'out'], [0.3, 1.06, 'out'], [0.6, 1, 'in'], [0.68, 0.9, 'out'], [0.9, 1, 'out']);
      key(hop, 'scaleX', [0, 1], [0.12, 1.08, 'out'], [0.3, 0.96, 'out'], [0.6, 1, 'in'], [0.68, 1.06, 'out'], [0.9, 1, 'out']);
      key(hop, 'y', [0, 312], [0.12, 312], [0.36, 268, 'out'], [0.6, 312, 'in']);
      for (const id of eyes) key(id, 'opacity', [0, 0]);
      for (const id of happy) key(id, 'opacity', [0, 1]);
      key(heart, 'opacity', [0, 0], [0.2, 0], [0.3, 1, 'linear'], [1, 1], [1.4, 0, 'in']);
      key(heart, 'y', [0, 130], [0.2, 130], [1.4, 60, 'out']);
      for (const p of ['scaleX', 'scaleY']) key(heart, p, [0, 0.3], [0.2, 0.3], [0.5, 1, 'back']);
    }),
  ], [['Sit', 'Happy', { on: pet, mix: 0.05 }], ['Happy', 'Sit', { after: 1, mix: 0.15 }]], { Happy: 'purr' });
  sm.layer('Tail', [t.clip('Sway', 3, (key) => key(tail, 'rotation', [0, -7], [1.5, 12, 'inOut'], [3, -7, 'inOut']), 'loop')]);
  return t;
}

export function robot() {
  const t = template('Robot', 360, 360);
  t.background('#FFD9F5EA');
  t.ellipse(t.board, 180, 318, 170, 20, { fill: '#FFB4E3CF' }, { name: 'Shadow' });
  const float = t.group(t.board, { name: 'Robot', x: 180, y: 190 });
  const arm = (side) => {
    const g = t.group(float, { name: side < 0 ? 'Left arm' : 'Right arm', x: side * 60, y: 40 });
    t.path(g, [[0, 0], [side * 34, 34]], { stroke: C.indigo, thickness: 18, closed: false }, { name: 'Arm' });
    t.ellipse(g, side * 38, 38, 30, 30, { fill: C.yellow }, { name: 'Hand' });
    return g;
  };
  arm(-1);
  const wave = arm(1);
  const body = t.rect(float, 0, 60, 116, 92, { fill: C.indigo, radius: 30 }, { name: 'Body' });
  t.rect(float, 0, 58, 58, 34, { fill: C.white, radius: 10 }, { name: 'Panel' });
  const lights = [-16, 0, 16].map((x, i) => t.ellipse(float, x, 58, 10, 10, { fill: [C.red, C.yellow, C.green][i] }, { name: 'Light' }));
  const head = t.group(float, { name: 'Head', y: 10 });
  t.path(head, [[0, -86], [0, -112]], { stroke: C.ink, thickness: 7, closed: false }, { name: 'Antenna' });
  const bulb = t.ellipse(head, 0, -120, 22, 22, { fill: C.red }, { name: 'Bulb' });
  const skull = t.rect(head, 0, -44, 164, 96, { fill: C.white, radius: 40 }, { name: 'Head' });
  t.rect(head, 0, -44, 132, 64, { fill: C.ink, radius: 26 }, { name: 'Screen' });
  const eyes = [-30, 30].map((x) => t.rect(head, x, -48, 16, 28, { fill: C.mint, radius: 8 }, { name: 'Eye' }));
  const smile = t.curve(head, 'M -13 -30 C -7 -22 7 -22 13 -30', { stroke: C.mint, thickness: 5 }, { name: 'Smile' });

  const sm = t.machine('Robot');
  const hover = sm.bool('hello');
  for (const id of [body, skull]) {
    sm.listen(id, 'enter', hover, 'setTrue');
    sm.listen(id, 'down', hover, 'setTrue');
    sm.listen(id, 'exit', hover, 'setFalse');
  }
  sm.layer('Arm', [
    t.clip('Rest', 1, (key) => { key(wave, 'rotation', [0, 0]); key(head, 'rotation', [0, 0]); }),
    t.clip('Wave', 0.9, (key) => {
      key(wave, 'rotation', [0, -110], [0.225, -82, 'inOut'], [0.45, -110, 'inOut'], [0.675, -82, 'inOut'], [0.9, -110, 'inOut']);
      key(head, 'rotation', [0, 6]);
      for (const p of ['scaleX', 'scaleY']) key(smile, p, [0, 1.35]);
    }, 'loop'),
  ], [['Rest', 'Wave', { on: [hover, true], mix: 0.22 }], ['Wave', 'Rest', { on: [hover, false], mix: 0.3 }]], { Wave: 'hello' });
  sm.layer('Float', [t.clip('Float', 3, (key) => {
    key(float, 'y', [0, 190], [1.5, 178, 'inOut'], [3, 190, 'inOut']);
    for (const id of eyes) key(id, 'scaleY', [0, 1], [1.9, 1], [1.97, 0.1, 'in'], [2.08, 1, 'out']);
    key(bulb, 'opacity', [0, 1], [0.75, 0.35, 'inOut'], [1.5, 1, 'inOut'], [2.25, 0.35, 'inOut'], [3, 1, 'inOut']);
    lights.forEach((id, i) => key(id, 'opacity', [0, 0.25], [i * 0.5, 0.25], [i * 0.5 + 0.1, 1, 'linear'], [i * 0.5 + 0.8, 0.25, 'linear']));
  }, 'loop')]);
  return t;
}

const SLIME = {
  colors: { o: '#FF1F5B3A', g: '#FF55C96B', l: '#FFA6F0A0', d: '#FF37A052', w: '#FFFFFFFF', k: '#FF14301F' },
  tall: [
    '......oooo......', '....ooggggoo....', '...ogllgggggo...', '..ogllgggggggo..', '..oglggggggggo..', '.ogggwkggwkgggo.',
    '.ogggkkggkkgggo.', '.oggggggggggggo.', '.ogggggkkgggddo.', '.odgggggggggddo.', '..oddddddddddo..', '...oooooooooo...',
  ],
  flat: [
    '................', '................', '................', '.....oooooo.....', '...oogggggoo....', '..ogllggggggoo..',
    '.ogllgggggggggo.', 'oggggwkggwkggggo', 'oggggkkggkkgggdo', 'odggggggkkggggdo', 'oddddddddddddddo', '.oooooooooooooo.',
  ],
};

export function pixelSlime() {
  const t = template('PixelSlime', 320, 320);
  t.background('#FF2A2D55');
  const px = 14;
  for (const [x, y] of [[3, 3], [17, 2], [20, 7], [1, 9], [11, 1]]) t.rect(t.board, x * px + 7, y * px + 7, px / 2, px / 2, { fill: '#FF6E72B8' }, { name: 'Star' });
  t.rect(t.board, 160, 294, 320, 52, { fill: '#FF4B3A5E' }, { name: 'Floor' });
  t.rect(t.board, 160, 275, 320, 14, { fill: '#FF6A9E4F' }, { name: 'Grass' });
  const slime = t.group(t.board, { name: 'Slime', x: 160, y: 268 });
  const frame = (name, rows) => {
    const g = t.group(slime, { name });
    for (const [ch, fill] of Object.entries(SLIME.colors)) {
      const runs = rows.flatMap((row, y) => [...row.matchAll(new RegExp(`${ch}+`, 'g'))].map((m) => [m.index, y, m[0].length]));
      if (runs.length === 0) continue;
      const shape = t.add('Shape', g, { name: `Pixels ${ch}` });
      for (const [x, y, n] of runs) {
        const path = t.add('PointsPath', shape, { closed: true });
        const [left, top] = [(x - 8) * px, (y - 12) * px];
        for (const [vx, vy] of [[left, top], [left + n * px, top], [left + n * px, top + px], [left, top + px]]) t.add('Vertex', path, { x: vx, y: vy });
      }
      t.add('SolidColor', t.add('Fill', shape), { color: fill });
    }
    return g;
  };
  const [tall, flat] = [frame('Frame 1', SLIME.tall), frame('Frame 2', SLIME.flat)];
  t.write(t.clip('Hop', 1, (key) => {
    // Steps, not easing: pixel art moves whole pixels, one drawing at a time.
    const steps = [[0, 0, 0], [0.2, 0, 1], [0.3, 1, 1], [0.4, 3, 1], [0.5, 4, 1], [0.6, 3, 1], [0.7, 1, 1], [0.8, 0, 0], [0.92, 0, 1]];
    key(slime, 'y', ...steps.map(([time, up]) => [time, 268 - up * px, 'hold']));
    key(tall, 'opacity', ...steps.map(([time, , on]) => [time, on, 'hold']));
    key(flat, 'opacity', ...steps.map(([time, , on]) => [time, 1 - on, 'hold']));
  }, 'loop'));
  return t;
}
