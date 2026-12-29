// Grooves and themes: the library, and the page where you write one.
import { Component, html } from '../vendor/preact.js';
import { DARK, ARROW, colorAt, noteStart, readColor, readTheme } from './core.js';
import { css, squaresOf } from './draw.js';
import { Bars, CodeBox, Cover, Hint, Icon, Remove, typed } from './parts.js';
import { Scene } from './room.js';

const speedOf = (file) => { return file.over ? `once, ${file.over >= 90 ? `${Math.round(file.over / 60)} min` : `${file.over} seconds`}` : `tempo ${file.tempo}`; };

/* ---------- The library ---------- */

export function Library({ app }) {
  const { files } = app.state;
  const { room } = app;
  const file = app.playing(room);
  const wearing = file && app.theme(room.theme || file.theme);

  const wear = async (theme) => {
    if (!room || !room.groove) { app.say('Play a groove first.', 'Then put a theme on it.'); return; }
    app.write(room.groove, setLine(app.text(room.groove), 'theme', wearing && wearing.id === theme.id ? null : theme.title));
    if (room.theme) { app.ask({ in: `room:${room.id}`, theme: '' }); }
  };
  const newTheme = async () => {
    const taken = files.themes.map((one) => { return one.id; });
    let id = 'my-theme';
    for (let n = 2; taken.includes(id); n += 1) { id = `my-theme-${n}`; }
    const made = await app.send('PUT', `files/themes/${id}`, 'theme My theme\n\ncoral\ngold\nmint\n');
    if (made) { app.go(`/themes/${id}`); }
  };

  return html`
    <div class="head"><h1>Grooves</h1></div>
    <div class="page">
      <div class="grid">${files.grooves.map(({ id }) => {
        const text = app.text(id);
        const one = app.read(text, room);
        const name = one.title || id;
        return html`<div class="tile" key=${id}>
          <button type="button" class="cover px" aria-pressed=${String(Boolean(room) && room.groove === id)} aria-label=${`Play ${name}`} onClick=${() => { app.play(id); }}><${Cover} shapes=${app.cover(text)} /></button>
          <div class="under"><div><b>${name}</b><div class="soft">${speedOf(one)}</div></div><button type="button" class="round" aria-label=${`Edit ${name}`} onClick=${() => { app.edit(id); }}><${Icon} name="pen" /></button></div>
        </div>`;
      })}</div>
      <div class="stack">
        <h2>Write a new one</h2>
        <div class="starts">
          ${files.templates.map(({ id, text }) => {
            const [, name, says] = text.match(/^#\s*([^:\n]+):\s*(.+)$/m) || [null, id, ''];
            return html`<button type="button" class="start" key=${id} onClick=${() => { app.create(id); }}><span class="cover px"><${Cover} shapes=${app.cover(text)} /></span><span><b>${name}</b><span class="soft">${says && says[0].toUpperCase() + says.slice(1)}</span></span></button>`;
          })}
          <button type="button" class="start" onClick=${() => { app.create(); }}><span class="cover px"><${Cover} /></span><span><b>Blank</b><span class="soft">Start from almost nothing</span></span></button>
        </div>
      </div>
      <div class="stack">
        <div class="row-head"><div><h2>Themes</h2><p class="soft">${file ? `Put one on ${file.title}. The colors swap, the rhythm stays.` : 'Play a groove, then put a theme on it.'}</p></div><button type="button" class="link" onClick=${newTheme}>New theme</button></div>
        <div class="themes">${app.themes.map((theme) => {
          return html`<div class="theme" key=${theme.id} aria-pressed=${String(Boolean(wearing) && wearing.id === theme.id)}>
            <button type="button" class="take" aria-label=${`Put ${theme.title || theme.id} on`} aria-pressed=${String(Boolean(wearing) && wearing.id === theme.id)} onClick=${() => { wear(theme); }}><${Bars} colors=${theme.colors} /></button>
            <span class="under"><span>${theme.title || theme.id}</span><button type="button" class="round" aria-label=${`Edit ${theme.title || theme.id}`} onClick=${() => { app.go(`/themes/${encodeURIComponent(theme.id)}`); }}><${Icon} name="pen" /></button></span>
          </div>`;
        })}</div>
      </div>
    </div>`;
}

