import { ARROW, closest, noteStart } from './core.js';
import { clamp } from './draw.js';

/* =====================================================================
   ROOMS ARE BUILT FROM PIECES

   Every piece is drawn around its own spot: the middle of its feet for
   things that stand, the middle for things that hang on the wall. A room is
   a list of pieces and where they are. The floor is at 374, and a room is
   960 wide.

   stands   on the floor (bed, sofa), or on whatever is under it (plant)
   hangs    anywhere on the wall, or from the ceiling
   tops     where small things can sit
   ===================================================================== */

export const FLOOR = 374;
export const WIDE = 960;

const rect = (x, y, w, h, r = 0) => {
  if (!r) { return `M${x} ${y}h${w}v${h}h${-w}z`; }
  return `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z`;
};
const fold = 'M-158 -58c0-22 16-36 40-36h236c24 0 40 14 40 36-60 14-256 14-316 0z';

// [what, path, color or strength, width]
export const PIECES = {
  bed: {
    name: 'Bed', group: 'Furniture', stands: 'floor', box: [-180, -242, 180, 0], lights: true,
    wash: { y: -189, rx: 442, ry: 361, big: true }, pool: { rx: 288, a: 0.3 }, tops: [{ y: -88, from: -140, to: 140 }],
    draw: [
      ['fill', rect(-180, -242, 360, 236, 34), '#2c314a'], ['fill', rect(-166, -228, 332, 222, 24), '#363d59'],
      ['line', 'M-83 -228v220M0 -228v220M83 -228v220M-166 -160h332', '#2f3550', 3],
      ['led', 'M-173 -22V-208a27 27 0 0 1 27-27h292a27 27 0 0 1 27 27v186'],
      ['fill', rect(-134, -150, 126, 78, 26) + rect(8, -150, 126, 78, 26), '#5f6891'],
      ['tint', 'M-108 -150h74a26 26 0 0 1 24 16c-34-6-90-6-122 0a26 26 0 0 1 24-16zM34 -150h74a26 26 0 0 1 24 16c-34-6-90-6-122 0a26 26 0 0 1 24-16z', 0.42],
      ['fill', rect(-50, -118, 100, 58, 22), '#78829f'], ['fill', 'M-158 -58c0-22 16-36 40-36h236c24 0 40 14 40 36v58h-316z', '#4a5277'],
      ['fill', fold, '#8089ab'], ['tint', fold, 0.24], ['line', 'M-76 -44c-6 14-8 28-8 44M76 -44c6 14 8 28 8 44', '#414868', 4],
    ],
  },
  nightstand: {
    name: 'Nightstand', group: 'Furniture', stands: 'floor', box: [-53, -90, 53, 0], lights: true,
    wash: { y: -22, rx: 197, ry: 194 }, pool: { rx: 149, a: 0.7 }, tops: [{ y: -90, from: -50, to: 50 }],
    draw: [
      ['fill', 'M-43 -78h86v78h-86z', '#363d59'], ['line', 'M-43 -38h86', '#2c314a', 4], ['line', 'M-9 -57h18M-9 -19h18', '#6a739c', 4],
      ['tint', 'M-43 -72h86v34c-30-10-56-10-86 0z', 0.5], ['fill', rect(-53, -90, 106, 13, 4), '#4a5277'], ['led', 'M-45 -73h90'],
    ],
  },
  sofa: {
    name: 'Sofa', group: 'Furniture', stands: 'floor', box: [-194, -136, 194, 0], lights: true,
    wash: { y: -10, rx: 330, ry: 120 }, pool: { rx: 250, a: 0.9 }, tops: [{ y: -78, from: -128, to: 128 }],
    draw: [
      ['fill', rect(-164, -136, 328, 120, 32), '#4a4a6e'], ['fill', rect(-150, -82, 148, 54, 18) + rect(2, -82, 148, 54, 18), '#5a5b84'],
      ['fill', rect(-194, -104, 54, 96, 24) + rect(140, -104, 54, 96, 24), '#53547b'], ['fill', rect(-156, -34, 312, 26, 10), '#41415f'],
      ['line', 'M-166 -8v5M166 -8v5', '#8089ab', 7], ['fill', 'M-126 -112l50-16 18 52-50 16z', '#b0707a'], ['trim', 'M-146 -6h292'],
    ],
  },
  desk: {
    name: 'Desk', group: 'Furniture', stands: 'floor', box: [-140, -118, 140, 0], lights: true,
    wash: { y: -72, rx: 250, ry: 150 }, pool: { rx: 190, a: 0.5 }, tops: [{ y: -118, from: -136, to: 136 }],
    draw: [
      ['fill', 'M-126 -106h13v106h-13zM113 -106h13v106h-13z', '#4e4769'], ['fill', rect(36, -106, 78, 74, 4), '#5c5478'],
      ['line', 'M36 -70h78', '#4a4365', 4], ['line', 'M66 -88h18M66 -51h18', '#8f88b0', 4], ['fill', rect(-140, -118, 280, 13, 4), '#6b6488'],
      ['trim', 'M-110 -101h140'],
    ],
  },
  cabinet: {
    name: 'Cabinet', group: 'Furniture', stands: 'floor', box: [-160, -66, 160, 0], lights: true,
    wash: { y: -6, rx: 290, ry: 100 }, pool: { rx: 220, a: 0.9 }, tops: [{ y: -66, from: -156, to: 156 }],
    draw: [
      ['fill', rect(-160, -66, 320, 54, 8), '#4a4a6e'], ['line', 'M-54 -62v46M54 -62v46', '#3c3c5c', 3], ['line', 'M-66 -44v8M66 -44v8M-42 -44v8', '#8089ab', 4],
      ['line', 'M-140 -12v9M140 -12v9', '#6b6488', 6], ['trim', 'M-132 -7h264'],
    ],
  },
  table: {
    name: 'Side table', group: 'Furniture', stands: 'floor', box: [-42, -72, 42, 0], tops: [{ y: -72, from: -40, to: 40 }],
    draw: [['line', 'M-38 -68h76M-26 -68l-6 66M26 -68l6 66', '#5c5478', 9]],
  },
  shelf: {
    name: 'Shelf', group: 'Furniture', stands: 'wall', box: [-136, -6, 136, 14], lights: true,
    wash: { y: 62, rx: 274, ry: 180 }, tops: [{ y: -5, from: -130, to: 130 }],
    draw: [['fill', rect(-136, -5, 272, 11, 4), '#4e4769'], ['led', 'M-128 10h256']],
  },

  lamp: {
    name: 'Floor lamp', group: 'Lights', stands: 'floor', box: [-50, -278, 50, 0], lights: true,
    wash: { y: -229, rx: 268, ry: 330 }, pool: { rx: 163, a: 0.6 },
    draw: [['line', 'M0 -4V-218M0 -4h-28M0 -4h28', '#6b6488', 7], ['shade', 'M-28 -278h56l22 62H-50z', '#4e4769'], ['hot', 'M-26 -216h52l-6 -10h-40z', 0.6]],
  },
  tablelamp: {
    name: 'Table lamp', group: 'Lights', stands: 'any', box: [-32, -78, 32, 0], lights: true, wash: { y: -47, rx: 192, ry: 194 },
    draw: [['line', 'M0 -3v-28', '#8089ab', 8], ['fill', rect(-15, -5, 30, 5, 2.5), '#8089ab'], ['shade', 'M-18 -78h36l14 46h-64z', '#4e4769'], ['hot', 'M-18 -32h36l-5 -8h-26z', 0.6]],
  },
  pendant: {
    name: 'Pendant', group: 'Lights', stands: 'ceiling', box: [-38, -8, 38, 46], lights: true, wash: { y: 54, rx: 210, ry: 220 },
    draw: [['line', 'M0 4V-900', '#4e4769', 4], ['hot', 'M-23 34a23 11 0 0 0 46 0z', 0.95], ['shade', 'M-38 34c0-20 17-34 38-34s38 14 38 34z', '#4e4769']],
  },
  strip: {
    name: 'LED strip', group: 'Lights', stands: 'wall', box: [-120, -9, 120, 9], lights: true, wash: { y: 14, rx: 240, ry: 140 },
    draw: [['fill', rect(-120, -7, 240, 14, 7), '#4e4769'], ['led', 'M-111 0h222']],
  },
  tv: {
    name: 'TV', group: 'Lights', stands: 'wall', box: [-122, -70, 122, 70], lights: true, wash: { y: 0, rx: 310, ry: 220, big: true },
    draw: [['fill', rect(-122, -70, 244, 140, 9), '#0c0e16'], ['fill', rect(-116, -64, 232, 128, 5), '#191d2e'], ['fill', 'M-116 44L-14 -64h64L-116 64z', '#212640']],
  },
  monitor: {
    name: 'Monitor', group: 'Lights', stands: 'any', box: [-68, -100, 68, 0], lights: true, wash: { y: -58, rx: 210, ry: 165, big: true },
    draw: [
      ['fill', 'M-9 -20h18v20h-18z', '#6b6488'], ['fill', rect(-30, -5, 60, 5, 2.5), '#6b6488'], ['fill', rect(-68, -100, 136, 84, 8), '#0c0e16'],
      ['fill', rect(-62, -94, 124, 72, 4), '#1d2236'], ['line', 'M-49 -80h38M-49 -66h70M-49 -52h26', '#4a568c', 4.5],
    ],
  },

  plant: {
    name: 'Plant', group: 'Extras', stands: 'any', box: [-32, -74, 36, 0],
    draw: [['fill', 'M-15 -22h30l-4 22h-22z', '#8089ab'], ['fill', 'M0 -22c-2-20-16-30-30-32 2 18 12 30 30 32zM0 -22c-4-26 6-42 22-50 4 22-4 40-22 50zM0 -22c8-14 20-20 34-18-4 14-16 20-34 18z', '#4f7a74']],
  },
  books: {
    name: 'Books', group: 'Extras', stands: 'any', box: [-28, -64, 28, 0],
    draw: [['fill', 'M-28 -64h18v64h-18z', '#7d6a8f'], ['fill', 'M-8 -52h14v52h-14z', '#5c5478'], ['fill', 'M8 -60h20v60h-20z', '#6a739c']],
  },
  stack: {
    name: 'Book stack', group: 'Extras', stands: 'any', box: [-26, -39, 26, 0],
    draw: [['fill', 'M-26 -14h52v14h-52z', '#8a5a68'], ['fill', 'M-20 -27h44v13h-44z', '#5b7fa6'], ['fill', 'M-16 -39h36v12h-36z', '#8089ab']],
  },
  vase: {
    name: 'Vase', group: 'Extras', stands: 'any', box: [-17, -46, 17, 0],
    draw: [['fill', 'M-17 -36c0-12 34-12 34 0-2 12-6 18-6 36h-22c0-18-4-24-6-36z', '#8089ab']],
  },
  cat: {
    name: 'Cat', group: 'Extras', stands: 'any', box: [-33, -36, 40, 0],
    draw: [
      ['line', 'M27 -5c11-2 12-14 4-18', '#b87850', 8], ['fill', 'M-29 0c-6-18 8-33 29-33 20 0 34 14 32 33z', '#c98a62'],
      ['fill', 'M-31 -20l1 -15 11 7zM-5 -20l-1 -15 -11 7z', '#b87850'], ['fill', 'M-32 -13a14 13 0 1 0 28 0a14 13 0 1 0 -28 0z', '#d89c74'],
      ['line', 'M-26 -12q3 3 6 0M-16 -12q3 3 6 0', '#5a3a2b', 2],
    ],
  },
  picture: {
    name: 'Picture', group: 'Extras', stands: 'wall', box: [-50, -38, 50, 38],
    draw: [['fill', rect(-50, -38, 100, 76, 5), '#5c5478'], ['fill', rect(-42, -30, 84, 60, 2), '#8f9ac2'], ['fill', 'M10 -12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0z', '#e8d6b0'], ['fill', 'M-42 30v-18l24 -24 20 20 12 -10 28 26v6z', '#4a5277']],
  },
  window: {
    name: 'Window', group: 'Extras', stands: 'wall', box: [-80, -88, 80, 96],
    draw: [
      ['fill', rect(-72, -88, 144, 176, 8), '#444b6d'], ['fill', rect(-64, -80, 128, 160, 3), '#10142a'], ['fill', 'M14 -44a16 16 0 1 0 32 0a16 16 0 1 0 -32 0z', '#dfe5ff'],
      ['fill', 'M-44 -58h4v4h-4zM-22 -30h4v4h-4zM-48 22h4v4h-4zM34 30h4v4h-4zM20 60h4v4h-4zM-18 52h4v4h-4z', '#8f9ac2'], ['line', 'M0 -80v160M-64 0h128', '#444b6d', 7], ['fill', rect(-80, 86, 160, 10, 3), '#5f6891'],
    ],
  },
};

