#!/usr/bin/env node
// Writes design/pip/states/<state>.svg: the layered pip.svg with data-mood preset.
// No dependencies. Usage: node design/pip/export-states.mjs

import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Frozen Picket state enum. Keep in sync with spec/ui-guidelines.md.
export const STATES = [
  'idle', 'working', 'needs-permission', 'asking', 'plan-review', 'done',
  'denied', 'timeout', 'error', 'offline', 'no-sessions',
];

const LABELS = {
  'idle': 'Watching',
  'working': 'Working',
  'needs-permission': 'Needs your OK',
  'asking': 'Has a question',
  'plan-review': 'Plan ready for review',
  'done': 'Done',
  'denied': 'Denied',
  'timeout': 'Timed out',
  'error': 'Something went wrong',
  'offline': 'Picket is offline',
  'no-sessions': 'No sessions',
};

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(join(here, 'pip.svg'), 'utf8');
const outDir = join(here, 'states');
mkdirSync(outDir, { recursive: true });

const rootTag = /<svg\b[^>]*>/;
if (!rootTag.test(src) || !/data-mood="[^"]*"/.test(src.match(rootTag)[0])) {
  throw new Error('pip.svg root <svg> must carry a data-mood attribute');
}

for (const state of STATES) {
  const svg = src.replace(rootTag, (tag) =>
    tag
      .replace(/data-mood="[^"]*"/, `data-mood="${state}"`)
      .replace(/aria-label="[^"]*"/, `aria-label="Pip: ${LABELS[state]}"`),
  ).replace(/<title>[^<]*<\/title>/, `<title>Pip: ${LABELS[state]}</title>`);
  writeFileSync(join(outDir, `${state}.svg`), svg);
}
console.log(`wrote ${STATES.length} state files to ${outDir}`);