/* ---------- Text ---------- */

// Change, add or take out a line such as "tempo 80". The first line is the title.
export function setLine(text, word, value) {
  const [first, ...rest] = text.split('\n');
  const at = rest.findIndex((line) => { return new RegExp(`^\\s*${word}\\b(?!\\s*[|:=])`, 'i').test(line); });
  if (at >= 0) { rest.splice(at, 1, ...(value === null ? [] : [`${word} ${value}`])); } else if (value !== null) { rest.unshift(`${word} ${value}`); }
  return [first, ...rest].join('\n');
}

// Split a line of a groove into colored words, for the layer behind the text box.
function paintLine(line, file) {
  const { raw } = line;
  const parts = [];
  const add = (from, to, cls, extra = {}) => { if (to > from) { parts.push({ key: from, text: raw.slice(from, to), cls, ...extra }); } };
  const body = line.note >= 0 ? line.note : raw.length;
  const color = file.colors.find((one) => { return one.line === line.number; });
  const at = file.patterns.findIndex((one) => { return one.line === line.number; });

  if (line.type === 'header' || line.type === 'setting') {
    const word = raw.search(/\S/) + raw.trim().split(/\s+/)[0].length;
    add(0, word, 'kw');
    add(word, body, line.type === 'header' ? 'nm' : '');
  } else if (line.type === 'color') {
    const equals = raw.indexOf('=');
    add(0, equals, 'nm');
    add(equals, equals + 1, 'pun');
    add(equals + 1, body, '');
  } else if (at >= 0) {
    const pattern = file.patterns[at];
    let done = raw.search(/[|:]/);
    add(0, done, 'nm');
    pattern.cells.forEach((cell, i) => {
      const from = cell.from - line.start;
      const to = cell.to - line.start;
      const shade = cell.type === 'color' ? css(cell.color.rgb) : null;
      add(done, from, 'pun');
      add(from, to, cell.lost ? 'oops' : shade ? 'cell' : 'rest', { k: shade, cell: `${at}-${i}` });
      done = to;
    });
    add(done, body, 'pun');
  } else if (line.type === 'wire') {
    paintArrows(raw.slice(0, body), add);
  } else {
    add(0, body, line.type === 'lost' ? 'oops' : '');
  }
  add(body, raw.length, 'note');

  const problem = file.problems.find((one) => { return one.line === line.number; });
  if (problem && line.type !== 'lost') {
    for (const part of parts) { if (part.key < problem.to && part.key + part.text.length > problem.from && part.text.trim() && !part.cls.includes('pun')) { part.cls = 'oops'; } }
  }
  return { key: line.number, parts, mark: color ? css(color.rgb) : null };
}

function paintArrows(body, add) {
  let done = 0;
  for (const arrow of body.matchAll(new RegExp(`${ARROW.source}|&`, 'g'))) {
    const words = arrow[0];
    const from = arrow.index + words.search(/\S/);
    add(done, from, 'nm');
    add(from, from + words.trim().length, 'pun');
    done = from + words.trim().length;
  }
  add(done, body.length, 'nm');
}

// The other kinds of files share the same marks, so one painter does for all of them.
export function paintPlain(text) {
  return text.split('\n').map((raw, key) => {
    const parts = [];
    const add = (from, to, cls) => { if (to > from) { parts.push({ key: from, text: raw.slice(from, to), cls }); } };
    const cut = noteStart(raw);
    const body = cut < 0 ? raw.length : cut;
    const line = raw.slice(0, body);
    const head = line.match(/^\s*(profile|theme|room|wall|place|bright|fade|in)\b(?!\s*=)/i);
    const equals = line.indexOf('=');
    let mark = null;
    if (head) { add(0, head[0].length, 'kw'); add(head[0].length, body, 'nm'); } else if (ARROW.test(line)) { paintArrows(line, add); } else if (equals >= 0) {
      add(0, equals, 'nm');
      add(equals, equals + 1, 'pun');
      add(equals + 1, body, '');
      mark = readColor(line.slice(equals + 1));
    } else {
      add(0, body, '');
      mark = line.trim() ? readColor(line) : null;
    }
    add(body, raw.length, 'note');
    return { key, parts, mark: mark ? css(mark.rgb) : null };
  });
}

