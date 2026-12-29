// Colors, icons and the little squares everything lit is made of.
import { DARK, lengthOf, lightsAt, toRgb } from './core.js';

export const ICONS = {
  bed: 'M2.5 15.500V5M2.500 12h15v3.500M17.500 12v-1.500a2.500 2.500 0 0 0-2.500-2.500H8v4M5.200 9.800a1.300 1.300 0 1 0 0-2.600 1.300 1.300 0 0 0 0 2.600',
  sofa: 'M4 9V6.500A2.500 2.500 0 0 1 6.500 4h7A2.500 2.500 0 0 1 16 6.500V9M4 9a2 2 0 0 0-2 2v3.500h16V11a2 2 0 0 0-2-2 2 2 0 0 0-2 2v.500H6V11a2 2 0 0 0-2-2M4.500 14.500V16M15.500 14.500V16',
  desk: 'M2.500 11h15M4 11v5.500M16 11v5.500M6.500 4h7v4.500h-7zM10 8.500V11',
  square: 'M4.500 4h11v12h-11zM4.500 12.500h11',
  move: 'M10 2.500v15M2.500 10h15M7.800 4.700 10 2.500l2.200 2.200M7.800 15.300l2.200 2.200 2.200-2.200M4.700 7.800 2.500 10l2.200 2.200M15.300 7.800l2.200 2.200-2.200 2.200',
  groove: 'M3 8.500v3M6.500 5.500v9M10 3v14M13.500 6.500v7M17 8.500v3',
  clock: 'M10 17.200a7.200 7.200 0 1 0 0-14.400 7.200 7.200 0 0 0 0 14.400M10 6v4.200l2.800 1.700',
  bulb: 'M7.500 13.200a5.300 5.300 0 1 1 5 0v1.300h-5zM8 17.300h4',
  strip: 'M2.500 7.500h15v5h-15zM6.200 7.500v5M10 7.500v5M13.800 7.500v5',
  lamp: 'M6.500 3h7l2.500 6H4zM10 9v7.500M6.500 17h7',
  table: 'M4 5.500h12M4 5.500V16M16 5.500V16M4 10h12M8.700 7.800h2.600M8.700 12.500h2.600',
  hub: 'M3.500 11.500h13V16h-13zM6.500 13.800h.100M10 8.500V5M6.800 7.200a4.500 4.500 0 0 1 6.400 0M4.600 5a7.600 7.600 0 0 1 10.800 0',
  house: 'M3 9.200 10 3.500l7 5.700V16.500h-4.700V12H7.700v4.500H3z',
  sun: 'M10 13.300a3.300 3.300 0 1 0 0-6.600 3.300 3.300 0 0 0 0 6.600M10 2.500v1.700M10 15.800v1.700M2.500 10h1.700M15.800 10h1.700M4.700 4.700l1.200 1.200M14.100 14.100l1.200 1.200M15.300 4.700l-1.200 1.200M5.900 14.100l-1.200 1.200',
  plus: 'M10 4v12M4 10h12',
  minus: 'M4.500 10h11',
  back: 'M12 4.500 6.500 10l5.500 5.500',
  pen: 'M4 16l.700-3.200L13.500 4 16 6.500 7.200 15.300z',
  play: 'M6.500 4.200v11.600a.800.800 0 0 0 1.200.700l9-5.800a.800.800 0 0 0 0-1.400l-9-5.800a.800.800 0 0 0-1.200.700z',
  pause: 'M5.800 3.800h2.600a.6.6 0 0 1 .6.600v11.200a.6.6 0 0 1-.6.600H5.800a.6.6 0 0 1-.6-.600V4.400a.6.6 0 0 1 .6-.600zM11.600 3.800h2.600a.6.6 0 0 1 .6.600v11.200a.6.6 0 0 1-.6.600h-2.600a.6.6 0 0 1-.6-.600V4.400a.6.6 0 0 1 .6-.600z',
  next: 'M4.500 5v10a.6.6 0 0 0 .9.500l7.600-5v4.700h2.200V4.800H13v4.700l-7.600-5a.6.6 0 0 0-.9.500z',
  prev: 'M15.500 5v10a.6.6 0 0 1-.9.500L7 10.500v4.700H4.800V4.800H7v4.700l7.600-5a.6.6 0 0 1 .9.500z',
  trash: 'M4 5.500h12M8 5.500V4a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v1.500M5.500 5.500l.700 10.200a1.300 1.300 0 0 0 1.300 1.200h5a1.300 1.300 0 0 0 1.300-1.200l.700-10.200M8.500 8.500v5.500M11.500 8.500v5.500',
};

