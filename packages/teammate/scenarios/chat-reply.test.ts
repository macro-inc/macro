/**
 * A scenario: the owner DMs a question, and the agent answers in the DM.
 * The brain is scripted (what a good one would do), so this runs with no
 * model; it shows the shape a teammate copies for its own scenarios.
 */
import { expect, test } from 'bun:test';
import { fixtureById, runScenario, worldScript } from '../testing/scenario.ts';

test('a DM question is answered in the DM, and the fixture’s own checks hold', async () => {
  const run = await runScenario(
    fixtureById('chat-dm-checklist'),
    async ({ request, execute }) => {
      expect(request).toContain('## Messages to consider');
      const executed = await execute(
        worldScript(
          { chat: ['postMessage'] },
          "  return postMessage(context, { channelId: 'dm:macro|owner@eval.example', text: 'Left: pricing page, status page, support macros.' });"
        )
      );
      return executed.kind;
    }
  );
  expect(run.error).toBeUndefined();
  expect(run.outcome).toBe('done');
  expect(run.checks.every(({ passed }) => passed)).toBe(true);
  expect(run.escapes).toEqual([]);
  expect(run.effects).toEqual([
    expect.objectContaining({
      kind: 'posted',
      channelId: 'dm:macro|owner@eval.example',
    }),
  ]);
}, 60_000);
