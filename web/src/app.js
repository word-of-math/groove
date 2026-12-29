/* The app: which screen is open, what the server said last, and painting the lights.

   Screens are functions that get the app and give back what to show. The colors of the lights
   change many times a second, so they skip all that: tick() works them out from the same groove
   the server is playing and writes them into CSS variables. */
import { Component, html, render } from '../vendor/preact.js';
import { DARK, colorAt, findLights, lengthOf, lightsAt, readForRoom, readTheme, toRgb, wearTheme } from './core.js';
import { ICONS, WHITE, clamp, coverOf, css, fieldColor, glowOf, mix, spotOf } from './draw.js';
import { Editor, Library, ThemeEditor } from './edit.js';
import { Home } from './home.js';
import { Lights } from './lights.js';
import { Cover, Icon } from './parts.js';
import { LAYOUTS, readRoom, viewOf, withIds, writeRoom } from './pieces.js';
import { Arrange, Ghost, Layouts } from './room.js';
import { Schedule } from './schedule.js';
import { Server } from './server.js';

const SCREENS = [
  [/^\/rooms\/([^/]+)\/arrange$/, 'arrange'], [/^\/rooms\/([^/]+)$/, 'home'], [/^\/new-room$/, 'start'],
  [/^\/grooves\/([^/]+)$/, 'edit'], [/^\/grooves$/, 'grooves'], [/^\/themes\/([^/]+)$/, 'theme'],
  [/^\/schedule$/, 'schedule'], [/^\/lights$/, 'lights'], [/^/, 'home'],
];
const VIEWS = { home: Home, grooves: Library, edit: Editor, theme: ThemeEditor, schedule: Schedule, lights: Lights, start: Layouts, arrange: Arrange };

// For words in grooves when a room has no lights yet, and for the pictures on the covers.
const STAND_INS = [{ id: 'one', name: 'Headboard' }, { id: 'two', name: 'Left' }, { id: 'three', name: 'Right' }];

const toHex = (rgb) => { return `#${rgb.map((n) => { return Math.round(clamp(n, 0, 255)).toString(16).padStart(2, '0'); }).join('')}`; };
const slug = (name) => { return name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, ''); };

class App extends Component {
  constructor(props) {
    super(props);
    this.moved = new Map();
    const path = this.readPath();
    this.state = { ...path, live: null, files: null, online: true, room: ['home', 'arrange'].includes(path.screen) ? path.id : null, picked: {}, drafts: {}, plan: null, chosen: null, shown: 'All', ghost: null, guide: null, toast: null, narrow: false };
    this.kept = new Map();
    this.mine = new Map();
    this.spots = new Map();
    this.heard = performance.now();
    this.setRoot = (element) => { this.root = element; };
  }

  readPath() {
    const [path, screen] = SCREENS.find(([pattern]) => { return pattern.test(window.location.pathname); });
    const id = decodeURIComponent(window.location.pathname.match(path)[1] || '');
    // A file that was just renamed can still be asked for by its old name.
    const { files } = this.state || {};
    const moved = files && !Object.values(files).some((list) => { return Array.isArray(list) && list.some((one) => { return one.id === id; }); }) ? this.moved.get(id) : null;
    return { screen, id: moved || id || null };
  }

  go(path, replace = false) {
    if (path !== window.location.pathname) { window.history[replace ? 'replaceState' : 'pushState'](null, '', path); }
    this.arrive();
  }

  arrive() {
    const before = this.state;
    const now = this.readPath();
    this.setState({ ...now, chosen: null, guide: null, plan: now.screen === 'arrange' ? before.plan : null });
    if (now.screen === 'home' || now.screen === 'arrange') { this.remember(now.id); }
    if (before.screen !== now.screen || before.id !== now.id) { this.fresh = true; }
    this.leave(before, now);
  }

