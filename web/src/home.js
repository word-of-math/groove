// A room: its picture, the grooves to play there, and its lights.
import { html } from '../vendor/preact.js';
import { clamp, css, fieldColor } from './draw.js';
import { Cover, Icon, Switch, Tape } from './parts.js';
import { Scene, over } from './room.js';

const VIA = { 'Bluetooth': 'Bluetooth', 'LIFX': 'LIFX', 'WLED': 'WLED', 'Home Assistant': 'Home Assistant', 'Pretend': 'Pretend' };
const ICON_OF = { bed: 'bed', nightstand: 'table', sofa: 'sofa', desk: 'desk', lamp: 'lamp', tablelamp: 'lamp', pendant: 'bulb', strip: 'strip', shelf: 'strip', table: 'table' };

export const iconFor = (app, light) => {
  for (const room of app.state.live.rooms) {
    const piece = app.layout(room).pieces.find((one) => { return one.light === light.id; });
    if (piece) { return ICON_OF[piece.type] || 'bulb'; }
  }
  return light.kind === 'Bluetooth' ? 'strip' : 'bulb';
};

export function Home({ app }) {
  const { live, files, narrow, picked } = app.state;
  const found = app.room;
  const switcher = html`<div class="phone switcher">
    ${live.rooms.map((one) => { return html`<button type="button" key=${one.id} aria-current=${String(found && one.id === found.id)} onClick=${() => { app.go(`/rooms/${encodeURIComponent(one.id)}`); }}>${one.name}</button>`; })}
    <button type="button" class="add" aria-label="New room" onClick=${() => { app.go('/new-room'); }}><${Icon} name="plus" /></button>
  </div>`;
  if (!found) {
    return html`${switcher}<div class="lights empty"><h2>No rooms yet</h2><p class="soft">A room is a picture with your lights in it, and grooves play in it.</p><button type="button" class="solid" onClick=${() => { app.go('/new-room'); }}>Make a room</button></div>`;
  }
  const room = app.touched(`room ${found.id}`, found);
  const lights = app.lightsIn(room);
  const layout = app.layout(room);
  const file = app.playing(room);
  const lit = lights.filter((light) => { return light.on; }).length;
  const count = lights.length === 0 ? 'No lights here yet' : lit === 0 ? 'Everything is off' : lit === 1 ? '1 light on' : `${lit} lights on`;
  const everything = lit === 0 ? 'All on' : 'All off';
  const switchAll = () => {
    lights.forEach((light) => { app.touch(light.id, { on: lit === 0 }); });
    app.ask({ in: `room:${room.id}`, on: lit === 0 });
  };
  const open = picked[room.id] === undefined ? (lights[0] || {}).id : picked[room.id];
  const pick = (id) => { return () => { app.setState((state) => { return { picked: { ...state.picked, [room.id]: open === id ? null : id } }; }); }; };
  const view = app.view(layout, narrow ? 1.42 : 1.76);

  return html`
    ${switcher}
    <div class="wide head">
      <div class="text"><h1>${room.name}</h1><p class="soft">${file ? `${count}, ${file.title} is ${room.playing ? 'playing' : 'paused'}` : count}</p></div>
      <div class="pair">
        ${lights.length > 0 && html`<button type="button" class="plain" onClick=${switchAll}>${everything}</button>`}
        <button type="button" class="solid" onClick=${() => { app.go('/lights'); }}>Add a light</button>
      </div>
    </div>
    <div class="home">
      <div class="stack">
        <${Scene} view=${view}>
          ${lights.map((light) => {
            const piece = layout.pieces.find((one) => { return one.light === light.id; });
            if (!piece) { return null; }
            const at = over(view, piece, layout.pieces);
            return html`<button type="button" key=${light.id} class=${`spot ${at.side}`} aria-pressed=${String(open === light.id)} aria-label=${light.name} data-name=${light.name} onClick=${pick(light.id)} style=${at.style}></button>`;
          })}
          <button type="button" class="adjust" onClick=${() => { app.go(`/rooms/${encodeURIComponent(room.id)}/arrange`); }}><${Icon} name="move" />Arrange</button>
        <//>
        <div class="row-head" style="margin-top: 10px"><h2>Grooves</h2><button type="button" class="link" onClick=${() => { app.go('/grooves'); }}>See all</button></div>
        <div class="covers">
          ${files.grooves.map(({ id }) => {
            const text = app.text(id);
            const { title } = app.read(text, room);
            return html`<button type="button" class="card" key=${id} aria-pressed=${String(room.groove === id)} aria-label=${`Play ${title || id}`} onClick=${() => { app.play(id, room); }}>
              <span class="cover px"><${Cover} shapes=${app.cover(text)} /></span><span class="name">${title || id}</span>
            </button>`;
          })}
        </div>
      </div>
      <div class="stack">
        <div class="row-head"><h2>Lights</h2>${lights.length > 0 && html`<button type="button" class="link phone" onClick=${switchAll}>${everything}</button>`}</div>
        ${lights.length === 0 && html`<${NoLights} app=${app} room=${room} />`}
        <div class="lights">${lights.map((light) => { return html`<${Light} key=${light.id} app=${app} light=${light} room=${room} file=${file} open=${open === light.id} pick=${pick(light.id)} />`; })}</div>
      </div>
    </div>`;
}