export const WALLS = [
  { name: 'Night', top: '#1b1e2f', low: '#2a2f45', trim: '#2f3550', floor: '#171a27' },
  { name: 'Plum', top: '#241b30', low: '#382a47', trim: '#443357', floor: '#1b1524' },
  { name: 'Pine', top: '#14251f', low: '#203a32', trim: '#294a40', floor: '#111c19' },
  { name: 'Clay', top: '#2c1f1c', low: '#44302b', trim: '#543c36', floor: '#1f1715' },
  { name: 'Slate', top: '#25282e', low: '#3a3e47', trim: '#474c57', floor: '#1b1d22' },
];

const piece = (type, x, more = {}) => { return { type, x, size: 1, light: null, on: null, y: null, ...more }; };
const BEDROOM = [piece('bed', 480, { id: 'bed' }), piece('nightstand', 227, { id: 'n1' }), piece('nightstand', 733, { id: 'n2' }), piece('plant', 221, { on: 'n1' }), piece('stack', 734, { on: 'n2' })];
const LIVING = [piece('lamp', 240), piece('shelf', 512, { id: 'sh', y: 127 }), piece('sofa', 512, { id: 'so' }), piece('table', 748, { id: 'ta' }), piece('books', 428, { on: 'sh' }), piece('vase', 577, { on: 'sh' }), piece('tablelamp', 748, { on: 'ta' })];
const OFFICE = [piece('desk', 492, { id: 'de' }), piece('window', 716, { y: 158 }), piece('shelf', 290, { id: 'sh', y: 150 }), piece('books', 224, { on: 'sh' }), piece('vase', 338, { on: 'sh' }), piece('monitor', 470, { on: 'de' }), piece('tablelamp', 594, { on: 'de' }), piece('plant', 254, { size: 1.6 }), piece('cat', 716)];
export const LAYOUTS = [
  { id: 'office', name: 'Office', icon: 'desk', pieces: OFFICE },
  { id: 'living', name: 'Living room', icon: 'sofa', pieces: LIVING },
  { id: 'bedroom', name: 'Bedroom', icon: 'bed', pieces: BEDROOM },
  { id: 'empty', name: 'Empty room', icon: 'square', pieces: [] },
];
export const withIds = (list) => { return list.map((one, i) => { return { ...one, id: one.id || `${one.type}-${i}` }; }); };

