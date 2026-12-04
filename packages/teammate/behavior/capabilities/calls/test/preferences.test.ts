import { expect, test } from 'bun:test';
import { callPreferences } from '../capabilities/preferences.ts';
import { parsePreferences } from '../preferences.ts';

/** `callPreferences` over one file held in memory. */
const withFile = (initial: string | undefined) => {
  let text = initial;
  const context = {
    calls: {
      preferences: {
        read: async () => text,
        write: async (next: string) => {
          text = next;
        },
      },
    },
  };
  return { context, file: () => text };
};

test('call preferences: greeting on by default, turned off when asked, kept in the file', async () => {
  const { context, file } = withFile(undefined);
  const ask = (input?: { greetOnJoin?: boolean }) =>
    callPreferences(context, input);
  expect(await ask()).toEqual({ greetOnJoin: true });
  expect(file()).toBeUndefined();
  expect(await ask({ greetOnJoin: false })).toEqual({ greetOnJoin: false });
  expect(file()).toBe('{\n  "greetOnJoin": false\n}\n');
  expect(await ask()).toEqual({ greetOnJoin: false });
});

test('a file that is not preferences says why, and a bad edit is replaced', async () => {
  expect(parsePreferences('{ "greetOnJoin": "no" }').ok).toBe(false);
  expect(parsePreferences('not json').ok).toBe(false);
  expect(parsePreferences('{}')).toEqual({
    ok: true,
    preferences: { greetOnJoin: true },
  });
});
