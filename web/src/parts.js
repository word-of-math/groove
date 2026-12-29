// The small parts every screen is made of.
import { html, useState } from '../vendor/preact.js';
import { EMPTY, ICONS, css } from './draw.js';

export const Icon = ({ name }) => { return html`<svg class="ic" viewBox="0 0 20 20" aria-hidden="true"><path d=${ICONS[name] || name} /></svg>`; };

export const Cover = ({ shapes }) => {
  return html`<svg viewBox="0 0 86 86" aria-hidden="true">${(shapes || EMPTY).map((shape) => { return html`<path key=${shape.key} d=${shape.d} fill=${shape.fill} />`; })}</svg>`;
};

export const Switch = ({ on, label, flip }) => { return html`<button type="button" class="switch" role="switch" aria-checked=${String(Boolean(on))} aria-label=${label} onClick=${flip}></button>`; };

// A strip of squares in the color a light has right now. The colors come from tick() in app.js.
export const Tape = ({ id }) => { return html`<span class="tape" aria-hidden="true"><i style=${`--c: var(--c-${id}, #fff); --a: var(--a-${id}, 0)`}></i></span>`; };

export const Bars = ({ colors }) => { return html`<span class="bars" aria-hidden="true">${colors.map((color, i) => { return html`<i key=${i} style=${`background: ${css(color.rgb)}`}></i>`; })}</span>`; };

export const Wait = () => { return html`<span class="wait" aria-hidden="true"><i></i><i></i><i></i></span>`; };

// Something that can't be taken back asks once more, right where it was tapped.
export const Remove = ({ label, sure, go }) => {
  const [asking, ask] = useState(false);
  if (!asking) { return html`<button type="button" class="link danger" style="justify-self: start" onClick=${() => { ask(true); }}>${label}</button>`; }
  return html`<div class="pair"><button type="button" class="solid" onClick=${go}>${sure}</button><button type="button" class="plain" onClick=${() => { ask(false); }}>Keep it</button></div>`;
};

export const Hint = ({ problem, line, fix }) => {
  return html`<div class="hint" role="status"><b>${line === undefined ? '' : `Line ${line + 1}. `}${problem.message}</b><span>${problem.hint}</span>${fix && html`<button type="button" class="link" onClick=${fix}>Change it to ${problem.fix}</button>`}</div>`;
};

/* Text with colors behind it: a text box you type in lies on top of the same words, painted.
   Each line is { key, parts: [{ text, cls, k, cell }], mark }. */
export const CodeBox = ({ label, text, lines, type, box }) => {
  return html`<div class="code">
    <pre aria-hidden="true">${lines.map((line) => {
      return html`<div class="ln" key=${line.key}>${line.mark && html`<i class="mark" style=${`background: ${line.mark}`}></i>`}${line.parts.map((part) => {
        return html`<span key=${part.key} class=${part.cls} style=${part.k ? `--k: ${part.k}` : ''} data-cell=${part.cell}>${part.text}</span>`;
      })}</div>`;
    })}</pre>
    <textarea ref=${box} aria-label=${label} value=${text} onInput=${(event) => { type(event.target, text); }} spellcheck="false" autocapitalize="off" autocorrect="off" autocomplete="off"></textarea>
  </div>`;
};

/* An iPhone turns two spaces into ". ", which is a dark beat in a pattern. Turn it back.
   Only that shortcut replaces a space that was already there, so real dots are safe. */
export function typed(element, before) {
  const { value, selectionStart: at } = element;
  const shortcut = value.length === before.length + 1 && value.slice(at - 2, at) === '. ' && before[at - 2] === ' ' && value.slice(0, at - 2) === before.slice(0, at - 2) && value.slice(at) === before.slice(at - 1);
  return { text: shortcut ? `${value.slice(0, at - 2)}  ${value.slice(at)}` : value, caret: shortcut ? at : undefined };
}