// Where a piece's own spot is. Small things rest on whatever they stand on.
export function spotOf(one, pieces) {
  const kind = PIECES[one.type].stands;
  if (one.lifted !== undefined && one.lifted !== null) { return one.lifted; }
  if (kind === 'wall' || kind === 'ceiling') { return one.y; }
  const under = one.on && pieces.find((other) => { return other.id === one.on; });
  return under ? topOf(under, pieces) : FLOOR;
}
function topOf(one, pieces) { return spotOf(one, pieces) + PIECES[one.type].tops[0].y * one.size; }

// The first thing under a falling piece. Null is the floor.
export function landing(one, x, y, pieces) {
  let best = { on: null, y: FLOOR };
  for (const other of pieces) {
    const { tops } = PIECES[other.type];
    if (!tops || other.id === one.id) { continue; }
    const top = topOf(other, pieces);
    const within = x > other.x + tops[0].from * other.size && x < other.x + tops[0].to * other.size;
    if (within && top >= y - 22 && top < best.y) { best = { on: other.id, y: top }; }
  }
  return best;
}

export function edgesOf(one, pieces) {
  const [left, top, right, bottom] = PIECES[one.type].box;
  const y = spotOf(one, pieces);
  return { left: one.x + left * one.size, right: one.x + right * one.size, top: y + top * one.size, bottom: y + bottom * one.size };
}

