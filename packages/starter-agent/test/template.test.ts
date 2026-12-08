// What this repository gives the teammate package to read: its screen, and
// the standing instructions its charter is composed around. These tests run
// in every teammate's repository, which starts as this template and then
// becomes the teammate's own: they check the shape the package reads, never
// the template's starting values (its screen's questions, its standing
// instructions).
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
  expect(Object.keys(screen.questions).length).toBeGreaterThan(0);
});

test("the charter is Macro's base, then the principles, then AGENT.md's standing instructions", async () => {
  const standing = await Bun.file(join(root, 'AGENT.md')).text();
  const principles = starterPrinciples(undefined);
  const composed = charter({ principles, standing });

  expect(composed.startsWith('# From Macro, who made you\n')).toBe(true);
  expect(composed).toContain(`\n\n${principles.replace(/\n$/, '')}`);
  if (standing.trim() !== '')
    expect(
      composed.endsWith(`# From your owner\n\n${standing.replace(/\n$/, '')}`)
    ).toBe(true);
});
