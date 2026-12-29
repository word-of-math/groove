// The lights you have, and the ones that are around.
import { Component, html } from '../vendor/preact.js';
import { iconFor } from './home.js';
import { Icon, Remove, Wait } from './parts.js';
import { FLOOR, PIECES } from './pieces.js';

const ICONS_OF = { 'Bluetooth': 'strip', 'LIFX': 'bulb', 'WLED': 'strip', 'Home Assistant': 'house', 'Pretend': 'bulb' };

// Every piece in every room a light could be, such as "Nightstand on the left".
const seatsIn = (app) => {
  return app.state.live.rooms.flatMap((room) => {
    const { pieces } = app.layout(room);
    const free = pieces.filter((one) => { return PIECES[one.type].lights; });
    const seats = free.map((one) => {
      const twins = pieces.filter((other) => { return other.type === one.type; });
      const side = twins.length < 2 ? '' : one.x === Math.min(...twins.map((twin) => { return twin.x; })) ? ' on the left' : one.x === Math.max(...twins.map((twin) => { return twin.x; })) ? ' on the right' : ' in the middle';
      return { value: `${room.id}/${one.id}`, room, piece: one, name: `${PIECES[one.type].name}${side}` };
    });
    return [{ room, seats }];
  });
};

export class Lights extends Component {
  state = { open: null };

  componentDidMount() { this.props.app.send('POST', 'look'); }

  // Tie a light to a piece, or hang up a new strip for it.
  async seat(before, value) {
    const { app } = this.props;
    // Someone may have just typed a new name, and rooms go by names.
    const id = this.naming && this.naming.from === before ? (await this.naming.done) || before : before;
    const [roomId, pieceId] = (value || '').split('/');
    for (const room of app.state.live.rooms) {
      const layout = app.layout(room);
      const pieces = layout.pieces.map((one) => { return room.id === roomId && one.id === pieceId ? { ...one, light: id } : one.light === id ? { ...one, light: null } : one; });
      if (room.id === roomId && pieceId === 'new') {
        const strips = pieces.filter((one) => { return one.type === 'strip'; }).length;
        pieces.push({ type: 'strip', id: 'strip-new', x: [480, 240, 720][strips % 3], size: 1, light: id, on: null, y: FLOOR - 80 * 3.74 });
      }
      if (pieces.some((one, i) => { return one !== layout.pieces[i]; })) { await app.send('PUT', `files/rooms/${room.id}`, app.writeLayout({ ...layout, pieces })); }
    }
  }

  async add(found) {
    const { app } = this.props;
    const made = await app.send('POST', 'lights', { name: found.name, reach: [found.kind, found.model, found.address].filter(Boolean).join(' ') });
    if (made) { this.setState({ open: made.id }); }
  }

  rename(id, name) {
    const { app } = this.props;
    const change = async () => {
      const made = await app.send('PUT', `lights/${id}`, { name });
      if (!made) { return null; }
      await app.until(({ live }) => { return live.lights.some((light) => { return light.id === made.id; }); });
      if (this.state.open === id) { this.setState({ open: made.id }); }
      return made.id;
    };
    this.naming = { from: id, done: change() };
  }

  render({ app }, { open }) {
    const { live } = app.state;
    const trouble = Object.values(live.trouble);
    return html`
      <div class="head"><h1>Lights</h1></div>
      <div class="page">
        ${trouble.map((says) => { return html`<div class="hint" key=${says} role="status"><b>${says}</b></div>`; })}
        ${live.lights.length > 0 && html`<div class="list">${live.lights.map((light) => {
          const seats = seatsIn(app);
          const seat = seats.flatMap((one) => { return one.seats; }).find((one) => { return one.piece.light === light.id; });
          const where = seat ? seat.room.name : 'not in a room yet';
          return html`<div class=${`item ${open === light.id ? 'open' : ''}`} key=${light.address || light.id}>
            <span class="badge"><${Icon} name=${iconFor(app, light)} /></span>
            <span><b>${light.name}</b><span class=${light.ok || !light.note ? 'soft' : 'soft offline'}>${light.ok ? `${light.kind}, ${where}` : light.note || 'Connecting'}</span></span>
            <button type="button" class=${open === light.id ? 'solid' : 'round'} aria-expanded=${String(open === light.id)} aria-label=${open === light.id ? 'Done' : `Change ${light.name}`} onClick=${() => { this.setState({ open: open === light.id ? null : light.id }); }}>${open === light.id ? 'Done' : html`<${Icon} name="pen" />`}</button>
            ${open === light.id && html`<div class="form">
              <div class="row">
                <label class="ask"><span>Name</span><input type="text" value=${light.name} maxlength="40" autocomplete="off" onChange=${(event) => { if (event.target.value.trim() && event.target.value.trim() !== light.name) { this.rename(light.id, event.target.value.trim()); } }} /></label>
                <label class="ask"><span>Which one is it?</span><select value=${seat ? seat.value : ''} onChange=${(event) => { this.seat(light.id, event.target.value); }}>
                  <option value="">Not in a room yet</option>
                  ${seats.map(({ room, seats: list }) => {
                    return html`<optgroup key=${room.id} label=${room.name}>${list.map((one) => { return html`<option key=${one.value} value=${one.value}>${one.name}${one.piece.light && one.piece.light !== light.id ? ' (taken)' : ''}</option>`; })}<option value=${`${room.id}/new`}>Something else</option></optgroup>`;
                  })}
                </select></label>
              </div>
              <div class="pair"><button type="button" class="plain" style="background: var(--card); box-shadow: 0 0 0 1px var(--line)" onClick=${() => { app.ask({ in: `light:${light.id}`, blink: true }); }}>Blink it</button></div>
              <${Remove} label="Remove this light" sure=${`Remove ${light.name}`} go=${async () => { if (await app.send('DELETE', `lights/${light.id}`)) { this.setState({ open: null }); } }} />
            </div>`}
          </div>`;
        })}</div>`}
        <div class="stack">
          <div class="row-head"><h2>${live.looking ? html`Looking around<${Wait} />` : 'Found nearby'}</h2>${!live.looking && html`<button type="button" class="link" onClick=${() => { app.send('POST', 'look'); }}>Look again</button>`}</div>
          <p class="soft">Add one and watch for the light that blinks, then give it a name. Is one missing? Close its app on your phone, because these lights only talk to one thing at a time.</p>
          ${live.nearby.length > 0 && html`<div class="list">${live.nearby.map((one) => {
            return html`<div class="item" key=${`${one.kind} ${one.address}`}>
              <span class="badge"><${Icon} name=${ICONS_OF[one.kind] || 'bulb'} /></span>
              <span><b>${one.name}</b><span class="soft">${one.says}</span></span>
              <button type="button" class="plain" style="background: var(--card); box-shadow: 0 0 0 1px var(--line)" onClick=${() => { this.add(one); }}>Add</button>
            </div>`;
          })}</div>`}
          ${live.nearby.length === 0 && !live.looking && html`<div class="lights empty"><p class="soft">Nothing new showed up. Lights have to be plugged in and close to the server.</p></div>`}
          ${!live.hass && html`<p class="soft">Hue and other lights come in through Home Assistant. Put its address and a token in the .env file, and they show up here.</p>`}
        </div>
      </div>`;
  }
}
