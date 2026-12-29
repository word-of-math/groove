// What happens when. The list, the strip and the text are three views of home.profile.
import { Component, html, useState } from '../vendor/preact.js';
import { readColor } from './core.js';
import { css } from './draw.js';
import { paintPlain } from './edit.js';
import { CodeBox, Cover, Hint, Icon, Switch, typed } from './parts.js';

const time = (minutes) => { return `${((Math.floor(minutes / 60) + 11) % 12) + 1}:${String(minutes % 60).padStart(2, '0')} ${minutes < 720 ? 'am' : 'pm'}`; };
const long = (seconds) => { return seconds >= 3600 ? `${Math.round(seconds / 360) / 10} h` : `${Math.round(seconds / 60)} min`; };

const grooveOf = (app, what) => {
  const wanted = what.toLowerCase();
  const found = app.state.files.grooves.find((one) => { return one.id === wanted || one.id === wanted.replace(/\s+/g, '-') || (app.read(one.text, null).title || '').toLowerCase() === wanted; });
  return found ? app.read(found.text, null) : null;
};

// The colors something brings: a groove's own, one color, or nothing for off.
const colorsOf = (app, what) => {
  if (what.toLowerCase() === 'off') { return []; }
  const color = readColor(what);
  if (color) { return [color]; }
  const groove = grooveOf(app, what);
  if (!groove || !groove.colors.length) { return [{ rgb: [255, 200, 120] }]; }
  // Something that plays once stays on its last color.
  return groove.once ? groove.colors.slice(-1) : groove.colors;
};

// Half an hour per square. Whatever starts stays on until the next thing, around midnight too.
const dayOf = (app, events) => {
  const today = events.filter((one) => { return one.on && one.at !== null; }).sort((a, b) => { return a.at - b.at; });
  const squares = Array.from({ length: 48 }, () => { return null; });
  today.forEach((one, i) => {
    const from = Math.floor(one.at / 30);
    const next = today[(i + 1) % today.length];
    const until = today.length > 1 ? Math.floor(next.at / 30) + (next.at <= one.at ? 48 : 0) : from + 48;
    const end = one.lasts ? Math.min(until, from + Math.max(1, Math.round(one.lasts / 1800))) : until;
    const colors = colorsOf(app, one.what);
    for (let n = from; n < end; n += 1) { squares[n % 48] = colors.length ? css(colors[n % Math.min(2, colors.length)].rgb) : null; }
  });
  return squares;
};

export class Schedule extends Component {
  state = { draft: null, place: null };

  write(text) {
    const { app } = this.props;
    this.setState({ draft: text });
    app.server.stream('home', 'PUT', 'files/profiles/home', text).catch((problem) => { app.say(problem.message, problem.hint); });
  }

  // Buttons change the same file, so what's being typed has to be let go first.
  async change(method, path, body) {
    this.setState({ draft: null });
    return this.props.app.send(method, path, body);
  }

  async setPlace(event) {
    event.preventDefault();
    const [latitude, longitude] = (this.state.place || '').split(/[,\s]+/).map(Number);
    if (Number.isNaN(latitude) || Number.isNaN(longitude) || longitude === undefined) { this.props.app.say('That needs two numbers.', 'Latitude and longitude, like 41.9, -87.6'); return; }
    if (await this.change('PUT', 'place', { latitude, longitude })) { this.setState({ place: null }); }
  }

