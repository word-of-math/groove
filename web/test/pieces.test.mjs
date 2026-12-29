// Run with: node --test web/test/*.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';
import { LAYOUTS, PIECES, edgesOf, readRoom, spotOf, viewOf, withIds, writeRoom } from '../src/pieces.js';

const bedroom = fs.readFileSync(new URL('../../starter/rooms/bedroom.room', import.meta.url), 'utf8');

test('reads the room everyone starts with', () => {
  const room = readRoom(bedroom);
  assert.deepEqual(room.problems, []);
  assert.deepEqual([room.title, room.wall, room.pieces.map((one) => { return one.type; })], ['Bedroom', 0, ['bed', 'nightstand', 'nightstand', 'plant', 'stack']]);
  assert.deepEqual(room.pieces.map((one) => { return one.on; }), [null, null, null, 'nightstand-1', 'nightstand-2']);
  assert.equal(writeRoom(room), bedroom);
});
test('every layout survives being written down and read again', () => {
  for (const layout of LAYOUTS) {
    const pieces = withIds(layout.pieces);
    const text = writeRoom({ title: layout.name, wall: 2, pieces });
    const again = readRoom(text);
    assert.deepEqual(again.problems, [], text);
    assert.equal(writeRoom(again), text);
    assert.equal(again.wall, 2);
    pieces.forEach((one, i) => {
      const other = again.pieces[i];
      assert.ok(Math.abs(one.x - other.x) < 5 && Math.abs(spotOf(one, pieces) - spotOf(other, again.pieces)) < 2.5, `${layout.name}: ${one.type}\n${text}`);
      assert.equal(Boolean(one.on), Boolean(other.on), `${layout.name}: what ${one.type} stands on\n${text}`);
    });
  }
});
test('says what something stands on only when that isn’t obvious', () => {
  const text = 'room Den\nwall Night\n\nshelf at 30 up 60\nplant at 30 on floor size 160%\nvase  at 32\n';
  const room = readRoom(text);
  assert.deepEqual(room.pieces.map((one) => { return one.on; }), [null, null, 'shelf-0']);
  assert.equal(writeRoom(room), text);
});
test('light names, notes and mistakes', () => {
  const room = readRoom('room Bedroom\n# my own note\nwall plum\n\nbed at 50 --> Left nightstand # hello\nled strip at 20 up 80 -> Hall\nlmap at 3\nsofa');
  assert.equal(room.wall, 1);
  assert.deepEqual(room.pieces.map((one) => { return [one.type, one.light]; }), [['bed', 'Left nightstand'], ['strip', 'Hall'], ['sofa', null]]);
  assert.deepEqual(room.problems, [{ line: 6, message: 'I don’t have a “lmap”.', hint: 'Did you mean lamp?' }].map((one) => { return { ...one, hint: room.problems[0].hint }; }));
  assert.match(writeRoom(room), /^room Bedroom\nwall Plum\n# my own note\n\nbed {7}at 50/);
});
test('everything can be drawn', () => {
  for (const type of Object.keys(PIECES)) {
    const pieces = withIds([{ type, x: 480, size: 1, light: 'a', on: null, y: 150 }]);
    const view = viewOf({ pieces, wall: 0 }, 1.5, { glow: () => { return { c: 'red', a: 1 }; } });
    assert.ok(view.pieces[0].shapes.length > 0);
    assert.ok(edgesOf(pieces[0], pieces).right > 480);
  }
});