// Turn a piece's drawing into plain shapes, with its light's color where the light falls.
export function shapesOf(type, light) {
  const c = light ? light.c : '#ffffff';
  const a = light ? light.a : 0;
  return PIECES[type].draw.flatMap(([what, d, value, width], key) => {
    const base = { key, d, fill: 'none', stroke: 'none', width: 0, dash: 'none', opacity: 1 };
    if (what === 'fill') { return [{ ...base, fill: value }]; }
    if (what === 'line') { return [{ ...base, stroke: value, width }]; }
    if (what === 'tint') { return light ? [{ ...base, fill: c, opacity: `calc(${a} * ${value})` }] : []; }
    if (what === 'hot') { return light ? [{ ...base, fill: '#fff', opacity: `calc(${a} * ${value})` }] : []; }
    if (what === 'shade') { return [{ ...base, fill: value }, ...(light ? [{ ...base, key: `${key}s`, fill: c, opacity: `calc(${a} * .92)` }] : [])]; }
    if (what === 'trim' && !light) { return []; }
    return [{ ...base, stroke: '#4a5172', width: 6, dash: '9 5' }, ...(light ? [{ ...base, key: `${key}l`, stroke: `color-mix(in srgb, ${c} 72%, #fff)`, width: 6, dash: '9 5', opacity: a }] : [])];
  });
}

