// The steps of the year recap, and the state machine that lets taps walk through them.
import { C } from './scene.mjs';

export function buildStory(b, n) {
  const { add, step } = b;
  const label = (s, name, t = 0, color) => {
    for (const [k, id] of Object.entries(n.labels)) s.set(id, { opacity: k === name && t === 0 ? 1 : 0 });
    if (t > 0) s.to(n.labels[name], { opacity: 1 }, t, 0.2);
    if (color) s.set(n.ctaColor, { color });
  };
  const show = (s, t) => { s.set(n.cta, { opacity: 0, y: 610 }); s.to(n.cta, { opacity: 1, y: 588 }, t, 0.35, 'back'); };
  const hide = (s) => s.to(n.cta, { opacity: 0 }, 0, 0.12);
  const count = (s, bindings, t, d, e = 'out') => bindings.forEach((id) => s.to(id, { progress: 1 }, t, d, e));
  const progress = (s, i, v) => s.to(n.bars[i].g, { scaleX: v }, 0, 0.5);
  const fade = (s, id, v, t = 0, d = 0.2) => s.to(id, { opacity: v }, t, d);
  const wipe = (s, w) => s.to(w, { scaleX: 14, scaleY: 14 }, 0, 0.6, 'inOut');

  // --- Page 1 ---
  const intro = step('1 Intro', 1.3, [], (s) => {
    s.set(n.p1Title, { x: -340 });
    s.to(n.p1Title, { x: 184 }, 0.1, 0.6);
    s.set(n.printer, { y: -80 });
    s.to(n.printer, { y: 204 }, 0.3, 0.6, 'back');
    label(s, 'print', 0, C.ink);
    show(s, 0.9);
  });
  const print = step('1 Print', 2.8, [intro], (s) => {
    progress(s, 0, 0.34);
    hide(s);
    // Paper feeds in four jerks, shaking the printer each time.
    [-30, 50, 130, 210].forEach((y, i) => {
      s.to(n.paper, { y }, 0.1 + i * 0.45, 0.32, 'inOut');
      s.to(n.printer, { y: 207 }, 0.1 + i * 0.45, 0.08, 'linear');
      s.to(n.printer, { y: 204 }, 0.18 + i * 0.45, 0.2);
    });
    count(s, n.counter, 1.1, 1.4);
    label(s, 'tear', 0);
    s.set(n.cta, { opacity: 0 });
    s.to(n.cta, { opacity: 1 }, 2.4, 0.3);
  });
  const tear = step('1 Tear', 1.7, [print], (s) => {
    progress(s, 0, 1);
    hide(s);
    s.to(n.printer, { y: -80 }, 0, 0.45, 'in');
    s.set(n.mouth, { y: 340 }); // the paper is free of the slot: stop clipping it there
    s.to(n.paper, { y: 236, rotation: 7 }, 0, 0.18);
    s.to(n.paper, { y: 180, rotation: -4 }, 0.18, 0.5, 'back');
    fade(s, n.stamp, 1, 0.75, 0.08);
    s.to(n.stamp, { scaleX: 1, scaleY: 1 }, 0.75, 0.2, 'in');
    s.to(n.paper, { scaleX: 0.96, scaleY: 0.96 }, 0.95, 0.07, 'linear');
    s.to(n.paper, { scaleX: 1, scaleY: 1 }, 1.02, 0.25, 'back');
    label(s, 'toMoney', 0);
    s.to(n.cta, { opacity: 1 }, 1.35, 0.3);
  });

  // --- Page 2 ---
  const tokens = [n.coffee, n.ride, n.bag];
  const ask = step('2 Ask', 1.6, [tear], (s) => {
    hide(s);
    wipe(s, n.wipe2);
    fade(s, n.p1, 0, 0.6, 0.05);
    fade(s, n.p2, 1, 0.4, 0.1);
    s.set(n.ask, { x: -340 });
    s.to(n.ask, { x: 184 }, 0.45, 0.5);
    tokens.forEach((t, i) => s.to(t.g, { scaleX: 1, scaleY: 1 }, 0.7 + i * 0.12, 0.45, 'back'));
    s.set(n.hintAsk, { opacity: 0 });
    fade(s, n.hintAsk, 1, 1.3, 0.25);
  });
  const guess = (name, picked, answer) => step(name, 1.9, [ask], (s) => {
    progress(s, 1, 0.25);
    fade(s, n.hintAsk, 0);
    fade(s, n.ask, 0, 0, 0.12);
    fade(s, answer, 1, 0.45, 0.2);
    if (answer === n.right) s.to(picked.g, { rotation: 360 }, 0, 0.7, 'back');
    else [-12, 12, -8, 8, 0].forEach((r, i) => s.to(picked.g, { rotation: r }, i * 0.09, 0.09, 'linear'));
    tokens.forEach((t, i) => count(s, t.sizes, 0.55 + i * 0.1, 0.6, 'back'));
    tokens.forEach((t) => fade(s, t.amt, 1, 1.1, 0.25));
    label(s, 'toCup', 0);
    s.to(n.cta, { opacity: 1 }, 1.5, 0.3);
  });
  // Which pick is right depends on the user's data, so every pick has both outcomes.
  const names = ['Coffee', 'Ride', 'Shopping'];
  const rights = tokens.map((t, i) => guess(`2 ${names[i]} right`, t, n.right));
  const wrongs = tokens.map((t, i) => guess(`2 ${names[i]} wrong`, t, n.wrong));
  const guesses = [...rights, ...wrongs];
  const cup = step('2 Cup', 1.9, guesses, (s) => {
    progress(s, 1, 0.45);
    hide(s);
    for (const g of [n.right, n.wrong]) s.set(g, { opacity: 0 });
    for (const t of tokens) s.set(t.g, { rotation: 0 });
    s.to(n.coffee.g, { scaleX: 0, scaleY: 0 }, 0, 0.35, 'in');
    s.to(n.ride.g, { x: 480 }, 0, 0.35, 'in');
    s.to(n.bag.g, { x: -120 }, 0, 0.35, 'in');
    s.to(n.cup, { y: 420 }, 0.3, 0.7, 'back');
    fade(s, n.cupTitle, 1, 0.3, 0.2);
    count(s, n.cups, 0.4, 1.4);
    fade(s, n.facts[0], 1, 1.4, 0.25);
  });
  const sip = (i, from) => step(`2 Sip ${i}`, 1.2, [from], (s) => {
    progress(s, 1, 0.45 + i * 0.18 + (i === 3 ? 0.01 : 0));
    s.to(n.cup, { rotation: i % 2 ? 9 : -9, y: 408 }, 0, 0.22);
    s.to(n.cup, { rotation: 0, y: 420 }, 0.55, 0.45, 'back');
    s.to(n.liquid, { y: i * 68 }, 0.12, 0.6, 'inOut');
    n.ice.forEach((c, k) => s.to(c, { rotation: (k - 1) * 25 * i }, 0.12, 0.6, 'back'));
    if (i === 3) n.ice.forEach((c, k) => s.to(c, { y: -122 + k * 6 }, 0.12, 0.6, 'inOut'));
    fade(s, n.facts[i - 1], 0, 0, 0.12);
    fade(s, n.facts[i], 1, 0.35, 0.25);
    if (i === 3) { label(s, 'toCard', 0); fade(s, n.cta, 1, 0.8, 0.3); }
  });
  const sip1 = sip(1, cup), sip2 = sip(2, sip1), sip3 = sip(3, sip2);

  // --- Page 3 ---
  const deal = step('3 Deal', 1.7, [sip3], (s) => {
    hide(s);
    wipe(s, n.wipe3);
    n.bars.forEach((bar) => s.to(bar.color, { color: C.white }, 0.3, 0.2, 'linear'));
    fade(s, n.p2, 0, 0.6, 0.05);
    fade(s, n.p3, 1, 0.4, 0.1);
    s.set(n.pick, { x: -340 });
    s.to(n.pick, { x: 184 }, 0.45, 0.5);
    n.cards.forEach((c, i) => s.to(c, { y: i === 1 ? 330 : 346 }, 0.6 + i * 0.13, 0.55, 'back'));
    s.set(n.hintPick, { opacity: 0 });
    fade(s, n.hintPick, 1, 1.4, 0.25);
  });
  const flips = [0, 1, 2].map((picked) => step(`3 Flip ${picked + 1}`, 1.6, [deal], (s) => {
    progress(s, 2, 0.35);
    fade(s, n.hintPick, 0);
    fade(s, n.pick, 0);
    n.cards.forEach((c, i) => {
      if (i !== picked) return s.to(c, { y: 780 }, 0, 0.4, 'in');
      s.to(c, { x: 180, y: 330, rotation: 0, scaleX: 1.5, scaleY: 1.5 }, 0, 0.45);
      s.to(c, { scaleX: 0.001 }, 0.45, 0.2, 'in');
      fade(s, c, 0, 0.65, 0.01);
    });
    fade(s, n.front, 1, 0.64, 0.01);
    s.to(n.front, { scaleX: 1 }, 0.65, 0.45, 'back');
    fade(s, n.meet, 1, 0.9, 0.25);
    fade(s, n.hintOwl, 1, 1.2, 0.25);
  }));
  const wake = step('3 Wake', 2, flips, (s) => {
    progress(s, 2, 0.7);
    // The three flips leave the cards in different places; all of them are out of sight by now.
    n.cards.forEach((c) => s.set(c, { x: 180, y: 780, rotation: 0, scaleX: 1, scaleY: 1, opacity: 0 }));
    fade(s, n.hintOwl, 0);
    fade(s, n.meet, 0);
    s.to(n.owl, { y: -34 }, 0, 0.15);
    s.to(n.owl, { y: -28 }, 0.15, 0.4, 'back');
    n.lids.forEach((l) => s.to(l, { y: -50 }, 0.15, 0.25));
    n.wings.forEach((w, i) => {
      const dir = i ? -1 : 1;
      [70, 10, 70, 10, 70, 8].forEach((a, k) => s.to(w, { rotation: dir * a }, 0.3 + k * 0.13, 0.13, 'inOut'));
    });
    s.to(n.moon, { y: -132 }, 0.3, 0.9);
    n.stars.forEach((st, i) => s.to(st, { scaleX: 1, scaleY: 1 }, 0.7 + i * 0.07, 0.35, 'back'));
    n.pupils.forEach((p) => { s.to(p, { x: 7, y: -5 }, 0.8, 0.2); s.to(p, { x: 0, y: 0 }, 1.4, 0.2); });
    fade(s, n.hoot, 1, 0.5, 0.25);
    label(s, 'share', 0, C.yellow);
    fade(s, n.cta, 1, 1.6, 0.3);
  });
  const share = step('3 Share', 2.6, [wake], (s) => {
    progress(s, 2, 1);
    fade(s, n.hoot, 0);
    fade(s, n.bye, 1, 0.3, 0.25);
    s.to(n.front, { scaleX: 0.92, scaleY: 0.92, rotation: -4 }, 0, 0.5, 'back');
    n.confetti.forEach((c, i) => {
      const spread = Math.sin(i * 12.9898) * 190;
      const top = 60 + ((i * 97) % 300);
      const t = (i % 6) * 0.03;
      s.to(c, { x: 180 + spread }, t, 1.8);
      s.to(c, { y: top }, t, 0.7);
      s.to(c, { y: 690 }, t + 0.7, 1.7, 'in');
      s.to(c, { rotation: spread * 5 }, t, 2.4, 'linear');
    });
    label(s, 'replay', 0);
  });
  const replay = step('3 Replay', 0.7, [share], (s) => {
    hide(s);
    wipe(s, n.wipe1);
    n.bars.forEach((bar) => s.to(bar.g, { scaleX: 0 }, 0, 0.5, 'inOut'));
  });

  const steps = [intro, print, tear, ask, ...guesses, cup, sip1, sip2, sip3, deal, ...flips, wake, share, replay];
  b.finish(steps);

  // --- State machine ---
  const sm = add('StateMachine', 0, { name: 'Story' });
  const trigger = (name, ...targets) => {
    const input = add('TriggerInput', sm, { name });
    for (const targetId of targets)
      add('ListenerTriggerChange', add('Listener', sm, { targetId, pointerEvent: 'up' }), { inputId: input });
    return input;
  };
  const next = trigger('next', n.ctaPress);
  const paper = trigger('paper', n.paper, n.printer);
  const picks = tokens.map((t, i) => trigger(['guessCoffee', 'guessRide', 'guessShopping'][i], t.g));
  const drink = trigger('drink', n.cup);
  const cards = n.cards.map((c, i) => trigger(`card${i + 1}`, c));
  const owl = trigger('owl', n.front);

  const layer = add('StateMachineLayer', sm, { name: 'Steps' });
  const entry = add('EntryState', layer);
  for (const s of steps) s.state = add('AnimationState', layer, { animationId: s.animationId });
  const event = (name, payload, ...on) => {
    const eventId = add('Event', 0, { name, payload });
    for (const s of on) add('StateEvent', s.state, { eventId, when: 'enter' });
  };
  // A tap counts once most of the step has played; it then finishes the step at once.
  const go = (from, to, ...inputs) => inputs.map((inputId) => {
    const t = add('StateTransition', from.state, { targetId: to.state, duration: 0, exitTime: 0.7 });
    add('TriggerCondition', t, { inputId });
    return t;
  });
  const top = add('NumberInput', sm, { name: 'top', value: 0 });
  b.bind(n.art, 'topCategory', 'input:top');
  add('StateTransition', entry, { targetId: intro.state, duration: 0 });
  go(intro, print, next, paper);
  go(print, tear, next, paper);
  go(tear, ask, next);
  picks.forEach((pick, i) => {
    add('NumberCondition', go(ask, rights[i], pick)[0], { inputId: top, op: 'equal', value: i });
    go(ask, wrongs[i], pick);
  });
  guesses.forEach((g) => go(g, cup, next, picks[0]));
  go(cup, sip1, drink);
  go(sip1, sip2, drink);
  go(sip2, sip3, drink);
  go(sip3, deal, next);
  flips.forEach((f, i) => { go(deal, f, cards[i]); go(f, wake, owl); });
  go(wake, share, next);
  go(share, replay, next);
  add('StateTransition', replay.state, { targetId: intro.state, duration: 0, exitTime: 1 });
  event('page', '1', intro);
  event('page', '2', ask);
  event('page', '3', deal);
  picks.forEach((_, i) => {
    event('guess', `${names[i].toLowerCase()}:right`, rights[i]);
    event('guess', `${names[i].toLowerCase()}:wrong`, wrongs[i]);
  });
  event('share', 'night-owl', share);

  // Ambient loop: only slots no step touches.
  const loop = (id, prop, values, e = 'inOut') => [`${id}.${prop}`, { id, prop, keys: values.map((v, i) => ({ t: (i * 2) / (values.length - 1), v, e })) }];
  const ambient = b.writeAnimation('Ambient', 2, new Map([
    loop(n.led, 'opacity', [1, 0.25, 1]),
    loop(n.surface, 'rotation', [-2, 2, -2]),
    ...[n.hintAsk, n.hintPick, n.hintOwl, n.facts[0]].map((h) => loop(h, 'y', [0, -6, 0].map((d) => d + b.objects[h - 1].y))),
  ]), { loop: 'loop' });
  const ambientLayer = add('StateMachineLayer', sm, { name: 'Ambient' });
  add('StateTransition', add('EntryState', ambientLayer), { targetId: add('AnimationState', ambientLayer, { animationId: ambient }), duration: 0 });

  // Button press feedback.
  const pressed = add('BoolInput', sm, { name: 'pressed' });
  for (const [pointerEvent, boolChange] of [['down', 'setTrue'], ['up', 'setFalse'], ['exit', 'setFalse']])
    add('ListenerBoolChange', add('Listener', sm, { targetId: n.ctaPress, pointerEvent }), { inputId: pressed, boolChange });
  const pressLayer = add('StateMachineLayer', sm, { name: 'Press' });
  const [up, down] = [['Up', 1], ['Down', 0.94]].map(([name, v]) => add('AnimationState', pressLayer, {
    animationId: b.writeAnimation(name, 0.1, new Map(['scaleX', 'scaleY'].map((prop) => [prop, { id: n.ctaPress, prop, keys: [{ t: 0, v }] }]))),
  }));
  add('StateTransition', add('EntryState', pressLayer), { targetId: up, duration: 0 });
  for (const [from, to, op] of [[up, down, 'equal'], [down, up, 'notEqual']])
    add('BoolCondition', add('StateTransition', from, { targetId: to, duration: 0.08, interruptible: true }), { inputId: pressed, op });
}
