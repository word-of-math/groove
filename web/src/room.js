// The picture of a room, and the screen for building one by moving pieces around.
import { Component, html } from '../vendor/preact.js';
import { clamp } from './draw.js';
import { Icon, Remove } from './parts.js';
import { FLOOR, LAYOUTS, PIECES, WALLS, WIDE, edgesOf, landing, shapesOf, spotOf, viewOf, withIds } from './pieces.js';

const Shape = ({ d, fill, stroke, width, dash, opacity }) => { return html`<path d=${d} style=${`fill: ${fill}; stroke: ${stroke}; stroke-width: ${width}; stroke-dasharray: ${dash}; opacity: ${opacity}`} />`; };
const Shapes = ({ shapes }) => { return shapes.map((shape) => { return html`<${Shape} key=${shape.key} ...${shape} />`; }); };
const place = ({ left, top, width, height }) => { return `left: ${left}; top: ${top}; width: ${width}; height: ${height}`; };

export const Scene = ({ view, children, tag = 'div', name = 'room', ...rest }) => {
  return html`<${tag} class=${name} ...${rest} style=${`aspect-ratio: ${view.ratio}; background: linear-gradient(${view.top}, ${view.low})`}>
    ${view.washes.map((wash) => { return html`<i key=${`w${wash.key}`} class=${wash.cls} style=${`--c: ${wash.c}; --a: ${wash.a}; ${place(wash)}`}></i>`; })}
    <svg class="things" viewBox=${view.box} aria-hidden="true">
      <path d="M-3000 374h7000v3000h-7000z" fill=${view.floor} /><path d="M-3000 367h7000v7h-7000z" fill=${view.trim} />
      ${view.pieces.map((one) => { return html`<g key=${one.key} class=${one.cls} style=${`transform: ${one.move}`}><${Shapes} shapes=${one.shapes} /></g>`; })}
    </svg>
    ${view.pools.map((pool) => { return html`<i key=${`p${pool.key}`} class="pool" style=${`--c: ${pool.c}; --a: ${pool.a}; ${place(pool)}`}></i>`; })}
    ${children}
  <//>`;
};

// Where a button should lie to cover a piece, and which way its label should hang.
export const over = (view, one, pieces) => {
  const e = edgesOf(one, pieces);
  const middle = ((e.left + e.right) / 2 - view.camera.x) / view.camera.w;
  return {
    side: middle < 0.17 ? 'to-right' : middle > 0.83 ? 'to-left' : '',
    style: place({ left: view.across((e.left + e.right) / 2 - view.camera.x), top: view.down((e.top + e.bottom) / 2 - view.camera.y), width: view.across(e.right - e.left), height: view.down(e.bottom - e.top) }),
  };
};

// A small picture of one piece, lit up if it can be.
const Shot = ({ type }) => {
  const [left, top, right, bottom] = PIECES[type].box;
  const high = type === 'pendant' ? top - 50 : top;
  const side = Math.max(right - left, bottom - high) * 1.18;
  return html`<svg viewBox=${`${(left + right) / 2 - side / 2} ${(high + bottom) / 2 - side / 2} ${side} ${side}`} aria-hidden="true"><${Shapes} shapes=${shapesOf(type, PIECES[type].lights ? { c: '#ffbf47', a: 0.92 } : null)} /></svg>`;
};

export const Ghost = ({ ghost }) => { return ghost ? html`<div class="ghost" style=${`left: ${ghost.x}px; top: ${ghost.y}px`}><${Shot} type=${ghost.type} /></div>` : null; };

/* ---------- Starting a room ---------- */

export function Layouts({ app }) {
  const colors = ['#ffb01f', '#4db3ff', '#ff5fa8', '#ffb01f'];
  return html`
    <div class="head" style="justify-content: flex-start">
      <button type="button" class="round" aria-label="Back to rooms" onClick=${() => { app.go('/'); }} style="margin-left: -12px"><${Icon} name="back" /></button>
      <h1>New room</h1>
    </div>
    <div class="page">
      <p class="soft">Start with the closest one. You can move, swap and remove everything.</p>
      <div class="layouts">${LAYOUTS.map((layout) => {
        const pieces = withIds(layout.pieces);
        const bright = pieces.filter((one) => { return ['bed', 'nightstand', 'shelf', 'lamp', 'tablelamp', 'desk'].includes(one.type); });
        const view = viewOf({ pieces, wall: 0 }, 1.5, { glow: (one) => { const at = bright.indexOf(one); return at < 0 ? null : { c: colors[at % 4], a: 0.8 }; } });
        return html`<button type="button" class="layout" key=${layout.id} onClick=${() => { app.startRoom(layout); }}><${Scene} view=${view} tag="span" /><b>${layout.name}</b></button>`;
      })}</div>
    </div>`;
}

