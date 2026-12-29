/* Writes tests/expected.json: what the web app makes of a pile of grooves.
   The Rust tests then check that the server makes the same of them.
   Run after changing web/src/core.js: node web/test/expected.mjs */
import fs from 'node:fs';
import { lengthOf, lightsAt, readForRoom, readGroove, readTheme, wearTheme } from '../src/core.js';

const root = new URL('../../', import.meta.url);
const read = (folder) => { return fs.readdirSync(new URL(folder, root)).sort().map((name) => { return fs.readFileSync(new URL(`${folder}${name}`, root), 'utf8'); }); };
const bedroom = [
  { id: 'headboard', name: 'Headboard', groups: ['Bedroom'] },
  { id: 'left', name: 'Left nightstand', groups: ['Bedroom', 'sides'] },
  { id: 'right', name: 'Right nightstand', groups: ['Bedroom', 'sides'] },
];
const office = [{ id: 'desk', name: 'Desk strip', groups: ['Office'] }, { id: 'bulb', name: 'Bulb', groups: ['Office'] }];
const miami = readTheme(read('starter/themes/').find((text) => { return text.includes('Miami'); }));

const tricky = [
  'a | red ~ ~ ~ blue |\na --> head',
  'a | red - . - |\na --> headboard',
  'a | red ~ . ~ |\na --> headboard',
  'hit | pink . . . |\nhit --> left --> headboard --> right',
  'hit | pink . . . |\nhit --> left -- 2 beats --> right',
  'hit | pink . . . |\nhit --> left -->|half a beat| right',
  'hit | pink . . . |\nhit --> left -- 3/4 --> right',
  'a | red |\nb | blue blue |\na x2 --> b --> everything',
  'a | (red blue) green |\na --> headboard',
  'soft = #abc 40%\nsun = 2700K\na | warm white soft sun hot pink |\na --> headboard',
  'a | red blue? green? |\na --> headboard',
  'x = red\ny = blue 40%\nz = 5000K\na | any any? any - any ~ |\na --> headboard\na --> sides',
  'a: red blue\na —> left\na → right\na –> headboard',
  'a: red blue\na —> left — 2 beats —> right',
  'a | red |\na --> sides and headboard, left',
  'a | red blue |\na --> dekk strip --> window & bulb --> headbord',
  'ember = ornage 20%\na | red bluu |\na --> nightstand\nb --> left\nwhat is this',
  'ember =\na | ember ( red blue\na -->\n--> left\ntempo\ntempo x',
  'tempo 0.5\nonce over 90 seconds\ntheme Miami # a note\na | #fff #ff8800 ~ | # another\na --> all',
  'groove One\ngroove Two\nloop\na | red\n | blue |\na --> right',
  'tempo | red blue |\ntempo --> left',
  'a | . ~ ~ red? ~ . |\na --> left -- 0 beats --> right --> headboard',
  'Ember = Orange 30%\nGLOW | EMBER Red ~ |\nglow X3 --> HEADBOARD',
  '', '-->', '|', ':', '=', '= red', 'a |', 'a | ( |', 'a | ) |', 'a | (red |\na --> left', 'a | ~ ~ |\na --> left', 'a | - |\na --> left', 'a | red |\na x0 --> left',
];

const round = (n) => { return Math.round(n * 1000) / 1000; };
const cases = [];
for (const text of [...read('starter/grooves/'), ...read('starter/templates/'), ...tricky]) {
  for (const [where, lights, how] of [['bedroom', bedroom, readGroove], ['office', office, readForRoom], ['themed', bedroom, readGroove]]) {
    const file = how(text, lights);
    if (where === 'themed') { wearTheme(file, miami); }
    const beats = Array.from({ length: 48 }, (_, i) => { return round(i * 0.37 + (i % 5) * 7.13); });
    cases.push({
      where, text, title: file.title, tempo: file.tempo, once: file.once, over: file.over, theme: file.theme, length: round(lengthOf(file)),
      problems: file.problems.map(({ line, from, to, message, hint, fix }) => { return { line, from, to, message, hint, fix }; }),
      beats, colors: beats.map((beat) => { const now = lightsAt(file, beat); return lights.map(({ id }) => { return now[id] ? [...now[id].rgb, now[id].level].map(round) : null; }); }),
    });
  }
}
fs.writeFileSync(new URL('tests/expected.json', root), JSON.stringify(cases));
console.log(`${cases.length} grooves written`);