/* ---------- Writing a groove ---------- */

const MARKS = [
  ['= ', '=', 'name a color'], ['~ ', '~', 'fade to the next'], ['| ', '|', 'write a pattern'], ['. ', '.', 'go dark'],
  ['--> ', '-->', 'connect to a light'], ['- ', '-', 'hold'], ['& ', '&', 'both at once'], ['? ', '?', 'maybe'],
];

export class Editor extends Component {
  setBox = (element) => { this.box = element; };

  componentDidUpdate() {
    if (this.caret !== undefined && this.box) {
      this.box.setSelectionRange(this.caret, this.caret);
      this.caret = undefined;
    }
  }

  get id() { return this.props.app.state.id; }

  get text() { return this.props.app.text(this.id); }

  write(text, caret) {
    this.caret = caret;
    this.props.app.write(this.id, text);
  }

  insert(piece) {
    const { text, box } = this;
    const at = box ? box.selectionStart : text.length;
    const space = at > 0 && !/\s/.test(text[at - 1]) && piece !== '? ' ? ' ' : '';
    this.write(`${text.slice(0, at)}${space}${piece}${text.slice(at)}`, at + space.length + piece.length);
    if (box) { box.focus(); }
  }

  // Tapping a beat swaps its color in the text, and keeps the columns lined up.
  tapBeat(file, cell) {
    const { text } = this;
    const names = [...file.colors.map((color) => { return color.name; }), '.'];
    const next = names[(names.indexOf(cell.text.replace('?', '')) + 1) % names.length];
    const room = cell.to - cell.from;
    let after = text.slice(cell.to);
    let word = next.padEnd(room);
    for (let extra = next.length - room; extra > 0 && after.startsWith('  '); extra -= 1) { after = after.slice(1); }
    if (!after || after[0] === '\n') { word = word.trimEnd(); }
    this.write(text.slice(0, cell.from) + word + after);
  }

  fix(problem) {
    const lines = this.text.split('\n');
    lines[problem.line] = lines[problem.line].slice(0, problem.from) + problem.fix + lines[problem.line].slice(problem.to);
    this.write(lines.join('\n'));
  }

  async remove() {
    const { app } = this.props;
    if (await app.send('DELETE', `files/grooves/${this.id}`)) { app.go('/grooves'); }
  }