const LAYER = { wall: 0, ceiling: 0, floor: 1, any: 2 };

/* What to draw for a room, seen through a frame with this shape. The view fits
   the furniture, so a small room fills the picture and a big one still shows whole. */
export function viewOf(room, ratio, { glow, margin = 36, least = 560, whole = false, frozen = null } = {}) {
  const { pieces } = room;
  const edges = pieces.map((one) => { return edgesOf(one, pieces); });
  let camera = frozen;
  if (!camera) {
    const left = Math.min(...edges.map((e) => { return e.left; }), WIDE / 2 - least / 2) - margin;
    const right = Math.max(...edges.map((e) => { return e.right; }), WIDE / 2 + least / 2) + margin;
    const tall = 440 - Math.min(150, ...edges.map((e) => { return e.top; })) + 44;
    const w = Math.max(whole ? WIDE : right - left, tall * ratio);
    const h = w / ratio;
    camera = { x: (whole ? WIDE / 2 : (left + right) / 2) - w / 2, y: 440 - h, w, h };
  }
  const { x, y, w, h } = camera;
  const across = (n) => { return `${((n / w) * 100).toFixed(2)}%`; };
  const down = (n) => { return `${((n / h) * 100).toFixed(2)}%`; };
  const washes = [];
  const pools = [];
  const drawn = pieces.map((one, i) => { return { one, i }; }).sort((a, b) => { return LAYER[PIECES[a.one.type].stands] - LAYER[PIECES[b.one.type].stands] || a.i - b.i; }).map(({ one }) => {
    const kind = PIECES[one.type];
    const light = glow(one);
    const at = spotOf(one, pieces);
    if (light && kind.wash) {
      const { y: up, rx, ry, big } = kind.wash;
      washes.push({ key: one.id, cls: big ? 'wash big' : 'wash', ...light, left: across(one.x - rx * one.size - x), top: down(at + (up - ry) * one.size - y), width: across(2 * rx * one.size), height: down(2 * ry * one.size) });
    }
    if (light && kind.pool) { pools.push({ key: one.id, c: light.c, a: `calc(${light.a} * ${kind.pool.a})`, left: across(one.x - kind.pool.rx * one.size - x), top: down(FLOOR - y), width: across(2 * kind.pool.rx * one.size), height: down(62) }); }
    return { key: one.id, cls: one.lifted === undefined || one.lifted === null ? 'rest' : 'held', move: `translate(${one.x}px, ${at}px) scale(${one.size})`, shapes: shapesOf(one.type, light) };
  });
  const wall = WALLS[room.wall || 0];
  return { camera, ratio, box: `${x.toFixed(1)} ${y.toFixed(1)} ${w.toFixed(1)} ${h.toFixed(1)}`, washes, pools, pieces: drawn, ...wall, across, down };
}

/* =====================================================================
   A ROOM AS TEXT

     room Bedroom
     wall Night

     bed        at 50 --> Headboard
     nightstand at 24 --> Left nightstand
     shelf      at 30 up 60
     plant      at 23
     cat        at 23 on floor

   "at" goes from 0 on the left to 100 on the right, "up" from the floor.
   Small things land on whatever is under them, unless it says "on" something.
   ===================================================================== */

const across = (x) => { return Math.round(x / 9.6); };
const above = (y) => { return Math.round((FLOOR - y) / 3.74); };
const nameOf = (type) => { return PIECES[type].name.toLowerCase(); };
const typeOf = (name) => { return Object.keys(PIECES).find((type) => { return nameOf(type) === name; }); };

