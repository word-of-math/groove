/* =====================================================================
   HOW A GROOVE IS WRITTEN

   Three moves, each with its own mark:

     ember = orange 35%            name a color
     flicker | ember . flame - |   write a pattern, one mark per beat
     flicker --> headboard         connect it to lights

   Marks in a pattern:
     a color   light up in that color
     .         go dark
     -         hold what was there
     ~         fade toward the next color
     name?     maybe (about half the time)
     any       a random color from this groove
     ( )       everything inside shares one beat
     |         a bar line, only there for your eyes

   Arrows always mean "then it goes to":
     a --> left & right                both at the same moment
     a --> left --> head --> right     travels, one beat between stops
     a --> left -- 2 beats --> right   travels, two beats between stops
     a x4 --> b --> everything         a four times, then b, on every light

   The server reads grooves the same way, in src/lang/groove.rs. The files in
   tests/ make sure the two agree, so what you see is what the lights do.
   ===================================================================== */

export const NAMED = {
  'red': 'ff3b30', 'orange': 'ff7a1a', 'gold': 'ffb01f', 'yellow': 'ffd91a', 'lime': 'a5e01b',
  'green': '2fcf5b', 'mint': '3fe3b0', 'teal': '12c4bd', 'cyan': '22cfee', 'sky': '4db3ff',
  'sky blue': '4db3ff', 'blue': '2f6bff', 'indigo': '5a4bff', 'violet': '8b5cf6', 'purple': 'a04bff',
  'magenta': 'e03bff', 'pink': 'ff5fa8', 'hot pink': 'ff2d87', 'coral': 'ff6f5e', 'peach': 'ffa585',
  'white': 'ffffff', 'warm white': 'ffd7a3', 'cool white': 'dce9ff', 'candle': 'ff9b3f',
};

// Phones like to turn -- into a long dash, so those count as arrows too.
export const ARROW = /\s*(?:(?:--|—|–)\s+([^->|—–][^>|]*?)\s+(?:--+>|->|—>|–>)|(?:--+>|->|—>|–>|→|⟶)(?:\|([^|]*)\|)?)\s*/;
const SETTINGS = ['tempo', 'once', 'loop', 'over', 'theme'];

export const toRgb = (hex) => { return [0, 2, 4].map((i) => { return parseInt(hex.slice(i, i + 2), 16); }); };
export const toHex = (rgb) => { return rgb.map((n) => { return Math.round(n).toString(16).padStart(2, '0'); }).join(''); };
const between = (a, b, f) => { return a + (b - a) * f; };

// How many slips turn one word into another: a letter missing, added, wrong, or two swapped.
function distance(a, b) {
  let before = [];
  let row = Array.from({ length: b.length + 1 }, (_, i) => { return i; });
  for (let i = 1; i <= a.length; i += 1) {
    const next = [i];
    for (let j = 1; j <= b.length; j += 1) {
      next[j] = Math.min(next[j - 1] + 1, row[j] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) { next[j] = Math.min(next[j], before[j - 2] + 1); }
    }
    before = row;
    row = next;
  }
  return row[b.length];
}

// The known word that's most like this one, if any is close. For "did you mean".
export function closest(word, known) {
  if (!word) { return null; }
  let best = null;
  for (const name of known) {
    const near = name.startsWith(word) || word.startsWith(name) ? 1 : distance(word, name);
    if (!best || near < best.near) { best = { name, near }; }
  }
  return best && best.near <= Math.max(1, Math.floor(word.length / 3)) ? best.name : null;
}