  render({ app }) {
    const { text, id } = this;
    const { room } = app;
    const { narrow } = app.state;
    if (text === null && [...app.moved.values()].includes(id)) { return null; }
    if (text === null) { return html`<div class="head"><h1>That groove is gone</h1></div><div class="page"><button type="button" class="solid" style="justify-self: start" onClick=${() => { app.go('/grooves'); }}>See the others</button></div>`; }
    const file = app.read(text, room);
    const theme = app.theme(file.theme);
    const tempo = (by) => { return () => { this.write(setLine(text, 'tempo', Math.min(240, Math.max(10, Math.round(file.tempo / 10) * 10 + by)))); }; };
    // Keep the keyboard up on a phone: a tap on these doesn't take the text box out of focus.
    const stay = (event) => { event.preventDefault(); };
    const words = ['-->', '|', '~', '.', '-', '?', '='].map((label) => { return MARKS.find((mark) => { return mark[1] === label; }); });

    return html`
      <div class="head" style="justify-content: flex-start">
        <button type="button" class="round" aria-label="Back to grooves" onClick=${() => { app.go('/grooves'); }} style="margin-left: -12px"><${Icon} name="back" /></button>
        <div class="text"><h1>${file.title || 'Untitled'}</h1><p class="soft">grooves/${id}.groove, ${app.state.drafts[id] === undefined ? 'saved' : app.state.online ? 'saving' : 'not saved yet'}</p></div>
      </div>
      <div class="edit">
        <div class="stack">
          <${CodeBox} label=${`${id}.groove`} text=${text} box=${this.setBox} lines=${file.lines.map((line) => { return paintLine(line, file); })} type=${(element, before) => { const now = typed(element, before); this.write(now.text, now.caret); }} />
          <div class="helpers" aria-label="Quick keys" onPointerDown=${stay}>
            ${words.map(([piece, label, says]) => { return html`<button type="button" key=${label} aria-label=${says} onClick=${() => { this.insert(piece); }}>${label}</button>`; })}
            ${file.colors.map((color) => { return html`<button type="button" key=${`c-${color.name}`} aria-label=${`Add ${color.name}`} onClick=${() => { this.insert(`${color.name} `); }}><i style=${`background: ${css(color.rgb)}`}></i>${color.name}</button>`; })}
          </div>
          <div class="marks" onPointerDown=${stay}>${MARKS.map(([piece, label, says]) => { return html`<button type="button" key=${label} onClick=${() => { this.insert(piece); }}><b>${label}</b>${says}</button>`; })}</div>
          ${file.problems.slice(0, 2).map((problem, i) => { return html`<${Hint} key=${i} problem=${problem} line=${problem.line} fix=${problem.fix ? () => { this.fix(problem); } : null} />`; })}
        </div>
        <div class="stack" style="gap: 18px">
          <div class="setup">
            <div class="tempo">${file.over
              ? html`<span style="padding: 9px 14px">Plays ${speedOf(file)}</span>`
              : html`<button type="button" aria-label="Slower" onClick=${tempo(-10)}><${Icon} name="minus" /></button><span>Tempo ${file.tempo}</span><button type="button" aria-label="Faster" onClick=${tempo(10)}><${Icon} name="plus" /></button>`}</div>
            <label class="choose"><${Bars} colors=${(theme ? theme.colors : file.colors).slice(0, 4)} /><span>${theme ? theme.title : 'Its own colors'}</span>
              <select aria-label="Theme" value=${theme ? theme.title : ''} onChange=${(event) => { this.write(setLine(text, 'theme', event.target.value || null)); }}><option value="">Its own colors</option>${app.themes.map((one) => { return html`<option key=${one.id} value=${one.title}>${one.title}</option>`; })}</select></label>
          </div>
          <${Picture} app=${app} file=${file} room=${room} tap=${(cell) => { this.tapBeat(file, cell); }} />
          ${room && html`<${Scene} view=${app.view(app.layout(room), narrow ? 1.42 : 1.92)} />`}
          <${Remove} label="Remove this groove" sure=${`Remove ${file.title || 'it'}`} go=${() => { this.remove(); }} />
        </div>
      </div>`;
  }
}

// The picture beside the text: patterns on the left, lights on the right, wires between.
function Picture({ app, file, room, tap }) {
  const TALL = 88;
  const ROW = 74;
  const lights = room && room.lights.length ? app.lightsIn(room) : [{ id: 'one', name: 'Headboard' }, { id: 'two', name: 'Left' }, { id: 'three', name: 'Right' }];
  const notes = {};
  const wires = [];
  for (const wire of file.wires) {
    for (const { pattern } of wire.patterns) {
      const p = file.patterns.indexOf(pattern);
      for (const { lights: ids, late } of wire.targets) {
        for (const id of ids) {
          const from = p * TALL + 53;
          const to = lights.findIndex((light) => { return light.id === id; }) * ROW + 31;
          wires.push({ key: `${p}-${id}-${wires.length}`, d: `M0 ${from}C55 ${from} 45 ${to} 100 ${to}`, p });
          notes[id] = late === 0 ? 'on the beat' : `${late === 0.5 ? 'half a beat' : late === 1 ? '1 beat' : `${late} beats`} later`;
        }
      }
    }
  }
  const height = Math.max(file.patterns.length * TALL, lights.length * ROW);
  return html`<div class="patch">
    <div>${file.patterns.map((pattern, p) => { return html`<${Clip} key=${p} pattern=${pattern} at=${p} narrow=${app.state.narrow} tap=${tap} />`; })}</div>
    <svg class="wires" viewBox=${`0 0 100 ${height}`} preserveAspectRatio="none" style=${`height: ${height}px`} aria-hidden="true">
      ${wires.map((wire) => { return html`<path key=${`a${wire.key}`} d=${wire.d} style="stroke: var(--line)" />`; })}
      ${wires.map((wire) => { return html`<path key=${`b${wire.key}`} d=${wire.d} style=${`stroke: var(--p-${wire.p}); opacity: var(--q-${wire.p}, 0)`} />`; })}
    </svg>
    <div class="ends">${lights.map((light) => {
      return html`<div class="end" key=${light.id}><div><b>${light.name}</b><span class="tape" aria-hidden="true"><i style=${`--c: var(--c-${light.id}, #fff); --a: ${notes[light.id] ? `var(--a-${light.id}, 0)` : 0}`}></i></span><span class="soft">${notes[light.id] || 'not connected'}</span></div></div>`;
    })}</div>
  </div>`;
}