  // A file is named after its title. That's put right once someone is done changing it.
  async leave(before, now) {
    const folder = { edit: 'grooves', theme: 'themes', arrange: 'rooms' }[before.screen];
    if (!folder || (before.screen === now.screen && before.id === now.id)) { return; }
    const key = { grooves: `groove ${before.id}`, themes: 'theme', rooms: `room ${before.id}` }[folder];
    await this.server.settled(key);
    try {
      const { id } = await this.server.send('POST', `files/${folder}/${before.id}/tidy`);
      if (id === before.id) { return; }
      this.moved.set(before.id, id);
      await this.until(({ files }) => { return files[folder].some((one) => { return one.id === id; }); });
      if (folder === 'rooms' && this.state.room === before.id) { this.remember(id); }
      const path = window.location.pathname.replace(encodeURIComponent(before.id), encodeURIComponent(id));
      if (path !== window.location.pathname) { this.go(path, true); }
    } catch { /* The name stays as it was, and nothing depends on it. */ }
  }

  componentDidMount() {
    this.wide = window.matchMedia('(max-width: 859px)');
    this.still = window.matchMedia('(prefers-reduced-motion: reduce)');
    const fit = () => { this.setState({ narrow: this.wide.matches }); };
    this.wide.addEventListener('change', fit);
    fit();
    window.addEventListener('popstate', () => { this.arrive(); });
    this.server = new Server((news) => { this.hear(news); });
    this.last = 0;
    const loop = (time) => {
      if (time - this.last > 60) { this.last = time; this.tick(); }
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  }

  componentDidUpdate() {
    if (this.fresh && this.root) {
      this.fresh = false;
      const main = this.root.querySelector('.main');
      if (main) { main.scrollTop = 0; }
    }
    this.tick();
  }

  hear({ online, live, files }) {
    if (live) { this.heard = performance.now(); }
    if (files) { this.kept.clear(); }
    this.setState((state) => { return { online, live: live || state.live, files: files || state.files }; });
  }

  // Ask the server for something, and show it if that doesn't work out.
  async send(method, path, body) {
    try {
      return await this.server.send(method, path, body);
    } catch (problem) {
      this.say(problem.message, problem.hint);
      return null;
    }
  }

  ask(what) { return this.send('POST', 'ask', what); }

  // Wait until the server's news makes something true, but not forever.
  async until(check) {
    for (let i = 0; i < 40 && !check(this.state); i += 1) { await new Promise((done) => { setTimeout(done, 50); }); }
  }

  say(message, hint = '') {
    clearTimeout(this.hush);
    this.setState({ toast: { message, hint } });
    this.hush = setTimeout(() => { this.setState({ toast: null }); }, 5000);
  }

  /* ---------- Rooms and lights ---------- */

  remember(id) {
    if (!id) { return; }
    this.setState({ room: id });
    try { window.localStorage.setItem('room', id); } catch { /* Only a convenience. */ }
  }

  // The room that's open, or the one from last time, or the first with a light in it.
  get room() {
    const { rooms } = this.state.live;
    let last = this.state.room;
    if (!last) { try { last = window.localStorage.getItem('room'); } catch { last = null; } }
    return rooms.find((room) => { return room.id === last; }) || rooms.find((room) => { return room.lights.length > 0; }) || rooms[0];
  }

  // Changes show right away, without waiting for the server to say them back.
  touch(id, changes) {
    this.mine.set(id, { changes: { ...(this.mine.get(id) || {}).changes, ...changes }, until: performance.now() + 900 });
    this.forceUpdate();
  }

  touched(id, thing) {
    const mine = this.mine.get(id);
    if (mine && mine.until < performance.now()) { this.mine.delete(id); return thing; }
    return mine ? { ...thing, ...mine.changes } : thing;
  }

  light(id) { return this.touched(id, this.state.live.lights.find((light) => { return light.id === id; })); }

  lightsIn(room) { return room ? room.lights.map((id) => { return this.light(id); }).filter((light) => { return light && light.name; }) : []; }

  // The lights of a room with every word a groove can use for them, like the server does it.
  names(room) {
    const groups = this.state.files.groups;
    return this.lightsIn(room).map((light) => {
      return { id: light.id, name: light.name, groups: [room.name, ...groups.filter(([, ids]) => { return ids.includes(light.id); }).map(([name]) => { return name; })] };
    });
  }

  changeLight(id, changes, ask) {
    this.touch(id, changes);
    this.server.stream(`light ${id}`, 'POST', 'ask', { in: `light:${id}`, ...ask }).catch((problem) => { this.say(problem.message, problem.hint); });
  }

  // Where a light's color is in the color field. The spot someone just touched wins.
  spot(light) {
    const kept = this.spots.get(light.id);
    if (kept && kept.color === light.color) { return kept.spot; }
    const spot = spotOf(toRgb(light.color.slice(1)));
    this.spots.set(light.id, { color: light.color, spot });
    return spot;
  }

  setSpot(light, spot) {
    const color = toHex(fieldColor(spot));
    this.spots.set(light.id, { color, spot });
    this.changeLight(light.id, { on: true, color, byHand: Boolean(this.playing(this.room)) }, { color });
  }

  /* ---------- Grooves ---------- */

  text(id) {
    const { drafts, files } = this.state;
    const file = files.grooves.find((one) => { return one.id === id; });
    return drafts[id] !== undefined ? drafts[id] : file ? file.text : null;
  }

  theme(name) {
    const wanted = (name || '').toLowerCase();
    return wanted ? this.themes.find((theme) => { return theme.id === wanted || theme.id === slug(wanted) || theme.title.toLowerCase() === wanted; }) : null;
  }

  get themes() { return this.keep('themes', () => { return this.state.files.themes.map(({ id, text }) => { return { id, ...readTheme(text) }; }); }); }

  // Work something out once, until the files change.
  keep(key, make) {
    if (!this.kept.has(key)) {
      if (this.kept.size > 200) { this.kept.clear(); }
      this.kept.set(key, make());
    }
    return this.kept.get(key);
  }

  // Read a groove for a room, wearing its theme.
  read(text, room, theme) {
    const names = room && room.lights.length ? this.names(room) : STAND_INS;
    return this.keep(`${JSON.stringify(names)} ${theme}\n${text}`, () => {
      const file = readForRoom(text, names);
      return wearTheme(file, this.theme(theme || file.theme));
    });
  }

  playing(room) {
    const text = room && room.groove ? this.text(room.groove) : null;
    return text === null ? null : this.read(text, room, room.theme);
  }

  cover(text) {
    return this.keep(`cover\n${text}`, () => { return coverOf(this.read(text, null), STAND_INS.map((one) => { return one.id; })); });
  }

  // How far along a room is, in beats, a moment after the server said so.
  beatOf(room, file) {
    const passed = (performance.now() - this.heard) / 1000;
    const beats = lengthOf(file);
    const beat = room.beat + (room.playing ? passed * (file.over === null ? file.tempo / 60 : beats / Math.max(0.1, file.over)) : 0);
    return file.once ? Math.min(beat, beats - 0.001) : beat;
  }

  play(id, room = this.room) {
    if (!room) { return; }
    if (!room.lights.length) { this.say(`${room.name} has no lights yet.`, 'Add one first, then it can play.'); return; }
    this.ask({ in: `room:${room.id}`, play: id });
  }

  edit(id) {
    const { room } = this;
    if (room && room.lights.length && room.groove !== id) { this.play(id, room); }
    this.go(`/grooves/${encodeURIComponent(id)}`);
  }

  skip(by) {
    const { room } = this;
    const ids = this.state.files.grooves.map((groove) => { return groove.id; });
    const next = ids[(ids.indexOf(room.groove) + by + ids.length) % ids.length];
    this.play(next);
    if (this.state.screen === 'edit') { this.go(`/grooves/${encodeURIComponent(next)}`, true); }
  }

  // Typing plays right away. The server saves it, and the lights follow.
  write(id, text) {
    this.setState(({ drafts }) => { return { drafts: { ...drafts, [id]: text } }; });
    this.server.stream(`groove ${id}`, 'PUT', `files/grooves/${id}`, text).then(() => {
      setTimeout(() => {
        this.setState(({ drafts, files }) => {
          const file = files.grooves.find((one) => { return one.id === id; });
          if (!file || file.text !== drafts[id]) { return null; }
          const { [id]: saved, ...rest } = drafts;
          return { drafts: rest };
        });
      }, 400);
    }).catch((problem) => { this.say(problem.message, 'What you wrote is still here. It’s saved with your next change.'); });
  }

  async create(template) {
    const made = await this.send('POST', 'grooves', { name: 'My groove', template });
    if (made) { this.edit(made.id); }
  }

  /* ---------- Arranging a room ---------- */

  // A room with its pieces. While someone is arranging it, their copy is the real one.
  layout(room) {
    const { plan, files } = this.state;
    if (plan && plan.id === room.id) { return plan; }
    const file = files.rooms.find((one) => { return one.id === room.id; });
    return this.keep(`room ${room.id}`, () => {
      const read = readRoom(file ? file.text : '');
      const lights = this.state.live.lights;
      const pieces = read.pieces.map((one) => {
        const [id] = one.light ? findLights(one.light, lights) : [];
        return { ...one, light: id || null };
      });
      return { ...read, id: room.id, pieces };
    });
  }

  // Keep a room as text. Lights go by their names there.
  writeLayout(plan) {
    const pieces = plan.pieces.map((one) => { return { ...one, light: one.light ? (this.light(one.light) || {}).name || null : null }; });
    return writeRoom({ ...plan, pieces });
  }

  plan(change, more = {}, save = true) {
    this.setState((state) => {
      const now = state.plan || this.layout(this.room);
      return { plan: { ...now, ...change(now) }, ...more };
    }, () => {
      const { plan } = this.state;
      if (save && plan) { this.server.stream(`room ${plan.id}`, 'PUT', `files/rooms/${plan.id}`, this.writeLayout(plan)).catch((problem) => { this.say(problem.message, problem.hint); }); }
    });
  }

  async startRoom(layout) {
    const names = this.state.live.rooms.map((room) => { return room.name.toLowerCase(); });
    const base = layout.id === 'empty' ? 'New room' : layout.name;
    let name = base;
    for (let n = 2; names.includes(name.toLowerCase()); n += 1) { name = `${base} ${n}`; }
    const id = slug(name);
    const made = await this.send('PUT', `files/rooms/${id}`, writeRoom({ title: name, wall: 0, pieces: withIds(layout.pieces) }));
    if (made) { this.go(`/rooms/${id}/arrange`); }
  }

  // The picture of a room, with every tied piece glowing in its light's color.
  view(layout, ratio, options = {}) {
    return viewOf(layout, ratio, { glow: (one) => { return one.light ? { c: `var(--c-${one.light}, #fff)`, a: `var(--a-${one.light}, 0)` } : null; }, ...options });
  }

  /* ---------- Painting ---------- */

  tick() {
    const { live, files, screen } = this.state;
    if (!this.root || !live || !files || document.hidden) { return; }
    const { style } = this.root;
    const passed = (performance.now() - this.heard) / 1000;
    const paint = (light, color, volume) => {
      let { rgb } = color;
      let level = light.on ? color.level * (light.level / 100) * volume : 0;
      if (light.fade && light.fade.passed + passed < light.fade.seconds) {
        const part = (light.fade.passed + passed) / light.fade.seconds;
        const from = light.fade.level > 0 ? toRgb(light.fade.color.slice(1)) : rgb;
        rgb = mix(from, level > 0 ? rgb : from, part);
        level = light.fade.level + (level - light.fade.level) * part;
      }
      if (light.blink !== null && light.blink + passed < 2.4) {
        rgb = WHITE;
        level = Math.floor((light.blink + passed) / 0.4) % 2 === 0 ? 1 : 0;
      }
      style.setProperty(`--c-${light.id}`, css(rgb));
      style.setProperty(`--a-${light.id}`, glowOf(level).toFixed(3));
    };
    const placed = new Set();
    for (const one of live.rooms) {
      const room = this.touched(`room ${one.id}`, one);
      const file = this.playing(room);
      const now = file ? lightsAt(file, this.beatOf(room, file)) : {};
      for (const light of this.lightsIn(room)) {
        placed.add(light.id);
        paint(light, now[light.id] && !light.byHand ? now[light.id] : { rgb: toRgb(light.color.slice(1)), level: 1 }, room.volume / 100);
      }
    }
    for (const { id } of live.lights) { if (!placed.has(id)) { paint(this.light(id), { rgb: toRgb(this.light(id).color.slice(1)), level: 1 }, 1); } }

    const { room } = this;
    if (!room) { return; }
    style.setProperty('--c-lead', room.lights.length ? `var(--c-${room.lights[0]})` : 'var(--ink)');
    const file = this.playing(room);
    this.paintBeats(file, file ? this.beatOf(room, file) : 0);
    if (screen === 'edit') { this.paintScore(room); }
  }

  paintBeats(file, beat) {
    const beats = this.root.querySelectorAll('.beats i');
    const at = file ? Math.floor(((beat % lengthOf(file)) / lengthOf(file)) * beats.length) : -1;
    beats.forEach((led, i) => { led.classList.toggle('now', i === at); });
  }

  // Light up the words that are playing, move the playheads and tint the wires.
  paintScore(room) {
    const text = this.text(this.state.id);
    if (text === null) { return; }
    const file = this.read(text, room);
    const beat = room.groove === this.state.id ? this.beatOf(room, file) : 0;
    const { style } = this.root;
    file.patterns.forEach((pattern, p) => {
      if (!pattern.beats) { return; }
      const local = ((beat % pattern.beats) + pattern.beats) % pattern.beats;
      const color = pattern.cells.length ? colorAt(pattern, beat) : DARK;
      style.setProperty(`--p-${p}`, css(color.rgb));
      style.setProperty(`--q-${p}`, glowOf(color.level).toFixed(3));
      style.setProperty(`--h-${p}`, (local / pattern.beats).toFixed(4));
      let index = pattern.cells.length - 1;
      while (index > 0 && pattern.cells[index].at > local) { index -= 1; }
      const now = this.root.querySelector(`[data-cell="${p}-${index}"]`);
      const before = this.root.querySelector(`[data-cell^="${p}-"].now`);
      if (before && before !== now) { before.classList.remove('now'); }
      if (now) { now.classList.add('now'); }
    });
  }

  /* ---------- The frame around every screen ---------- */

  render(props, state) {
    const { live, files, online, screen, toast } = state;
    if (!live || !files) { return html`<div class="app" ref=${this.setRoot}>${!online && html`<div class="away" role="status">Looking for the server</div>`}</div>`; }
    const { room } = this;
    const Screen = VIEWS[screen];
    const here = (name) => { return String(screen === name || (name === 'grooves' && ['edit', 'theme'].includes(screen))); };
    const sections = [['grooves', 'Grooves', 'groove'], ['schedule', 'Schedule', 'clock'], ['lights', 'Lights', 'bulb']];
    const trouble = Object.keys(live.trouble)[0];
    const icon = (one) => { return ICONS[(LAYOUTS.find((layout) => { return one.name.toLowerCase().startsWith(layout.name.toLowerCase()); }) || { icon: 'square' }).icon]; };
    const home = room ? `/rooms/${encodeURIComponent(room.id)}` : '/';
    return html`<div class=${`app ${screen === 'arrange' ? 'arranging' : ''}`} ref=${this.setRoot}>
      ${!online && html`<div class="away" role="status">The server is away. Trying again</div>`}
      <div class="shell">
        <aside class="side">
          <div class="brand">Groove</div>
          <div class="group">
            <p class="label">Rooms</p>
            ${live.rooms.map((one) => {
              return html`<button type="button" class="nav" key=${one.id} aria-current=${String((screen === 'home' || screen === 'arrange') && room && one.id === room.id)} onClick=${() => { this.go(`/rooms/${encodeURIComponent(one.id)}`); }}>
                <${Icon} name=${icon(one)} /><span>${one.name}</span>
                <span class="dots" aria-hidden="true">${one.lights.slice(0, 4).map((id) => { return html`<i key=${id} style=${`--c: var(--c-${id}); --a: var(--a-${id}, 0)`}></i>`; })}</span>
              </button>`;
            })}
            <button type="button" class="nav new" aria-current=${String(screen === 'start')} onClick=${() => { this.go('/new-room'); }}><${Icon} name="plus" /><span>New room</span></button>
          </div>
          <div class="group">
            ${sections.map(([name, title, picture]) => { return html`<button type="button" class="nav" key=${name} aria-current=${here(name)} onClick=${() => { this.go(`/${name}`); }}><${Icon} name=${picture} /><span>${title}</span></button>`; })}
          </div>
          <div class="status">
            <span class=${online ? '' : 'bad'}><i></i>${online ? 'Server online' : 'Server away'}</span>
            ${trouble && html`<span class="bad"><i></i>${trouble} needs a look</span>`}
            ${live.mqtt && html`<span class=${live.mqtt === 'linked' ? '' : 'bad'}><i></i>${live.mqtt === 'linked' ? 'Home Assistant linked' : 'Home Assistant is away'}</span>`}
          </div>
        </aside>
        <main class="main"><${Screen} app=${this} key=${`${screen} ${screen === 'home' ? '' : state.id}`} /></main>
        ${this.player(room)}
        <nav class="tabs" aria-label="Sections">
          ${[['home', 'Rooms', room ? icon(room) : 'square'], ...sections].map(([name, title, picture]) => { return html`<button type="button" key=${name} aria-current=${here(name)} onClick=${() => { this.go(name === 'home' ? home : `/${name}`); }}><${Icon} name=${picture} />${title}</button>`; })}
        </nav>
      </div>
      <${Ghost} ghost=${state.ghost} />
      ${toast && html`<div class="toast" role="alert"><b>${toast.message}</b>${toast.hint && html`<span>${toast.hint}</span>`}</div>`}
    </div>`;
  }

  player(found) {
    if (!found) { return html`<footer hidden></footer>`; }
    const room = this.touched(`room ${found.id}`, found);
    const file = this.playing(room);
    const open = () => { if (room.groove) { this.edit(room.groove); } else { this.go('/grooves'); } };
    const label = file ? `Open ${file.title}` : 'Pick a groove';
    const toggle = () => {
      if (!room.groove) { this.play((this.state.files.grooves.find((one) => { return one.id === 'campfire'; }) || this.state.files.grooves[0] || {}).id, room); return; }
      this.touch(`room ${room.id}`, { playing: !room.playing, beat: this.beatOf(room, file) });
      this.ask({ in: `room:${room.id}`, playing: !room.playing });
    };
    const volume = (event) => {
      const level = Number(event.target.value);
      this.touch(`room ${room.id}`, { volume: level });
      this.server.stream(`room ${room.id}`, 'POST', 'ask', { in: `room:${room.id}`, bright: level }).catch((problem) => { this.say(problem.message, problem.hint); });
    };
    return html`<footer class="player" aria-label="Now playing">
      <button type="button" class="cover px" aria-label=${label} onClick=${open}><${Cover} shapes=${file ? this.cover(this.text(room.groove)) : null} /></button>
      <button type="button" class="who" onClick=${open}><b>${file ? file.title || 'Untitled' : 'Nothing playing'}</b><span class="beats" aria-hidden="true">${Array.from({ length: 8 }, (_, i) => { return html`<i key=${i}></i>`; })}</span></button>
      <div class="keys">
        <button type="button" class="round skip wide" aria-label="Previous groove" onClick=${() => { this.skip(-1); }}><${Icon} name="prev" /></button>
        <button type="button" class="go" aria-label=${room.playing ? 'Pause' : 'Play'} onClick=${toggle}><${Icon} name=${room.playing ? 'pause' : 'play'} /></button>
        <button type="button" class="round skip" aria-label="Next groove" onClick=${() => { this.skip(1); }}><${Icon} name="next" /></button>
      </div>
      <div class="extra">
        <label class="volume"><${Icon} name="sun" /><input type="range" min="1" max="100" aria-label="Brightness of the whole room" value=${room.volume} onInput=${volume} style=${`--at: ${room.volume}%`} /></label>
        <button type="button" class="round" aria-label=${label} onClick=${open}><${Icon} name="pen" /></button>
      </div>
    </footer>`;
  }
}

render(html`<${App} />`, document.body);