// "orange 35%", "#ff8800", "2700K", "warm white 80%"
export function readColor(text) {
  const parts = text.trim().toLowerCase().match(/^(.*?)(?:\s+(\d{1,3})\s*%)?$/);
  const level = parts[2] === undefined ? 1 : Math.min(100, Number(parts[2])) / 100;
  const name = parts[1].trim();
  const hex = name.match(/^#([0-9a-f]{6}|[0-9a-f]{3})$/);
  if (hex) {
    const full = hex[1].length === 3 ? [...hex[1]].map((c) => { return c + c; }).join('') : hex[1];
    return { rgb: toRgb(full), level };
  }
  const kelvin = name.match(/^(\d{4,5})\s*k$/);
  if (kelvin) {
    const f = Math.min(1, Math.max(0, (Number(kelvin[1]) - 1800) / 4700));
    return { rgb: [between(255, 220, f), between(155, 233, f), between(63, 255, f)], level };
  }
  if (NAMED[name]) { return { rgb: toRgb(NAMED[name]), level }; }
  return null;
}

function readBeats(text) {
  if (!text) { return 1; }
  if (/half/.test(text)) { return 0.5; }
  const fraction = text.match(/(\d+)\s*\/\s*(\d+)/);
  if (fraction) { return Number(fraction[1]) / Number(fraction[2]); }
  const number = text.match(/\d+(\.\d+)?/);
  return number ? Number(number[0]) : 1;
}

// Where a line stops and a note starts. "# like this", but not "#ff8800".
export function noteStart(line) {
  const found = line.match(/(^|\s)#(?=\s|$)/);
  return found ? found.index + found[1].length : -1;
}

/* Turn text into colors, patterns and wires. Anything it can't read becomes a
   problem with a line number, and the rest of the groove still plays. */
export function readGroove(text, lights = []) {
  const file = { title: '', tempo: 90, once: false, over: null, theme: null, colors: [], patterns: [], wires: [], problems: [], lines: [], words: [] };
  const wires = [];
  let at = 0;

  text.split('\n').forEach((raw, number) => {
    const start = at;
    at += raw.length + 1;
    const cut = noteStart(raw);
    const line = cut < 0 ? raw : raw.slice(0, cut);
    const info = { number, start, raw, note: cut, type: 'blank' };
    file.lines.push(info);
    const words = line.trim();
    if (!words) { info.type = cut < 0 ? 'blank' : 'note'; return; }
    // With a guess, the hint asks "did you mean", and the app can fix it with one tap.
    const problem = (part, message, hint, guess = null) => {
      const from = Math.max(0, raw.indexOf(part));
      file.problems.push({ line: number, from, to: from + part.length, message, hint: guess ? `Did you mean ${guess}?` : hint, fix: guess });
    };

    const header = words.match(/^groove\s+(.+)$/i);
    if (header && !file.title) {
      info.type = 'header';
      file.title = header[1];
      return;
    }
    if (ARROW.test(line)) {
      info.type = 'wire';
      wires.push({ line: number, start, text: line, problem });
      return;
    }
    const first = words.split(/\s+/)[0].toLowerCase();
    if (SETTINGS.includes(first) && !/^\S+\s*[|:=]/.test(words)) {
      info.type = 'setting';
      readSetting(file, words, problem);
      return;
    }
    const equals = line.indexOf('=');
    const bar = line.search(/[|:]/);
    if (equals >= 0 && (bar < 0 || equals < bar)) {
      info.type = 'color';
      const name = line.slice(0, equals).trim();
      const value = line.slice(equals + 1).trim();
      const color = value && readColor(value);
      if (!color) {
        const base = value.replace(/\s+\d{1,3}\s*%$/, '').toLowerCase();
        const guess = closest(base, Object.keys(NAMED));
        // Point at the name alone, so a fix leaves the percent as it was.
        problem(value.slice(0, base.length) || '=', value ? `I don’t know the color “${base}”.` : `“${name}” needs a color after the equals sign.`, 'Try a name like orange, or a code like #ff8800.', guess);
        // Keep the name, so one slip doesn't turn into three complaints. Play the guess meanwhile.
        file.colors.push({ name, ...(readColor(value.toLowerCase().replace(base, guess || 'white')) || { rgb: [255, 255, 255], level: 0.5 }), line: number, value });
        return;
      }
      file.colors.push({ name, ...color, line: number, value });
      return;
    }
    if (bar > 0) {
      info.type = 'pattern';
      file.patterns.push({ name: line.slice(0, bar).trim(), line: number, start: start + bar + 1, text: line.slice(bar + 1), problem });
      return;
    }
    info.type = 'lost';
    problem(words, 'I can’t tell what this line does.', 'Use = to name a color, | to write a pattern, or --> to connect one to a light.');
  });

  for (const pattern of file.patterns) { readSteps(pattern, file.colors); }
  for (const wire of wires) { readWire(wire, file, lights); }
  return file;
}

function readSetting(file, words, problem) {
  const lower = words.toLowerCase();
  if (lower.startsWith('tempo')) {
    const tempo = Number((lower.match(/\d+(\.\d+)?/) || [])[0]);
    if (tempo > 0) { file.tempo = Math.min(600, tempo); } else { problem(words, 'Tempo needs a number.', 'For example: tempo 90'); }
    return;
  }
  if (lower.startsWith('theme')) { file.theme = words.slice(5).trim(); return; }
  if (lower.startsWith('loop')) { file.once = false; return; }
  file.once = true;
  const over = lower.match(/over\s+(\d+(?:\.\d+)?)\s*(s|m|h)/);
  if (over) { file.over = Number(over[1]) * { s: 1, m: 60, h: 3600 }[over[2]]; }
}

// Split the marks of a pattern into cells, each with a start and a length in beats.
function readSteps(pattern, colors) {
  const own = new Map(colors.map((color) => { return [color.name.toLowerCase(), color]; }));
  const marks = [...pattern.text.matchAll(/\(|\)|\||[^\s()|]+/g)].map((m) => { return { text: m[0], at: m.index }; });
  pattern.cells = [];
  pattern.bars = [];
  let beat = 0;
  let group = null;

  const place = (cell) => {
    if (group) { group.push(cell); return; }
    pattern.cells.push({ ...cell, at: beat, beats: 1 });
    beat += 1;
  };

  for (let i = 0; i < marks.length; i += 1) {
    const mark = marks[i];
    const cell = { from: pattern.start + mark.at, to: pattern.start + mark.at + mark.text.length, text: mark.text };
    if (mark.text === '|') { if (beat > 0) { pattern.bars.push(beat); } continue; }
    if (mark.text === '(') { group = []; continue; }
    if (mark.text === ')') {
      const inside = group || [];
      group = null;
      inside.forEach((part, n) => { pattern.cells.push({ ...part, at: beat + n / inside.length, beats: 1 / inside.length }); });
      if (inside.length) { beat += 1; }
      continue;
    }
    if (/^\.+$/.test(mark.text)) { place({ ...cell, type: 'dark' }); continue; }
    if (/^[-–—]+$/.test(mark.text)) { place({ ...cell, type: 'hold' }); continue; }
    if (/^~+$/.test(mark.text)) { place({ ...cell, type: 'fade' }); continue; }

    const maybe = mark.text.endsWith('?');
    let word = (maybe ? mark.text.slice(0, -1) : mark.text).toLowerCase();
    const next = marks[i + 1];
    if (!own.has(word) && next && NAMED[`${word} ${next.text.replace('?', '').toLowerCase()}`]) {
      word = `${word} ${next.text.replace('?', '').toLowerCase()}`;
      cell.to = pattern.start + next.at + next.text.length;
      cell.text = word;
      i += 1;
    }
    if (word === 'any') { place({ ...cell, type: 'any', maybe }); continue; }
    const color = own.get(word) || readColor(word);
    if (color) { place({ ...cell, type: 'color', color, name: word, maybe }); continue; }
    const guess = closest(word, [...own.keys(), ...Object.keys(NAMED)]);
    pattern.problem(mark.text, `There’s no color called “${word}”.`, 'Name it first, like ember = orange 35%', guess);
    place({ ...cell, type: 'hold', lost: true });
  }
  if (group) {
    group.forEach((part, n) => { pattern.cells.push({ ...part, at: beat + n / group.length, beats: 1 / group.length }); });
    if (group.length) { beat += 1; }
    pattern.problem('(', 'This bracket never closes.', 'Add a ) after the last color that shares the beat.');
  }
  pattern.beats = beat;
  pattern.palette = colors;
}

function readWire({ line, text, problem }, file, lights) {
  const stops = [];
  let rest = text;
  let wait = 0;
  for (;;) {
    const arrow = rest.match(ARROW);
    const part = (arrow ? rest.slice(0, arrow.index) : rest).trim();
    stops.push({ part, wait });
    if (!arrow) { break; }
    wait = readBeats(arrow[1] || arrow[2]);
    rest = rest.slice(arrow.index + arrow[0].length);
  }

  const patterns = [];
  const targets = [];
  let late = 0;
  for (const { part, wait: gap } of stops) {
    if (!part) { problem('-->', 'This arrow doesn’t go anywhere yet.', 'Finish it with a light, like --> headboard'); continue; }
    const times = part.match(/^(.*?)\s*[x×]\s*(\d+)$/i);
    const name = (times ? times[1] : part).trim().toLowerCase();
    const pattern = file.patterns.find((one) => { return one.name.toLowerCase() === name; });
    if (pattern && targets.length === 0) { patterns.push({ pattern, times: times ? Number(times[2]) : 1 }); continue; }
    if (patterns.length === 0) {
      const guess = closest(name, file.patterns.map((one) => { return one.name.toLowerCase(); }));
      problem(part, `There’s no pattern called “${part}”.`, `Write it first, like ${part} | red . blue . |`, guess);
      return;
    }
    if (targets.length > 0) { late += gap; }
    const found = [];
    for (const one of part.split(/\s*(?:&|,|\band\b)\s*/i)) {
      const hits = findLights(one, lights);
      const word = one.trim().toLowerCase();
      if (word && !file.words.includes(word)) { file.words.push(word); }
      if (hits.length === 0) {
        const guess = closest(one.toLowerCase(), lights.flatMap((light) => { return [light.name, ...(light.also || []), ...(light.groups || [])]; }).map((n) => { return n.toLowerCase(); }));
        problem(one, `There’s no light called “${one}”.`, `Your lights here: ${lights.map((light) => { return light.name; }).join(', ')}.`, guess);
      }
      found.push(...hits);
    }
    if (found.length) { targets.push({ lights: [...new Set(found)], late, words: part }); }
  }
  if (patterns.length && targets.length) {
    const beats = patterns.reduce((sum, one) => { return sum + one.pattern.beats * one.times; }, 0);
    file.wires.push({ line, patterns, targets, beats });
  }
}

export function findLights(words, lights) {
  const name = words.trim().toLowerCase();
  if (['everything', 'all', 'every light'].includes(name)) { return lights.map((light) => { return light.id; }); }
  const is = (other) => { return other.toLowerCase() === name; };
  const exact = lights.filter((light) => { return is(light.name) || (light.also || []).some(is) || (light.groups || []).some(is); });
  if (exact.length) { return exact.map((light) => { return light.id; }); }
  const starts = name.length > 1 ? lights.filter((light) => { return light.name.toLowerCase().startsWith(name); }) : [];
  return starts.length === 1 ? [starts[0].id] : [];
}

/* Read a groove for a particular room. Words that don't match anything there take
   turns on the lights that are left over, so any groove can play in any room.
   A word that's nearly the name of a light is a typo, and gets pointed out instead. */
export function readForRoom(text, lights) {
  const file = readGroove(text, lights);
  const names = lights.flatMap((light) => { return [light.name, ...(light.groups || [])]; }).map((name) => { return name.toLowerCase(); });
  const lost = file.words.filter((word) => { return findLights(word, lights).length === 0 && !closest(word, names); });
  const taken = file.words.flatMap((word) => { return findLights(word, lights); });
  const free = lights.filter((light) => { return !taken.includes(light.id); });
  if (lost.length === 0 || free.length === 0) { return file; }
  const cast = lights.map((light) => { return { ...light, also: [...(light.also || [])] }; });
  for (let i = 0; i < Math.max(lost.length, free.length); i += 1) {
    cast.find((light) => { return light.id === free[i % free.length].id; }).also.push(lost[i % lost.length]);
  }
  return readGroove(text, cast);
}


/* =====================================================================
   PLAYING
   ===================================================================== */

// The same "random" number every time for the same spot, so a loop can be drawn before it plays.
function chance(seed, loop, index) {
  const n = Math.sin((seed + 1) * 127.1 + loop * 311.7 + index * 74.7) * 43758.5453;
  return n - Math.floor(n);
}

export const DARK = { rgb: [255, 255, 255], level: 0 };

function blend(a, b, f) {
  const from = a.level === 0 ? { rgb: b.rgb, level: 0 } : a;
  const to = b.level === 0 ? { rgb: a.rgb, level: 0 } : b;
  return { rgb: from.rgb.map((n, i) => { return between(n, to.rgb[i], f); }), level: between(from.level, to.level, f) };
}

function seedOf(pattern) { return [...pattern.name].reduce((sum, c) => { return (sum * 31 + c.charCodeAt(0)) % 9973; }, 7); }

// What cell number i leaves behind once it has started.
function settled(pattern, i, loop, depth = 0) {
  const { cells } = pattern;
  if (!cells.length || depth > cells.length) { return DARK; }
  const index = ((i % cells.length) + cells.length) % cells.length;
  const round = loop + Math.floor(i / cells.length);
  const cell = cells[index];
  const skipped = cell.maybe && chance(seedOf(pattern), round, index) < 0.5;
  if (cell.type === 'color' && !skipped) { return cell.color; }
  if (cell.type === 'dark') { return DARK; }
  if (cell.type === 'any' && !skipped && pattern.palette.length) {
    return pattern.palette[Math.floor(chance(seedOf(pattern) + 5, round, index) * pattern.palette.length)];
  }
  return settled(pattern, i - 1, loop, depth + 1);
}

// The color of a pattern at a moment, counted in beats.
export function colorAt(pattern, beat) {
  const { cells, beats } = pattern;
  if (!beats) { return DARK; }
  const loop = Math.floor(beat / beats);
  const local = beat - loop * beats;
  let index = cells.length - 1;
  while (index > 0 && cells[index].at > local + 1e-9) { index -= 1; }
  if (cells[index].type !== 'fade') { return settled(pattern, index, loop); }

  let first = index;
  let last = index;
  while (cells[first - 1] && cells[first - 1].type === 'fade') { first -= 1; }
  while (cells[last + 1] && cells[last + 1].type === 'fade') { last += 1; }
  const begins = cells[first].at;
  const ends = cells[last].at + cells[last].beats;
  return blend(settled(pattern, first - 1, loop), settled(pattern, last + 1, loop), (local - begins) / (ends - begins));
}

// Several patterns in a row on one wire: find the one that's playing.
function wireAt(wire, beat) {
  const loop = Math.floor(beat / wire.beats);
  let local = beat - loop * wire.beats;
  for (const { pattern, times } of wire.patterns) {
    const length = pattern.beats * times;
    if (local < length) { return colorAt(pattern, local + loop * length); }
    local -= length;
  }
  return DARK;
}

// The color of every connected light at a moment. Later lines win, like later notes on a page.
export function lightsAt(file, beat) {
  const now = {};
  for (const wire of file.wires) {
    if (!wire.beats) { continue; }
    for (const { lights, late } of wire.targets) {
      for (const id of lights) { now[id] = beat - late < 0 ? DARK : wireAt(wire, beat - late); }
    }
  }
  return now;
}

// Swap colors in order: the first for the first, the second for the second. Brightness stays.
export function wearTheme(file, theme) {
  if (!theme || !theme.colors.length) { return file; }
  file.colors.forEach((color, i) => { color.rgb = theme.colors[i % theme.colors.length].rgb; });
  return file;
}

// A theme is a list of colors, one per line. Giving one a name of its own is fine too.
export function readTheme(text) {
  const theme = { title: '', colors: [] };
  for (const raw of text.split('\n')) {
    const cut = noteStart(raw);
    const words = (cut < 0 ? raw : raw.slice(0, cut)).trim();
    const header = words.match(/^theme\s+(.+)$/i);
    if (header) { theme.title = theme.title || header[1]; continue; }
    const color = words && readColor(words.slice(words.indexOf('=') + 1));
    if (color) { theme.colors.push(color); }
  }
  return theme;
}

// The longest loop, so a picture of the groove can show all of it.
export function lengthOf(file) { return Math.max(1, ...file.wires.map((wire) => { return wire.beats; })); }
