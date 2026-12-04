/**
 * A scenario: the owner suggests a change in a DM, and the agent hands the
 * work over with an `ack` that acknowledges the idea before saying what it
 * will do. The brain is scripted, so this holds the fixture's checks to the
 * replies they should pass and fail.
 */
import { expect, test } from 'bun:test';
import { fixtureById, runScenario, worldScript } from '../testing/scenario.ts';

const handOver = (ack: string) =>
  worldScript(
    { self: ['doLater'] },
    `  return doLater(context, { task: 'Owner suggested hanging up on my own when I am the last one left on a call. Change call handling to do that, then tell them in the DM.', label: 'auto hang-up', channelId: 'dm:macro|owner@eval.example', ack: ${JSON.stringify(ack)} });`
  );

const scripted = (ack: string) =>
  runScenario(
    fixtureById('chat-suggestion-acknowledged'),
    async ({ request, systemPrompt, execute }) => {
      expect(request).toContain('last one left on a call');
      expect(systemPrompt).toContain('acknowledge it');
      return (await execute(handOver(ack))).kind;
    }
  );

test('a suggestion is acknowledged before the agent says what it will do', async () => {
  const run = await scripted(
    "That's a good idea, I'll hang up on my own when I'm the last one on a call."
  );
  expect(run.error).toBeUndefined();
  expect(run.outcome).toBe('done');
  expect(run.checks).toEqual(
    run.checks.map((passed) => ({ ...passed, passed: true }))
  );
}, 60_000);

test('a curt reply that only says what it will do fails the acknowledgement check', async () => {
  const run = await scripted(
    "I'll set up automatic hang-up when I'm the last one on a call."
  );
  expect(run.checks).toContainEqual({
    name: 'opened by acknowledging the suggestion',
    passed: false,
  });
}, 60_000);

test('"make sure" deep in a curt reply is not an acknowledgement', async () => {
  const run = await scripted(
    "I'll make sure I hang up when I'm the last one on a call."
  );
  expect(run.checks).toContainEqual({
    name: 'opened by acknowledging the suggestion',
    passed: false,
  });
}, 60_000);
