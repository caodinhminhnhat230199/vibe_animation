#!/usr/bin/env node
// Writes the editor's templates, editor/src/templates/*.vbie.json (the year recap comes from fixtures/).
// Edit scripts/templates/, then run `node scripts/build-templates.mjs`; never edit the files by hand.
import { writeFileSync } from 'node:fs';
import { cat, pixelSlime, robot } from './templates/characters.mjs';
import { dayNight, download, likeButton, payButton } from './templates/controls.mjs';
import { bell, countdown, emptyState, failure, giftBox, levelBadge, success } from './templates/feedback.mjs';
import { bouncingDots, progressCount, skeleton, spinner } from './templates/loading.mjs';

const templates = {
  'pay-button': payButton, 'like-button': likeButton, 'day-night': dayNight, download,
  spinner, 'bouncing-dots': bouncingDots, skeleton, 'progress-count': progressCount,
  success, failure, 'empty-state': emptyState, bell, 'gift-box': giftBox, 'level-badge': levelBadge, countdown,
  cat, robot, 'pixel-slime': pixelSlime,
};
const head = '  "format": "vbie",\n  "version": { "major": 1, "minor": 10 },\n  "minRuntime": { "major": 1, "minor": 10 },';
for (const [name, make] of Object.entries(templates)) {
  const lines = make().objects.map((o) => `    ${JSON.stringify(o)}`).join(',\n');
  writeFileSync(new URL(`../editor/src/templates/${name}.vbie.json`, import.meta.url), `{\n${head}\n  "objects": [\n${lines}\n  ]\n}\n`);
}
console.log(`editor/src/templates: ${Object.keys(templates).length} files`);