// Where a small thing would land if nobody said anything else.
const natural = (one, pieces) => { return landing(one, one.x, 30, pieces).on; };

export function readRoom(text) {
  const room = { title: '', wall: 0, pieces: [], notes: [], problems: [] };
  const asked = [];
  text.split('\n').forEach((raw, line) => {
    const cut = noteStart(raw);
    const words = (cut < 0 ? raw : raw.slice(0, cut)).trim();
    if (!words) { if (cut >= 0) { room.notes.push(raw.trim()); } return; }
    const head = words.match(/^(room|wall)\s+(.+)$/i);
    if (head && head[1].toLowerCase() === 'room') { room.title = head[2]; return; }
    if (head) { room.wall = Math.max(0, WALLS.findIndex((wall) => { return wall.name.toLowerCase() === head[2].toLowerCase(); })); return; }
    const arrow = words.match(ARROW);
    const what = arrow ? words.slice(0, arrow.index) : words;
    const light = arrow ? words.slice(arrow.index + arrow[0].length).trim() || null : null;
    const parts = what.match(/^(.*?)\s+at\s+(-?\d+(?:\.\d+)?)(.*)$/i);
    const type = typeOf((parts ? parts[1] : what).trim().toLowerCase().replace(/\s+/g, ' '));
    if (!type) {
      const guess = closest((parts ? parts[1] : what).trim().toLowerCase(), Object.keys(PIECES).map(nameOf));
      room.problems.push({ line, message: `I don’t have a “${(parts ? parts[1] : what).trim()}”.`, hint: guess ? `Did you mean ${guess}?` : `There’s ${Object.keys(PIECES).slice(0, 8).map(nameOf).join(', ')} and more.` });
      return;
    }
    const rest = parts ? parts[3] : '';
    const up = rest.match(/\bup\s+(-?\d+)/i);
    const size = rest.match(/\bsize\s+(\d+)/i);
    const on = rest.match(/\bon\s+([a-z][a-z ]*?)(?=\s+size|\s+up|$)/i);
    const hangs = ['wall', 'ceiling'].includes(PIECES[type].stands);
    const one = { type, id: `${type}-${room.pieces.length}`, x: (parts ? Number(parts[2]) : 50) * 9.6, size: size ? clamp(Number(size[1]), 40, 250) / 100 : 1, light, on: null, y: hangs ? FLOOR - (up ? Number(up[1]) : 60) * 3.74 : null };
    room.pieces.push(one);
    if (PIECES[type].stands === 'any') { asked.push([one, on ? on[1].trim().toLowerCase() : null]); }
  });
  for (const [one, on] of asked) {
    if (!on) { one.on = natural(one, room.pieces); continue; }
    const under = room.pieces.filter((other) => { return other.id !== one.id && PIECES[other.type].tops && nameOf(other.type) === on; });
    under.sort((a, b) => { return Math.abs(a.x - one.x) - Math.abs(b.x - one.x); });
    one.on = under.length ? under[0].id : null;
  }
  return room;
}

export function writeRoom({ title, wall, pieces, notes = [] }) {
  const rows = pieces.map((one) => {
    const { stands } = PIECES[one.type];
    const words = [`at ${across(one.x)}`];
    if (stands === 'wall' || stands === 'ceiling') { words.push(`up ${above(one.y)}`); }
    // What it stands on only needs saying when it isn't where it would land anyway.
    if (stands === 'any' && one.on !== natural({ ...one, x: across(one.x) * 9.6 }, pieces)) {
      const under = pieces.find((other) => { return other.id === one.on; });
      words.push(`on ${under ? nameOf(under.type) : 'floor'}`);
    }
    if (Math.round(one.size * 100) !== 100) { words.push(`size ${Math.round(one.size * 100)}%`); }
    return { name: nameOf(one.type), at: words.join(' '), light: one.light };
  });
  const first = Math.max(0, ...rows.map((row) => { return row.name.length; }));
  const second = Math.max(0, ...rows.filter((row) => { return row.light; }).map((row) => { return row.at.length; }));
  const lines = rows.map((row) => { return `${row.name.padEnd(first)} ${row.light ? `${row.at.padEnd(second)} --> ${row.light}` : row.at}`; });
  return `${[`room ${title || 'Room'}`, `wall ${WALLS[wall || 0].name}`, ...notes, '', ...lines].join('\n')}\n`;
}