/* ---------- Arranging ---------- */

export class Arrange extends Component {
  // The room's picture, to measure against. A marker inside it knows which element that is.
  setStage = (marker) => { this.stage = marker ? marker.parentElement : null; };

  get app() { return this.props.app; }

  get layout() { return this.app.layout(this.app.room); }

  edit(change, more = {}, save = true) { this.app.plan(({ pieces }) => { return { pieces: change(pieces) }; }, more, save); }

  // Where a finger is, in the room's own measures.
  at({ clientX, clientY }) {
    const box = this.stage.getBoundingClientRect();
    const { x, y, w, h } = this.camera;
    return { x: x + ((clientX - box.left) / box.width) * w, y: y + ((clientY - box.top) / box.height) * h, inside: clientX > box.left && clientX < box.right && clientY > box.top && clientY < box.bottom };
  }

  // Line things up with the middle of the room, or mirror a piece's twin.
  snap(one, x, pieces) {
    const middle = pieces.filter((other) => { return other.id !== one.id && PIECES[other.type].stands === 'floor'; }).sort((a, b) => { return PIECES[b.type].box[2] * b.size - PIECES[a.type].box[2] * a.size; })[0];
    const center = middle ? middle.x : WIDE / 2;
    const twins = pieces.filter((other) => { return other.id !== one.id && other.type === one.type; });
    const marks = [{ x: center, guide: center }, { x: WIDE / 2, guide: WIDE / 2 }, ...twins.map((twin) => { return { x: 2 * center - twin.x, guide: center }; })];
    return marks.find((mark) => { return Math.abs(mark.x - x) < 9; }) || { x: Math.round(x), guide: null };
  }

  move(id, toX, toY) {
    const { pieces } = this.layout;
    const one = pieces.find((other) => { return other.id === id; });
    if (!one) { return; }
    const { stands, box } = PIECES[one.type];
    const found = this.snap(one, toX, pieces);
    const x = clamp(found.x, -box[0] * one.size * 0.6, WIDE - box[2] * one.size * 0.6);
    const y = { wall: clamp(toY, 20, 330), ceiling: clamp(toY, -30, 240) }[stands];
    this.edit((list) => {
      return list.map((other) => {
        if (other.id === id) { return { ...other, x, y: y === undefined ? null : Math.round(y), lifted: stands === 'any' ? clamp(toY, 30, FLOOR) : null, on: stands === 'any' ? other.on : null }; }
        return other.on === id ? { ...other, x: other.x + x - one.x } : other;
      });
    }, { guide: found.guide }, false);
  }

  // Let go: small things drop onto whatever is under them, and the room is saved.
  settle(id, more = {}) {
    this.edit((list) => {
      return list.map((one) => {
        if (one.id !== id || one.lifted === undefined || one.lifted === null) { return one; }
        return { ...one, lifted: null, on: landing(one, one.x, one.lifted, list).on };
      });
    }, { guide: null, ...more });
  }

  grab(event, id) {
    if (event.button > 0) { return; }
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    const { pieces } = this.layout;
    const one = pieces.find((other) => { return other.id === id; });
    const at = this.at(event);
    this.held = { id, dx: one.x - at.x, dy: spotOf(one, pieces) - at.y, from: at, moved: false, camera: this.camera };
    this.app.setState({ chosen: id });
  }

  drag(event) {
    if (!this.held) { return; }
    const at = this.at(event);
    if (!this.held.moved && Math.hypot(at.x - this.held.from.x, at.y - this.held.from.y) < 5) { return; }
    this.held.moved = true;
    this.move(this.held.id, at.x + this.held.dx, at.y + this.held.dy);
  }

  drop() {
    if (!this.held) { return; }
    const { id, moved } = this.held;
    this.held = null;
    if (moved) { this.settle(id); }
  }

  keys(event, id) {
    const step = { ArrowLeft: [-10, 0], ArrowRight: [10, 0], ArrowUp: [0, -10], ArrowDown: [0, 10] }[event.key];
    if (event.key === 'Delete' || event.key === 'Backspace') { event.preventDefault(); this.remove(id); return; }
    if (!step) { return; }
    event.preventDefault();
    const { pieces } = this.layout;
    const one = pieces.find((other) => { return other.id === id; });
    this.move(id, one.x + step[0], spotOf(one, pieces) + step[1]);
    this.settle(id);
  }

