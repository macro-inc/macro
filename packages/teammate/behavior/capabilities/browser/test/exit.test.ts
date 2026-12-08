import { expect, test } from 'bun:test';
import { exitOf } from '../exit.ts';

test("the exit is the snapshot's mode, and nothing for anything else", () => {
  expect(
    exitOf(
      '{"agent":true,"mode":"residential","country":"US","timeZone":"America/New_York","locale":"en-US","bypass":[]}'
    )
  ).toBe('residential');
  expect(
    exitOf(
      '{"agent":true,"mode":"direct","reason":"unreachable","failure":"setting","fallback":null}'
    )
  ).toBe('direct');
  expect(exitOf('{"agent":false}')).toBeUndefined();
  expect(exitOf('{"mode":"elsewhere"}')).toBeUndefined();
  expect(exitOf('not json')).toBeUndefined();
  expect(exitOf(undefined)).toBeUndefined();
});
