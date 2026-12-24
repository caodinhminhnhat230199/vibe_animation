// The artwork of the year recap: three pages, the page wipes, the progress bar and the button.
export const C = {
  ink: '#FF1B1433', white: '#FFFFFFFF', red: '#FFFF5436', yellow: '#FFFFC531',
  indigo: '#FF3A2BD6', mint: '#FF7CE0B5', lilac: '#FFCDBBFF', coffee: '#FF5A2D1A', none: '#00FFFFFF',
};
const W = 360, H = 640;

export function buildScene(b, fontBytes) {
  const { add, group, rect, ellipse, path, clip } = b;
  // Sample values; the app sets its user's own (see examples/web-gallery/src/recap.ts for the mapping).
  const viewModelId = b.viewModel('Recap', {
    name: 'Minh', year: 2026, transactions: 1284, spentMillion: 41.6, savedMillion: 18.3, busiestDay: '11 tháng 11',
    savingRank: 5, topCategory: ['cà phê', 'di chuyển', 'mua sắm'],
    coffeeMillion: 14.2, rideMillion: 8.6, shoppingMillion: 5.1, coffeeSize: 1.2, rideSize: 0.93, shoppingSize: 0.72,
    cups: 312, stackMeters: 37, stackFloors: 12, liters: 78, bottles: 4, coffeeDay: 'thứ Hai', nightPercent: 68,
  });
  const art = add('Artboard', 0, { name: 'YearRecap', width: W, height: H, viewModelId });
  const font = add('FontAsset', 0, { name: 'Roboto', bytes: fontBytes });
  const text = b.text(font);
  const title = (p, str, color, y = 92) => text(p, 184, y, 320, str, 36, color, { align: 'left', bold: true });

  rect(art, W / 2, H / 2, W, H, { fill: C.red });

  // --- Page 1: the year's receipt ---
  const p1 = group(art, { name: 'Page 1' });
  const p1Title = title(p1, ['Năm ', { bind: 'year' }, '\ncủa ', { bind: 'name' }], C.white);
  const paperClip = group(p1, { name: 'Paper slot' });
  const mouth = rect(paperClip, W / 2, 504, W, 600);
  const paperMask = group(paperClip);
  clip(paperMask, mouth);
  const paper = group(paperMask, { name: 'Receipt', x: 180, y: -134 });
  const zig = Array.from({ length: 17 }, (_, i) => [126 - (i * 252) / 16, i % 2 ? 330 : 320]);
  path(paper, [[-126, 0], [126, 0], ...zig], { fill: C.white });
  text(paper, 0, 40, 216, 'Hoá đơn cả năm', 20, C.ink, { align: 'left', bold: true });
  const million = (prop, props) => [{ bind: prop, decimals: 1, decimalSeparator: ',', ...props }, ' triệu'];
  const counter = [];
  text(paper, 0, 92, 216, [{ bind: 'transactions', groupSeparator: '.', progress: 0 }], 52, C.ink, { align: 'left', bold: true, counts: counter });
  text(paper, 0, 134, 216, 'giao dịch', 16, C.ink, { align: 'left' });
  const lines = [['Đã chi', million('spentMillion')], ['Đã tiết kiệm', million('savedMillion')], ['Ngày bận nhất', [{ bind: 'busiestDay' }]]].map(([l, r], i) => {
    const g = group(paper, { y: 176 + i * 28 });
    text(g, 0, 0, 216, l, 16, C.ink, { align: 'left' });
    text(g, 0, 0, 216, r, 16, C.ink, { align: 'right', bold: true });
    return g;
  });
  [3, 6, 3, 9, 3, 3, 6, 3, 9, 6, 3, 3, 9, 3, 6, 3, 3, 6].reduce((x, w) => {
    rect(paper, x + w / 2, 282, w, 40, { fill: C.ink });
    return x + w + 7.6;
  }, -108);
  const stamp = group(paper, { name: 'Stamp', x: 66, y: 308, rotation: -14, opacity: 0, scaleX: 2.4, scaleY: 2.4 });
  ellipse(stamp, 0, 0, 116, 116, { fill: C.mint, stroke: C.ink, thickness: 4 });
  text(stamp, 0, -10, 110, ['Top ', { bind: 'savingRank' }, '%'], 26, C.ink, { bold: true });
  text(stamp, 0, 18, 110, 'tiết kiệm giỏi', 14, C.ink);
  const printer = group(p1, { name: 'Printer', x: 180, y: 204 });
  rect(printer, 0, -8, 312, 76, { fill: C.ink, radius: 20 });
  rect(printer, 0, 10, 268, 10, { fill: C.none, stroke: '#FF4A3F73', radius: 5, thickness: 3 });
  const led = ellipse(printer, 132, -26, 12, 12, { fill: C.mint });

  const wipe = (color) => ellipse(art, 180, 588, 100, 100, { fill: color }, { scaleX: 0, scaleY: 0 });

  // --- Page 2: where the money went ---
  const wipe2 = wipe(C.yellow);
  const p2 = group(art, { name: 'Page 2', opacity: 0 });
  const ask = title(p2, 'Bạn chi nhiều\nnhất vào đâu?', C.ink);
  const hintAsk = text(p2, 180, 592, 320, 'Chạm một món để đoán', 18, C.ink);
  // `sizes` grow each bubble from the neutral 1 it has while guessing to its share of the money.
  const token = (x, y, color, label, prop, art2) => {
    const pop = group(p2, { name: 'Choice', x, y, scaleX: 0, scaleY: 0 });
    const g = group(pop);
    const sizes = ['scaleX', 'scaleY'].map((s) => b.bind(g, `${prop}Size`, s, { fromValue: 1, progress: 0 }));
    ellipse(g, 0, 0, 150, 150, { fill: color });
    art2(group(g, { y: -26 }));
    const ink = color === C.red ? C.ink : C.white;
    text(g, 0, 26, 140, label, 17, ink, { bold: true });
    const amt = text(g, 0, 48, 120, million(`${prop}Million`), 16, ink, { opacity: 0 });
    return { g: pop, sizes, amt };
  };
  const coffee = token(104, 262, C.coffee, 'Cà phê', 'coffee', (g) => {
    path(g, [[-22, -28], [22, -28], [16, 28], [-16, 28]], { fill: '#FFB97845' });
    path(g, [[-18, 10], [18, 10], [16, 28], [-16, 28]], { fill: '#FFFFF1D6' });
    path(g, [[-22, -28], [22, -28], [16, 28], [-16, 28]], { stroke: C.white, thickness: 4 });
    path(g, [[4, -16], [14, -44]], { stroke: C.red, thickness: 5, closed: false });
  });
  const ride = token(262, 370, C.indigo, 'Di chuyển', 'ride', (g) => {
    path(g, [[-22, -4], [-13, -24], [13, -24], [22, -4]], { fill: C.lilac, stroke: C.white, thickness: 5 });
    rect(g, 0, 6, 72, 22, { fill: C.white, radius: 9 });
    for (const x of [-20, 20]) ellipse(g, x, 18, 18, 18, { fill: C.ink, stroke: C.white, thickness: 3 });
  });
  const bag = token(104, 466, C.red, 'Mua sắm', 'shopping', (g) => {
    path(g, [[-10, -12], [-10, -26], [10, -26], [10, -12]], { stroke: C.white, thickness: 5, closed: false });
    path(g, [[-24, -14], [24, -14], [28, 26], [-28, 26]], { fill: C.white });
  });
  const right = title(p2, ['Chuẩn luôn,\nlà ', { bind: 'topCategory' }, '!'], C.ink);
  const wrong = title(p2, ['Chưa đúng,\nlà ', { bind: 'topCategory' }, ' cơ!'], C.ink);
  for (const g of [right, wrong]) b.objects[g - 1].opacity = 0;

  const cupTitle = group(p2, { name: 'Cup title', opacity: 0 });
  const cups = [];
  text(cupTitle, 184, 84, 320, [{ bind: 'cups', groupSeparator: '.', progress: 0, size: 64 }, { text: ' cốc cà phê', size: 24, thin: true }], 64, C.ink,
    { align: 'left', bold: true, counts: cups });
  const facts = [
    'Chạm vào cốc để uống',
    ['Xếp chồng lên nhau cao ', { bind: 'stackMeters' }, ' mét,\nbằng toà nhà ', { bind: 'stackFloors' }, ' tầng.'],
    ['Tổng cộng ', { bind: 'liters' }, ' lít,\nkhoảng ', { bind: 'bottles' }, ' bình nước lớn.'],
    ['Uống nhiều nhất vào ', { bind: 'coffeeDay' }, '.\nKhông ai bất ngờ.'],
  ].map((t) => text(p2, 184, 156, 320, t, 18, C.ink, { align: 'left', opacity: 0 }));
  const cup = group(p2, { name: 'Cup', x: 180, y: 860 });
  const straw = path(cup, [[20, 100], [78, -186]], { stroke: C.red, thickness: 12, closed: false });
  const glass = [[-92, -130], [92, -130], [68, 130], [-68, 130]];
  path(cup, glass, { fill: '#66FFFFFF' });
  const inside = group(cup);
  clip(inside, path(cup, glass));
  const liquid = group(inside, { name: 'Coffee', y: 0 });
  rect(liquid, 0, 60, 260, 320, { fill: C.coffee });
  const surface = ellipse(liquid, 0, -100, 240, 18, { fill: '#FF8A4F2D' });
  const ice = [[-34, -84, 12], [28, -72, -18], [-4, -44, 30]].map(([x, y, rotation]) =>
    rect(liquid, x, y, 44, 44, { fill: '#59FFFFFF', stroke: '#99FFFFFF', thickness: 3, radius: 8 }, { rotation }));
  rect(inside, 0, 112, 240, 44, { fill: '#FFFFF1D6' });
  path(cup, glass, { stroke: C.ink, thickness: 7 });

  // --- Page 3: who you are ---
  const wipe3 = wipe(C.indigo);
  const p3 = group(art, { name: 'Page 3', opacity: 0 });
  const pick = title(p3, 'Rút một lá\nxem bạn là ai', C.white);
  const cards = [70, 180, 290].map((x, i) => {
    const g = group(p3, { x, y: 780, rotation: (i - 1) * 9 });
    rect(g, 0, 0, 128, 190, { fill: [C.red, C.yellow, C.mint][i], stroke: C.white, thickness: 6, radius: 16 });
    text(g, 0, 0, 120, '?', 76, C.ink, { bold: true });
    return g;
  });
  const hintPick = text(p3, 180, 592, 320, 'Chạm một lá để lật', 18, C.white);
  const drawOwl = (parent, y) => {
    const owl = group(parent, { name: 'Owl', y });
    const fur = '#FF7A5CF0';
    path(owl, [[-52, -30], [-56, -84], [-16, -58], [16, -58], [56, -84], [52, -30]], { fill: fur });
    ellipse(owl, 0, 10, 124, 150, { fill: fur });
    ellipse(owl, 0, 40, 76, 82, { fill: C.lilac });
    const wings = [-1, 1].map((s) => {
      const g = group(owl, { x: s * 54, y: -14, rotation: s * -8 });
      ellipse(g, s * 4, 36, 34, 88, { fill: '#FF5A40C4' });
      return g;
    });
    const lids = [], pupils = [];
    for (const x of [-26, 26]) {
      const eye = group(owl, { x, y: -24 });
      const ball = ellipse(eye, 0, 0, 46, 46, { fill: C.yellow });
      pupils.push(ellipse(eye, 0, 0, 20, 20, { fill: C.ink }));
      const lidClip = group(eye);
      clip(lidClip, ball);
      lids.push(rect(lidClip, 0, 0, 52, 52, { fill: '#FF5A40C4' }));
    }
    path(owl, [[-8, -8], [8, -8], [0, 8]], { fill: C.red });
    return { owl, wings, lids, pupils };
  };
  const front = group(p3, { name: 'Card front', x: 180, y: 330, scaleX: 0.001, opacity: 0 });
  rect(front, 0, 0, 280, 392, { fill: C.white, radius: 24 });
  const night = group(front);
  const pane = rect(night, 0, -58, 256, 252, { fill: C.ink, radius: 16 });
  const sky = group(front);
  clip(sky, pane);
  const moon = ellipse(sky, 72, 110, 58, 58, { fill: C.yellow });
  const stars = [[-96, -150], [-58, -116], [2, -160], [40, -128], [104, -92], [-104, -66], [100, -20]].map(([x, y], i) => {
    const s = add('Shape', sky, { x, y, scaleX: 0, scaleY: 0 });
    add('Star', s, { width: 12 + (i % 3) * 4, height: 12 + (i % 3) * 4, points: 4, innerRadius: 0.35 });
    add('SolidColor', add('Fill', s), { color: C.white });
    return s;
  });
  const { owl, wings, lids, pupils } = drawOwl(sky, -28);
  rect(sky, 0, 60, 256, 12, { fill: C.coffee });
  text(front, 0, 102, 248, 'Cú đêm', 34, C.ink, { bold: true });
  text(front, 0, 150, 248, [{ bind: 'nightPercent' }, '% giao dịch của bạn\ndiễn ra sau 22 giờ'], 17, C.ink);
  const hintOwl = text(p3, 180, 592, 320, 'Chạm để đánh thức cú', 18, C.white, { opacity: 0 });
  const meet = title(p3, 'Lá của bạn đây', C.white, 72);
  const hoot = title(p3, 'Ngủ đi, mai\nmua tiếp!', C.white, 78);
  const bye = title(p3, 'Hẹn gặp bạn\ncuối năm sau', C.white, 88);
  for (const g of [meet, hoot, bye]) b.objects[g - 1].opacity = 0;
  const confetti = Array.from({ length: 36 }, (_, i) => rect(p3, 180, 660, 10, i % 2 ? 16 : 10,
    { fill: [C.red, C.yellow, C.mint, C.lilac][i % 4], radius: i % 3 ? 2 : 5 }));

  // --- Chrome ---
  const wipe1 = wipe(C.red);
  const bars = [66, 180, 294].map((x) => {
    rect(art, x, 24, 104, 5, { fill: '#66FFFFFF', radius: 2.5 });
    const g = group(art, { x: x - 52, y: 24, scaleX: 0 });
    const s = rect(g, 52, 0, 104, 5, { radius: 2.5 });
    return { g, color: add('SolidColor', add('Fill', s), { color: C.ink }) };
  });
  const cta = group(art, { name: 'Button', x: 180, y: 588, opacity: 0 });
  const ctaPress = group(cta);
  const pill = rect(ctaPress, 0, 0, 312, 56, { radius: 28 });
  const ctaColor = add('SolidColor', add('Fill', pill), { color: C.ink });
  const labels = Object.fromEntries(Object.entries({
    print: 'In hoá đơn năm nay', tear: 'Xé hoá đơn', toMoney: 'Tiền đi đâu nhiều nhất?', toCup: 'Xem kỹ cà phê',
    toCard: 'Xem bạn là ai', share: 'Chia sẻ lá này', replay: 'Xem lại từ đầu',
  }).map(([k, t]) => {
    const dark = k === 'share' || k === 'replay';
    return [k, text(ctaPress, 0, 0, 300, t, 19, dark ? C.ink : C.white, { bold: true, opacity: 0 })];
  }));

  // --- The card the app exports as an image; its own artboard, so no buttons or progress bar are on it ---
  const share = add('Artboard', 0, { name: 'ShareCard', width: W, height: H, viewModelId });
  rect(share, W / 2, H / 2, W, H, { fill: C.indigo });
  text(share, 180, 72, 320, ['Năm ', { bind: 'year' }, ' của ', { bind: 'name' }], 26, C.white, { bold: true });
  rect(share, 180, 246, 312, 272, { fill: C.ink, radius: 24 });
  [[52, 146, 14], [92, 184, 9], [306, 150, 16], [284, 206, 9], [60, 250, 11]].forEach(([x, y, size]) => {
    const s = add('Shape', share, { x, y });
    add('Star', s, { width: size, height: size, points: 4, innerRadius: 0.35 });
    add('SolidColor', add('Fill', s), { color: C.white });
  });
  const perch = drawOwl(group(share, { x: 180, y: 250, scaleX: 1.2, scaleY: 1.2 }), 0);
  for (const lid of perch.lids) b.objects[lid - 1].y = -50;
  rect(share, 180, 356, 312, 14, { fill: C.coffee });
  text(share, 180, 418, 320, 'Cú đêm', 40, C.yellow, { bold: true });
  [['giao dịch', [{ bind: 'transactions', groupSeparator: '.' }]], ['cốc cà phê', [{ bind: 'cups', groupSeparator: '.' }]],
    ['đã tiết kiệm', million('savedMillion')], ['chi sau 22 giờ', [{ bind: 'nightPercent' }, '%']]].forEach(([label, value], i) => {
    const x = i % 2 ? 262 : 98, y = 482 + Math.floor(i / 2) * 72;
    text(share, x, y, 156, value, 26, C.white, { bold: true });
    text(share, x, y + 26, 156, label, 15, C.lilac);
  });

  return {
    art, p1, p1Title, mouth, paper, counter, lines, stamp, printer, led, wipe2, p2, ask, hintAsk, coffee, ride, bag, right, wrong,
    cupTitle, cups, facts, cup, straw, liquid, surface, ice, wipe3, p3, pick, cards, hintPick, front, moon, stars, owl,
    wings, lids, pupils, hintOwl, meet, hoot, bye, confetti, wipe1, bars, cta, ctaPress, ctaColor, labels,
  };
}