  remove(id) {
    this.edit((list) => { return list.filter((one) => { return one.id !== id; }).map((one) => { return one.on === id ? { ...one, on: null } : one; }); }, { chosen: null, guide: null });
  }

  // A new piece, held by its middle.
  make(type, x, y) {
    this.count = (this.count || 0) + 1;
    const { stands, box } = PIECES[type];
    const feet = y + (box[3] - box[1]) / 2;
    return { type, id: `${type}-new-${this.count}`, x, size: 1, light: null, on: null, y: stands === 'wall' || stands === 'ceiling' ? y : null, lifted: stands === 'any' ? clamp(feet, 30, FLOOR) : null };
  }

  pickUp(event, type) {
    if (event.button > 0) { return; }
    event.currentTarget.setPointerCapture(event.pointerId);
    this.fresh = { type, from: [event.clientX, event.clientY], active: false, id: null };
  }

  carry(event) {
    const { fresh } = this;
    if (!fresh) { return; }
    if (!fresh.active && Math.hypot(event.clientX - fresh.from[0], event.clientY - fresh.from[1]) < 9) { return; }
    if (!fresh.active) { fresh.active = true; this.held = { id: null, camera: this.camera, moved: true }; }
    const at = this.at(event);
    if (at.inside) {
      const { box, stands } = PIECES[fresh.type];
      if (!fresh.id) {
        const one = this.make(fresh.type, at.x, at.y);
        fresh.id = one.id;
        this.edit((list) => { return [...list, one]; }, { ghost: null }, false);
        return;
      }
      this.move(fresh.id, at.x, stands === 'any' ? at.y + (box[3] - box[1]) / 2 : at.y);
      return;
    }
    const ghost = { type: fresh.type, x: event.clientX, y: event.clientY };
    if (fresh.id) {
      const gone = fresh.id;
      fresh.id = null;
      this.edit((list) => { return list.filter((one) => { return one.id !== gone; }); }, { ghost, guide: null }, false);
      return;
    }
    this.app.setState({ ghost });
  }

  putDown(event) {
    const { fresh } = this;
    if (!fresh) { return; }
    this.fresh = null;
    this.held = null;
    this.app.setState({ ghost: null });
    if (event.type === 'pointercancel') { if (fresh.id) { this.remove(fresh.id); } return; }
    if (!fresh.active) { this.dropIn(fresh.type); return; }
    if (fresh.id) { this.settle(fresh.id, PIECES[fresh.type].lights ? { chosen: fresh.id } : {}); }
  }

  // A tap puts the piece in the first free spot that suits it.
  dropIn(type) {
    const { pieces } = this.layout;
    const { stands, box, lights } = PIECES[type];
    const wide = box[2] - box[0];
    const near = (list) => {
      const { x: from, w: far } = this.camera;
      const free = [480, 250, 710, 365, 595, 140, 820, 60, 900].filter((x) => { return x - wide / 2 > Math.max(0, from) && x + wide / 2 < Math.min(WIDE, from + far); }).map((x) => {
        const covered = list.reduce((sum, one) => { const e = edgesOf(one, pieces); return sum + Math.max(0, Math.min(e.right, x + wide / 2) - Math.max(e.left, x - wide / 2)); }, 0);
        return { x, covered };
      });
      return free.reduce((best, one) => { return one.covered < best.covered - 1 ? one : best; }, { x: 480, covered: Infinity }).x;
    };
    const same = pieces.filter((one) => { return (stands === 'floor' ? ['floor'] : ['wall', 'ceiling']).includes(PIECES[one.type].stands); });
    const one = this.make(type, near(same), { shelf: 140, strip: 110, tv: 170, picture: 130, window: 156, pendant: 70 }[type] || 200);
    if (stands === 'any') {
      const seats = pieces.filter((other) => { return PIECES[other.type].tops && PIECES[other.type].stands !== 'wall'; }).flatMap((other) => {
        const [{ from, to }] = PIECES[other.type].tops;
        return [0, 0.62, -0.62].map((f) => { return { on: other.id, x: other.x + f * (f < 0 ? -from : to) * other.size }; });
      }).filter((seat) => { return !pieces.some((other) => { return other.on === seat.on && Math.abs(other.x - seat.x) < (wide + PIECES[other.type].box[2] - PIECES[other.type].box[0]) / 2; }); });
      const [seat] = seats;
      Object.assign(one, { lifted: null, on: seat ? seat.on : null, x: seat ? seat.x : near(pieces.filter((other) => { return !other.on && PIECES[other.type].stands !== 'wall'; })) });
    }
    this.edit((list) => { return [...list, one]; }, lights ? { chosen: one.id } : {});
  }