function Clip({ pattern, at, narrow, tap }) {
  const beats = Math.max(1, pattern.beats);
  const each = Math.max(1, Math.floor((narrow ? 18 : 36) / beats));
  const wide = beats * each;
  const squares = Array.from({ length: wide }, (_, x) => {
    const beat = (x + 0.5) / each;
    const color = pattern.beats ? colorAt(pattern, beat) : DARK;
    const lit = color.level <= 0 ? 0 : Math.max(1, Math.round(color.level * 5));
    const cell = [...pattern.cells].reverse().find((one) => { return one.at <= beat; });
    const fade = cell && (cell.maybe || cell.type === 'any') ? 0.55 : 1;
    return Array.from({ length: 5 }, (__, y) => { return 5 - y <= lit ? { x, y, fill: css(color.rgb), fade } : { x, y, fill: 'var(--unlit)' }; });
  }).flat();
  return html`<div class="plays">
    <b>${pattern.name}</b>
    <div class="clip">
      <svg viewBox=${`0 0 ${wide * 11 - 2} 53`} preserveAspectRatio="none" aria-hidden="true">${squaresOf(squares).map((shape) => { return html`<path key=${shape.key} d=${shape.d} style=${`fill: ${shape.fill}; opacity: ${shape.fade}`} />`; })}</svg>
      <div class="taps" style=${`--b: ${beats}`}>${pattern.cells.filter((cell) => { return cell.beats === 1; }).map((cell) => { return html`<button type="button" key=${cell.from} style=${`grid-column: ${cell.at + 1}`} aria-label=${`Beat ${cell.at + 1} of ${pattern.name}: ${cell.text}. Change it`} onClick=${() => { tap(cell); }}></button>`; })}</div>
      <div class="playhead" style=${`--at: var(--h-${at}, 0)`}></div>
    </div>
  </div>`;
}

/* ---------- Writing a theme ---------- */

export class ThemeEditor extends Component {
  state = { draft: null };

  write(text) {
    const { app } = this.props;
    this.setState({ draft: text });
    app.server.stream('theme', 'PUT', `files/themes/${app.state.id}`, text).catch((problem) => { app.say(problem.message, problem.hint); });
  }

  render({ app }, { draft }) {
    const { id, files } = app.state;
    const file = files.themes.find((one) => { return one.id === id; });
    const text = draft === null ? (file ? file.text : '') : draft;
    const theme = readTheme(text);
    const remove = async () => { if (await app.send('DELETE', `files/themes/${id}`)) { app.go('/grooves'); } };
    return html`
      <div class="head" style="justify-content: flex-start">
        <button type="button" class="round" aria-label="Back to grooves" onClick=${() => { app.go('/grooves'); }} style="margin-left: -12px"><${Icon} name="back" /></button>
        <div class="text"><h1>${theme.title || 'Untitled'}</h1><p class="soft">themes/${id}.theme</p></div>
      </div>
      <div class="edit">
        <div class="stack">
          <${CodeBox} label=${`${id}.theme`} text=${text} lines=${paintPlain(text)} type=${(element, before) => { this.write(typed(element, before).text); }} />
          <p class="soft">One color on each line: a name like orange, a code like #ff8800, or a warmth like 2700K. The first one takes the place of a groove’s first color, and so on.</p>
        </div>
        <div class="stack" style="gap: 18px"><div class="swatches">${theme.colors.map((color, i) => { return html`<i key=${i} style=${`background: ${css(color.rgb)}`}></i>`; })}</div><${Remove} label="Remove this theme" sure=${`Remove ${theme.title || 'it'}`} go=${remove} /></div>
      </div>`;
  }
}