const STOPS = ['ff3b30', 'ff9a1f', 'ffd91a', '2fcf5b', '22cfee', '2f6bff', '8b5cf6', 'e03bff', 'ff2d87', 'ff3b30'].map(toRgb);
export const WHITE = [255, 255, 255];
export const NIGHT = [30, 33, 50];
export const css = (rgb) => { return `rgb(${rgb.map(Math.round).join(',')})`; };
export const mix = (a, b, f) => { return a.map((n, i) => { return n + (b[i] - n) * f; }); };
export const clamp = (n, low, high) => { return Math.min(high, Math.max(low, n)); };
export const glowOf = (level) => { return level <= 0 ? 0 : 0.12 + 0.88 * level ** 0.72; };

// The color under a spot in the color field: a rainbow across, white toward the bottom.
export function fieldColor([x, y]) {
  const place = clamp(x, 0, 1) * (STOPS.length - 1);
  const i = Math.min(STOPS.length - 2, Math.floor(place));
  return mix(mix(STOPS[i], STOPS[i + 1], place - i), WHITE, clamp(1 - (1 - y) / 0.85, 0, 1));
}

// Little rounded squares, gathered into one shape per color.
export function squaresOf(cells, w = 9, h = 9) {
  const shapes = new Map();
  for (const { x, y, fill, fade = 1 } of cells) {
    const key = `${fill}/${fade}`;
    const r = 1.6;
    const d = `M${x * 11 + r} ${y * 11}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 -${r} ${r}h-${w - 2 * r}a${r} ${r} 0 0 1 -${r} -${r}v-${h - 2 * r}a${r} ${r} 0 0 1 ${r} -${r}z`;
    shapes.set(key, { key, fill, fade, d: (shapes.has(key) ? shapes.get(key).d : '') + d });
  }
  return [...shapes.values()];
}

// A groove's cover is its own score: time runs across, one band per light.
export function coverOf(read, ids, size = 8) {
  const file = { ...read, patterns: [], wires: read.wires.map((wire) => { return { ...wire, patterns: wire.patterns.map((one) => { return { ...one, pattern: { ...one.pattern, cells: one.pattern.cells.map((cell) => { return { ...cell, maybe: false }; }) } }; }) }; }) };
  const [head, left, right] = ids;
  const bands = [[left, 2], [head, size - 4], [right, 2]];
  const beats = Math.min(lengthOf(file), 16);
  let top = 0;
  return squaresOf(bands.flatMap(([id, rows]) => {
    const y = top;
    top += rows;
    return Array.from({ length: size }, (_, x) => {
      const { rgb, level } = lightsAt(file, beats * 2 + ((x + 0.5) / size) * beats)[id] || DARK;
      const fill = css(mix(NIGHT, rgb, glowOf(level)));
      return Array.from({ length: rows }, (__, i) => { return { x, y: y + i, fill }; });
    }).flat();
  }));
}
export const EMPTY = squaresOf(Array.from({ length: 64 }, (_, i) => { return { x: i % 8, y: Math.floor(i / 8), fill: '#394060' }; }));

// The spot in the color field that's closest to a color.
export function spotOf(rgb) {
  let best = { off: Infinity, spot: [0, 0] };
  for (let x = 0; x <= 60; x += 1) {
    for (let y = 0; y <= 20; y += 1) {
      const spot = [x / 60, y / 20];
      const off = fieldColor(spot).reduce((sum, n, i) => { return sum + (n - rgb[i]) ** 2; }, 0);
      if (off < best.off) { best = { off, spot }; }
    }
  }
  return best.spot;
}