  // A light can only be in one place, so it leaves the piece it was tied to before.
  async tie(id, light) {
    const { app } = this;
    if (light) {
      for (const room of app.state.live.rooms.filter((one) => { return one.id !== app.room.id; })) {
        const layout = app.layout(room);
        if (layout.pieces.some((one) => { return one.light === light; })) {
          await app.send('PUT', `files/rooms/${room.id}`, app.writeLayout({ ...layout, pieces: layout.pieces.map((one) => { return one.light === light ? { ...one, light: null } : one; }) }));
        }
      }
    }
    this.edit((list) => { return list.map((one) => { return one.id === id ? { ...one, light: light || null } : { ...one, light: light && one.light === light ? null : one.light }; }); });
  }

  async removeRoom() {
    const { app } = this;
    const gone = app.room.id;
    if (await app.send('DELETE', `files/rooms/${gone}`)) {
      app.setState({ room: null });
      app.go('/');
    }
  }

  render({ app }) {
    const { chosen, shown, guide, narrow, live } = app.state;
    const { layout } = this;
    const { pieces } = layout;
    const frozen = this.held ? this.held.camera : null;
    const view = app.view(layout, narrow ? 1.2 : 1.72, narrow ? { margin: 36, least: 728, frozen } : { whole: true, frozen });
    this.camera = view.camera;
    const lifted = pieces.find((one) => { return one.lifted !== undefined && one.lifted !== null; });
    const land = lifted ? landing(lifted, lifted.x, lifted.lifted, pieces) : null;
    const picked = pieces.find((one) => { return one.id === chosen; });
    const nameOf = (id) => { const light = live.lights.find((one) => { return one.id === id; }); return light ? light.name : 'Pick a light'; };
    const placeOf = (light) => { const at = live.rooms.find((one) => { return app.layout(one).pieces.some((piece) => { return piece.light === light.id; }); }); return at ? at.name : 'not in a room yet'; };
    const change = (changes) => { this.edit((list) => { return list.map((one) => { return one.id === chosen ? { ...one, ...changes } : one; }); }); };
    const copy = () => {
      const twin = { ...picked, id: `${picked.type}-copy-${Date.now()}`, light: null, on: null, x: clamp(picked.x + 70, 40, 920) };
      if (PIECES[picked.type].stands === 'any') { twin.on = landing(twin, twin.x, spotOf(picked, pieces), pieces).on; }
      this.edit((list) => { return [...list, twin]; }, { chosen: twin.id });
    };
    const lines = app.writeLayout(layout).trimEnd().split('\n');

    return html`
      <div class="head">
        <div class="text"><h1>${layout.title || 'Room'}</h1><p class="soft">Drag things where they go</p></div>
        <button type="button" class="solid" onClick=${() => { app.go(`/rooms/${encodeURIComponent(app.room.id)}`); }}>Done</button>
      </div>
      <div class="home">
        <div class="stack">
          <${Scene} view=${view} name=${`room floorplan ${this.held && this.held.moved ? 'moving' : ''}`} onPointerDown=${() => { app.setState({ chosen: null }); }}>
            <span hidden ref=${this.setStage}></span>
            ${guide !== null && html`<i class="guide" style=${`left: ${view.across(guide - view.camera.x)}`}></i>`}
            ${land && html`<i class="land" style=${`left: ${view.across(lifted.x - 34 * lifted.size - view.camera.x)}; top: ${view.down(land.y - view.camera.y)}; width: ${view.across(68 * lifted.size)}`}></i>`}
            ${view.pieces.map(({ key }) => {
              const one = pieces.find((other) => { return other.id === key; });
              const kind = PIECES[one.type];
              const at = over(view, one, pieces);
              return html`<button type="button" key=${key} class=${`handle ${at.side}`} aria-pressed=${String(key === chosen)} aria-label=${`${kind.name}${one.light ? `, ${nameOf(one.light)}` : ''}. Drag it, or use the arrow keys`} data-name=${one.light ? nameOf(one.light) : kind.lights ? 'Pick a light' : kind.name}
                onPointerDown=${(event) => { this.grab(event, key); }} onPointerMove=${(event) => { this.drag(event); }} onPointerUp=${() => { this.drop(); }} onPointerCancel=${() => { this.drop(); }}
                onKeyDown=${(event) => { this.keys(event, key); }} onFocus=${() => { if (app.state.chosen !== key) { app.setState({ chosen: key }); } }} style=${at.style}></button>`;
            })}
          <//>
          ${(!narrow || !picked) && html`
            <div class="groups">${['All', 'Lights', 'Furniture', 'Extras'].map((name) => { return html`<button type="button" key=${name} aria-pressed=${String(shown === name)} onClick=${() => { app.setState({ shown: name }); }}>${name}</button>`; })}</div>
            <div class="tray">${Object.keys(PIECES).filter((type) => { return shown === 'All' || PIECES[type].group === shown; }).map((type) => {
              return html`<button type="button" class="thing" key=${type} aria-label=${`Add a ${PIECES[type].name.toLowerCase()}`} onPointerDown=${(event) => { this.pickUp(event, type); }} onPointerMove=${(event) => { this.carry(event); }}
                onPointerUp=${(event) => { this.putDown(event); }} onPointerCancel=${(event) => { this.putDown(event); }} onClick=${(event) => { if (event.detail === 0) { this.dropIn(type); } }}><span class="shot"><${Shot} type=${type} /></span>${PIECES[type].name}</button>`;
            })}</div>`}
        </div>
        <div class="stack">
          ${picked && html`<div class="lights props">
            <div class="row-head"><h2>${PIECES[picked.type].name}</h2><button type="button" class="link phone" onClick=${() => { app.setState({ chosen: null }); }}>Back to pieces</button></div>
            ${PIECES[picked.type].lights && html`<div class="ask"><span>Which light is it?</span>
              ${live.lights.length === 0 ? html`<button type="button" class="plain" onClick=${() => { app.go('/lights'); }}>Add a light first</button>` : html`<label class="choose"><i class="lamp-dot" style=${picked.light ? `--c: var(--c-${picked.light}); --a: var(--a-${picked.light}, 0)` : '--a: 0'}></i><span>${picked.light ? nameOf(picked.light) : 'Pick a light'}</span>
                <select aria-label="Which light is it?" value=${picked.light || ''} onChange=${(event) => { this.tie(picked.id, event.target.value); }}><option value="">Not a light</option>${live.lights.map((light) => { return html`<option key=${light.id} value=${light.id}>${light.name} (${placeOf(light)})</option>`; })}</select></label>`}
            </div>`}
            <label class="slide">Size<output>${Math.round(picked.size * 100)}%</output><input type="range" min="60" max="180" value=${Math.round(picked.size * 100)} onInput=${(event) => { change({ size: Number(event.target.value) / 100 }); }} style=${`--at: ${((picked.size - 0.6) / 1.2) * 100}%`} /></label>
            <div class="pair"><button type="button" class="plain" onClick=${copy}>Duplicate</button><button type="button" class="plain" onClick=${() => { this.remove(picked.id); }}>Remove</button></div>
          </div>`}
          ${!picked && html`<div class="lights props">
            <label class="ask"><span>Room name</span><input type="text" value=${layout.title} onInput=${(event) => { const title = event.target.value; app.plan(() => { return { title }; }); }} maxlength="24" autocomplete="off" /></label>
            <div class="ask"><span>Wall</span><div class="walls">${WALLS.map((wall, i) => { return html`<button type="button" key=${wall.name} aria-label=${`${wall.name} wall`} aria-pressed=${String((layout.wall || 0) === i)} onClick=${() => { app.plan(() => { return { wall: i }; }); }}><i style=${`background: linear-gradient(${wall.top}, ${wall.low})`}></i></button>`; })}</div></div>
            <${Remove} label="Remove this room" sure="Remove it" go=${() => { this.removeRoom(); }} />
          </div>`}
          <div class="sheet"><p class="soft">rooms/${app.room.id}.room keeps up as you drag</p><pre>${lines.map((line, i) => {
            const [name, light] = line.split(' --> ');
            return html`<div key=${i}>${line.startsWith('room ') || line.startsWith('wall ') ? html`<span class="kw">${line.slice(0, 4)}</span><span class="nm">${line.slice(4)}</span>` : light ? html`${name}<span class="kw"> --> </span><span class="nm">${light}</span>` : line}</div>`;
          })}</pre></div>
        </div>
      </div>`;
  }
}
