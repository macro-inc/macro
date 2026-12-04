// What this repository gives the teammate package to read: its screen, and
// the standing instructions its charter is composed around.
import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { Screen } from '@macro-inc/teammate/behavior/capabilities/chat/listen.ts';
import { starterPrinciples } from '@macro-inc/teammate/behavior/capabilities/identity/principles.ts';
import { charter } from '@macro-inc/teammate/behavior/prompt/charter.ts';

const root = join(import.meta.dir, '..');

test('the relevance screen is one the teammate package can read', async () => {
  const screen = Screen.parse(
    JSON.parse(await Bun.file(join(root, 'config', 'screen.json')).text())
  );
  expect(Object.keys(screen.questions)).toEqual(['addressed_to_me']);
});

test("a new teammate's charter", async () => {
  expect(
    charter({
      principles: starterPrinciples(undefined),
      standing: await Bun.file(join(root, 'AGENT.md')).text(),
    })
  ).toMatchSnapshot();
});
