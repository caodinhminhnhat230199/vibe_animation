#!/usr/bin/env node
// Writes fixtures/year-recap.vbie.json, the three-page "year in review" story (state machine `Story`).
// Edit scripts/year-recap/, then run `node scripts/build-year-recap.mjs`; never edit the fixture by hand.
import { readFileSync, writeFileSync } from 'node:fs';
import { createBuilder } from './year-recap/builder.mjs';
import { buildScene } from './year-recap/scene.mjs';
import { buildStory } from './year-recap/story.mjs';

const root = new URL('../', import.meta.url);
const b = createBuilder();
buildStory(b, buildScene(b, readFileSync(new URL('fixtures/fonts/Roboto-Regular.ttf', root)).toString('base64')));

const head = '  "format": "vbie",\n  "version": { "major": 1, "minor": 10 },\n  "minRuntime": { "major": 1, "minor": 10 },';
const lines = b.objects.map((o) => `    ${JSON.stringify(o)}`).join(',\n');
writeFileSync(new URL('fixtures/year-recap.vbie.json', root), `{\n${head}\n  "objects": [\n${lines}\n  ]\n}\n`);
console.log(`fixtures/year-recap.vbie.json: ${b.objects.length} objects`);
