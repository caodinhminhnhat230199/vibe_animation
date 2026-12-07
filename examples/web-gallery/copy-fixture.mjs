import { cpSync, mkdirSync } from 'node:fs';

mkdirSync('public', { recursive: true });
cpSync('../../fixtures/bounce.vbie.json', 'public/bounce.vbie.json');
