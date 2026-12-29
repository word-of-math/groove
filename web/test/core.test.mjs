// Run with: node --test web/test
import assert from 'node:assert/strict';
import test from 'node:test';
import { colorAt, lightsAt, readForRoom, readGroove, readTheme, toHex, wearTheme } from '../src/core.js';

const lights = [
  { id: 'head', name: 'Headboard', groups: ['bedroom'] },
  { id: 'left', name: 'Left nightstand', groups: ['bedroom', 'nightstands'] },
  { id: 'right', name: 'Right nightstand', groups: ['bedroom', 'nightstands'] },
];
const hex = (color) => { return `${toHex(color.rgb)}@${Math.round(color.level * 100)}`; };

const campfire = `groove Campfire
tempo 80

# colors
ember = orange 35%
flame = gold 80%
coal  = red 12%

flicker | ember flame coal flame |
glow    | coal ~ ember ~ |

flicker --> headboard
glow --> left & right
`;

test('reads a whole groove with no problems', () => {
  const g = readGroove(campfire, lights);
  assert.deepEqual(g.problems, []);
  assert.equal(g.title, 'Campfire');
  assert.equal(g.tempo, 80);
  assert.equal(g.colors.length, 3);
  assert.equal(g.patterns.length, 2);
  assert.equal(g.wires.length, 2);
  assert.deepEqual(g.wires[1].targets[0].lights, ['left', 'right']);
});
test('one mark is one beat', () => {
  const g = readGroove(campfire, lights);
  assert.equal(hex(lightsAt(g, 0).head), 'ff7a1a@35');
  assert.equal(hex(lightsAt(g, 1.5).head), 'ffb01f@80');
  assert.equal(hex(lightsAt(g, 2).head), 'ff3b30@12');
  assert.equal(hex(lightsAt(g, 4).head), 'ff7a1a@35');
});
test('~ fades, and the last fade runs into the first color', () => {
  const g = readGroove(campfire, lights);
  assert.equal(hex(lightsAt(g, 0).left), 'ff3b30@12');
  const half = lightsAt(g, 1.5).left;
  assert.ok(Math.abs(half.level - 0.235) < 0.001);
  assert.equal(hex(lightsAt(g, 2).left), 'ff7a1a@35');
  assert.ok(Math.abs(lightsAt(g, 3.5).left.level - 0.235) < 0.001);
});
test('several ~ in a row make one longer fade', () => {
  const g = readGroove('a | red ~ ~ ~ blue |\na --> head', lights);
  const f = colorAt(g.patterns[0], 2.5);
  assert.ok(Math.abs(f.rgb[0] - (255 + (47 - 255) * 0.5)) < 0.6, String(f.rgb));
});
test('- holds and . goes dark', () => {
  const g = readGroove('a | red - . - |\na --> headboard', lights);
  assert.equal(hex(colorAt(g.patterns[0], 1.2)), 'ff3b30@100');
  assert.equal(colorAt(g.patterns[0], 2.2).level, 0);
  assert.equal(colorAt(g.patterns[0], 3.2).level, 0);
});
test('fading to dark keeps the color', () => {
  const g = readGroove('a | red ~ . ~ |\na --> headboard', lights);
  const f = colorAt(g.patterns[0], 1.5);
  assert.deepEqual(f.rgb.map(Math.round), [255, 59, 48]);
  assert.ok(Math.abs(f.level - 0.5) < 0.001);
});
test('arrows in a chain travel one beat per stop', () => {
  const g = readGroove('hit | pink . . . |\nhit --> left --> headboard --> right', lights);
  assert.deepEqual(g.problems, []);
  const lit = (beat) => { return Object.entries(lightsAt(g, beat)).filter(([, c]) => { return c.level > 0; }).map(([id]) => { return id; }); };
  assert.deepEqual(lit(4), ['left']);
  assert.deepEqual(lit(5), ['head']);
  assert.deepEqual(lit(6), ['right']);
  assert.deepEqual(lit(7), []);
  assert.deepEqual(lit(1), ['head']);
});
test('a label on the arrow says how long the trip takes, both ways of writing it', () => {
  for (const line of ['hit --> left -- 2 beats --> right', 'hit --> left -->|2 beats| right', 'hit -> left -- half a beat --> right']) {
    const g = readGroove(`hit | pink . . . |\n${line}`, lights);
    assert.deepEqual(g.problems, []);
    assert.equal(g.wires[0].targets[1].late, line.includes('half') ? 0.5 : 2);
  }
});
test('patterns in a chain play one after another', () => {
  const g = readGroove('a | red |\nb | blue blue |\na x2 --> b --> everything', lights);
  assert.deepEqual(g.problems, []);
  assert.equal(g.wires[0].beats, 4);
  assert.equal(toHex(lightsAt(g, 1).head.rgb), 'ff3b30');
  assert.equal(toHex(lightsAt(g, 2).head.rgb), '2f6bff');
  assert.equal(toHex(lightsAt(g, 4).head.rgb), 'ff3b30');
  assert.equal(Object.keys(lightsAt(g, 0)).length, 3);
});
test('brackets share a beat', () => {
  const g = readGroove('a | (red blue) green |\na --> headboard', lights);
  assert.equal(g.patterns[0].beats, 2);
  assert.equal(toHex(colorAt(g.patterns[0], 0.6).rgb), '2f6bff');
  assert.equal(toHex(colorAt(g.patterns[0], 1).rgb), '2fcf5b');
});
test('two-word colors, codes and kelvin all work', () => {
  const g = readGroove('soft = #abc 40%\nsun = 2700K\na | warm white soft sun hot pink |\na --> headboard', lights);
  assert.deepEqual(g.problems, []);
  assert.equal(g.patterns[0].beats, 4);
  assert.equal(hex(colorAt(g.patterns[0], 1)), 'aabbcc@40');
  assert.equal(toHex(colorAt(g.patterns[0], 3).rgb), 'ff2d87');
});
test('maybe is random but the same every time you look', () => {
  const g = readGroove('a | red blue? |\na --> headboard', lights);
  const seen = Array.from({ length: 40 }, (_, i) => { return toHex(colorAt(g.patterns[0], i * 2 + 1).rgb); });
  assert.ok(seen.includes('2f6bff') && seen.includes('ff3b30'));
  assert.deepEqual(seen, Array.from({ length: 40 }, (_, i) => { return toHex(colorAt(g.patterns[0], i * 2 + 1).rgb); }));
});
test('any picks from this groove’s colors', () => {
  const g = readGroove('x = red\ny = blue\na | any any any any any any |\na --> headboard', lights);
  const seen = new Set(Array.from({ length: 30 }, (_, i) => { return toHex(colorAt(g.patterns[0], i).rgb); }));
  assert.deepEqual([...seen].sort(), ['2f6bff', 'ff3b30']);
});
test('phone keyboards turn --> into —> and that still works', () => {
  const g = readGroove('a: red blue\na —> left\na → right\na –> headboard', lights);
  assert.deepEqual(g.problems, []);
  assert.equal(g.wires.length, 3);
  const late = readGroove('a: red blue\na —> left — 2 beats —> right', lights);
  assert.deepEqual(late.problems, []);
  assert.equal(late.wires[0].targets[1].late, 2);
});
test('groups and rooms work as places to connect to', () => {
  const g = readGroove('a | red |\na --> nightstands', lights);
  assert.deepEqual(g.wires[0].targets[0].lights, ['left', 'right']);
});
test('mistakes get a line, a plain sentence and a guess', () => {
  const g = readGroove('ember = ornage 20%\na | red bluu |\na --> nightstand\nb --> left\nwhat is this', lights);
  assert.deepEqual(g.problems.map((p) => { return [p.line, p.message, p.hint]; }), [
    [0, 'I don’t know the color “ornage”.', 'Did you mean orange?'],
    [4, 'I can’t tell what this line does.', 'Use = to name a color, | to write a pattern, or --> to connect one to a light.'],
    [1, 'There’s no color called “bluu”.', 'Did you mean blue?'],
    [2, 'There’s no light called “nightstand”.', g.problems[3].hint],
    [3, 'There’s no pattern called “b”.', g.problems[4].hint],
  ]);
});
test('one misspelled color is one mistake, and the guess plays meanwhile', () => {
  const g = readGroove('ember = ornage 20%\na | ember |\na --> headboard', lights);
  assert.equal(g.problems.length, 1);
  assert.equal(hex(lightsAt(g, 0).head), 'ff7a1a@20');
});
test('half-typed lines never crash it', () => {
  for (let i = 0; i <= campfire.length; i += 1) { lightsAt(readGroove(campfire.slice(0, i), lights), 3.3); }
  for (const text of ['-->', '--> left', 'a -->', '|', ':', '=', '= red', 'a |', 'a | ( |', 'a | ) |', 'a | (red |\na --> left', 'tempo', 'tempo x', 'a | ~ ~ |\na --> left', 'a | - |\na --> left', 'a x0 --> left', 'a | red |\na x0 --> left']) {
    lightsAt(readGroove(text, lights), 1.7);
  }
});
test('a theme swaps colors in order and keeps brightness', () => {
  const g = wearTheme(readGroove(campfire, lights), readTheme('theme Miami\npink = hot pink\nteal'));
  assert.equal(hex(lightsAt(g, 0).head), 'ff2d87@35');
  assert.equal(hex(lightsAt(g, 1).head), '12c4bd@80');
  assert.equal(hex(lightsAt(g, 2).head), 'ff2d87@12');
});
test('once over 20 min', () => {
  const g = readGroove('groove Sunrise\nonce over 20 min\na | red ~ gold |\na --> everything', lights);
  assert.equal(g.once, true);
  assert.equal(g.over, 1200);
});
test('each mark knows where it sits in the text, so taps can change it', () => {
  const g = readGroove(campfire, lights);
  for (const p of g.patterns) { for (const c of p.cells) { assert.equal(campfire.slice(c.from, c.to), c.text); } }
});
test('words a room doesn’t know take turns on its other lights', () => {
  const office = [{ id: 'desk', name: 'Desk strip' }, { id: 'bulb', name: 'Bulb' }];
  const g = readForRoom(campfire, office);
  assert.deepEqual(g.problems, []);
  assert.equal(hex(lightsAt(g, 0).desk), 'ff3b30@12');
  assert.equal(hex(lightsAt(g, 0).bulb), 'ff3b30@12');
  assert.equal(Object.keys(lightsAt(readForRoom(campfire, [office[0]]), 0)).length, 1);
});
test('a word that’s nearly a light in the room is a typo', () => {
  const g = readForRoom('a | red |\na --> haedboard --> window --> left', lights);
  assert.deepEqual(g.problems.map((p) => { return [p.message, p.fix]; }), [['There’s no light called “haedboard”.', 'headboard']]);
  assert.deepEqual(g.wires[0].targets.map((t) => { return t.lights; }), [['head', 'right'], ['left']]);
});
test('a fix swaps only the word that’s wrong', () => {
  const [problem] = readGroove('ember = ornage 20%', lights).problems;
  assert.deepEqual([problem.from, problem.to, problem.fix], [8, 14, 'orange']);
});