const NoLights = ({ app, room }) => {
  const some = app.state.live.lights.length > 0;
  return html`<div class="lights empty">
    <p class="soft">${some ? 'Nothing here is one of your lights yet. Tap Arrange, pick a piece, then choose its light.' : 'Add your first light, and it glows here too.'}</p>
    <button type="button" class="solid" onClick=${() => { app.go(some ? `/rooms/${encodeURIComponent(room.id)}/arrange` : '/lights'); }}>${some ? 'Arrange this room' : 'Add a light'}</button>
  </div>`;
};

function Light({ app, light, room, file, open, pick }) {
  const follows = Boolean(file) && !light.byHand;
  const spot = app.spot(light);
  const move = (event) => {
    const box = event.currentTarget.getBoundingClientRect();
    app.setSpot(light, [clamp((event.clientX - box.left) / box.width, 0, 1), clamp((event.clientY - box.top) / box.height, 0, 1)]);
  };
  const keys = (event) => {
    const step = { ArrowLeft: [-0.02, 0], ArrowRight: [0.02, 0], ArrowUp: [0, -0.05], ArrowDown: [0, 0.05] }[event.key];
    if (!step) { return; }
    event.preventDefault();
    app.setSpot(light, spot.map((n, i) => { return clamp(n + step[i], 0, 1); }));
  };
  const level = (event) => { app.changeLight(light.id, { on: true, level: Number(event.target.value) }, { bright: Number(event.target.value) }); };
  return html`<div class="light">
    <div class="line">
      <button type="button" class="tap" aria-expanded=${String(open)} onClick=${pick}>
        <span class="badge"><${Icon} name=${iconFor(app, light)} /></span>
        <span><b>${light.name}</b><span class="soft">${light.ok ? `${VIA[light.kind]}, ${light.on ? `${light.level}%` : 'off'}` : light.note ? 'Out of reach' : 'Connecting'}</span></span>
      </button>
      <${Switch} on=${light.on} label=${`${light.name} on or off`} flip=${() => { app.changeLight(light.id, { on: !light.on }, { on: !light.on }); }} />
    </div>
    <div class="open">
      <${Tape} id=${light.id} />
      ${open && html`
        ${!light.ok && light.note && html`<p class="takes offline">${light.note}</p>`}
        <div class="field" role="slider" tabindex="0" aria-label=${`Color of ${light.name}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow=${Math.round(spot[0] * 100)}
          onPointerDown=${(event) => { event.currentTarget.setPointerCapture(event.pointerId); move(event); }} onPointerMove=${(event) => { if (event.buttons > 0) { move(event); } }} onKeyDown=${keys}>
          ${!follows && html`<span class="puck" style=${`left: ${spot[0] * 100}%; top: ${spot[1] * 100}%; background: ${css(fieldColor(spot))}`}></span>`}
        </div>
        ${follows && html`<p class="takes">${file.title} is choosing. Tap to take over.</p>`}
        <label class="slide">Brightness<output>${light.level}%</output><input type="range" min="1" max="100" value=${light.level} onInput=${level} style=${`--at: ${light.level}%`} /></label>
        ${light.byHand && file && html`<div class="solo"><span>Set by hand</span><button type="button" class="link" onClick=${() => { app.changeLight(light.id, { byHand: false }, { rejoin: true }); }}>Back to ${file.title}</button></div>`}`}
    </div>
  </div>`;
}