  render({ app }, { draft, place }) {
    const { live, files } = app.state;
    const { events, sunset, guessed } = live.schedule;
    const text = draft === null ? (files.profiles.find((one) => { return one.id === 'home'; }) || { text: '' }).text : draft;
    const sun = events.some((one) => { return /sun/i.test(one.when); });
    return html`
      <div class="head"><h1>Schedule</h1></div>
      <div class="page">
        <div class="stack" style="gap: 7px">
          <div class="day" aria-hidden="true">${dayOf(app, events).map((fill, i) => { return html`<i key=${i} style=${`background: ${fill || 'var(--unlit)'}`}></i>`; })}</div>
          <div class="hours" aria-hidden="true"><span>Midnight</span><span>6 am</span><span>Noon</span><span>6 pm</span><span>Midnight</span></div>
        </div>
        ${sun && guessed && html`<div class="stack">
          <div class="row-head" style="justify-content: flex-start; flex-wrap: wrap"><p class="soft">Sunset is around ${sunset === null ? 'the usual time' : time(sunset)}, going by your time zone.</p>${place === null && html`<button type="button" class="link" onClick=${() => { this.setState({ place: '' }); }}>Set your place</button>`}</div>
          ${place !== null && html`<form class="form row" onSubmit=${(event) => { this.setPlace(event); }}><label class="ask"><span>Latitude and longitude</span><input type="text" value=${place} placeholder="41.9, -87.6" onInput=${(event) => { this.setState({ place: event.target.value }); }} /></label><button type="submit" class="solid" style="min-height: 44px">Save</button><p class="soft" style="flex-basis: 100%">Press and hold on your home in a map app to see these two numbers.</p></form>`}
        </div>`}
        ${events.length > 0 && html`<div class="list">${events.map((one) => {
          const groove = grooveOf(app, one.what);
          const what = one.what.toLowerCase() === 'off' ? 'Lights off' : one.what.toLowerCase() === 'on' ? 'Lights on' : groove ? groove.title : one.what;
          const rest = [one.place === 'everything' ? '' : one.place, one.days === 'every day' ? '' : one.days, one.lasts ? `for ${long(one.lasts)}` : ''].filter(Boolean).join(', ');
          return html`<div class="item" key=${one.text.replace(/^[#\s]+/, '')}>
            <span class="cover px" aria-hidden="true"><${Cover} shapes=${groove ? app.cover(files.grooves.find((file) => { return app.read(file.text, null) === groove; }).text) : null} /></span>
            <span><b>${one.when}</b><span class="soft">${what}${rest ? `, ${rest}` : ''}</span></span>
            <span class="acts"><button type="button" class="round" aria-label=${`Remove ${one.when}`} onClick=${() => { this.change('DELETE', 'schedule', { text: one.text }); }}><${Icon} name="trash" /></button><${Switch} on=${one.on} label=${`${one.when} on or off`} flip=${() => { this.change('PUT', 'schedule', { text: one.text, on: !one.on }); }} /></span>
          </div>`;
        })}</div>`}
        <${AddTime} app=${app} add=${(line) => { return this.change('POST', 'schedule', { text: line }); }} />
        <div class="stack">
          <div><h2>The same thing, written by hand</h2><p class="soft">This is home.profile. It holds your lights, your groups and this schedule. Switch a line off and it turns into a note.</p></div>
          <div class="sheet live"><${CodeBox} label="home.profile" text=${text} lines=${paintPlain(text)} type=${(element, before) => { this.write(typed(element, before).text); }} /></div>
          ${files.problems.slice(0, 2).map((problem, i) => { return html`<${Hint} key=${i} problem=${problem} line=${problem.line} />`; })}
        </div>
      </div>`;
  }
}

function AddTime({ app, add }) {
  const { live, files } = app.state;
  const [open, setOpen] = useState(false);
  const [form, set] = useState({ when: 'time', at: '19:00', days: '', what: '', place: 'everything' });
  if (!open) { return html`<button type="button" class="plain" style="justify-self: start" onClick=${() => { setOpen(true); }}><${Icon} name="plus" />Add a time</button>`; }
  const pick = (name) => { return (event) => { set({ ...form, [name]: event.target.value }); }; };
  const choice = (label, name, options) => { return html`<label class="ask"><span>${label}</span><select value=${form[name]} onChange=${pick(name)}>${options.map(([value, title]) => { return html`<option key=${value} value=${value}>${title}</option>`; })}</select></label>`; };
  const grooves = files.grooves.map((one) => { const { title } = app.read(one.text, null); return [title || one.id, title || one.id]; });
  const what = form.what || (grooves[0] || ['on'])[0];
  const simple = ['on', 'off', 'warm white 60%'].includes(what);
  const save = async (event) => {
    event.preventDefault();
    const when = form.when === 'time' ? form.at : form.when;
    if (await add(`${when}${form.days ? ` ${form.days}` : ''} --> ${what} --> ${form.place}`)) { setOpen(false); }
  };
  return html`<form class="lights empty form" style="max-width: none" onSubmit=${save}>
    <div class="row">
      ${choice('When', 'when', [['time', 'At a time'], ['sunset', 'At sunset'], ['sunrise', 'At sunrise']])}
      ${form.when === 'time' && html`<label class="ask"><span>Time</span><input type="time" value=${form.at} onInput=${pick('at')} required /></label>`}
      ${choice('Days', 'days', [['', 'Every day'], ['weekdays', 'Weekdays'], ['weekends', 'Weekends']])}
      <label class="ask"><span>What</span><select value=${what} onChange=${pick('what')}>${grooves.map(([value, title]) => { return html`<option key=${value} value=${value}>${title}</option>`; })}<option value="warm white 60%">Warm white</option><option value="on">Lights on</option><option value="off">Lights off</option></select></label>
      ${choice('Where', 'place', [['everything', 'Everywhere'], ...live.rooms.map((room) => { return [room.name, room.name]; }), ...(simple ? live.lights.map((light) => { return [light.name, light.name]; }) : [])])}
    </div>
    <div class="pair"><button type="submit" class="solid">Add it</button><button type="button" class="plain" onClick=${() => { setOpen(false); }}>Never mind</button></div>
  </form>`;
}
