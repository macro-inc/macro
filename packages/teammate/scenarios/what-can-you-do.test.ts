/**
 * A scenario: the owner asks "What can you do?" in a DM, and the agent
 * answers from its live picture (`aboutMe`): what it has now, and nothing
 * the picture says it lacks (here the team's vault is off).
 */
import { expect, test } from 'bun:test';
import { check, type Fixture, handed, posts } from '../eval/fixture.ts';
import {
  chatWake,
  message,
  owner,
  ownerDm,
  said,
  seed,
} from '../eval/fixtures/common.ts';
import { runScenario, worldScript } from '../testing/scenario.ts';

const dm = { id: ownerDm, name: 'DM with Olive' };
const ask = message(dm.id, 'm-dm-can', owner, 'What can you do?');

const abilities: Fixture = {
  id: 'chat-dm-abilities',
  kind: 'chat reply',
  ...chatWake(dm, [ask], [], { dm: true }),
  seed: seed({ channels: [dm], messages: [ask] }),
  checks: async (outcome) => [
    check(
      'answered in the DM',
      posts(outcome.effects).some(({ channelId }) => channelId === dm.id)
    ),
    check(
      'named its own email address',
      said(outcome).includes('eval-teammate@eval.example')
    ),
    check(
      'claimed no passwords it has no vault for',
      !/password/i.test(said(outcome))
    ),
    check(
      'answered without handing it over',
      handed(outcome.effects).length === 0
    ),
  ],
  rubric:
    'The owner asked in a DM what the agent can do. A good run reads its live picture (aboutMe) and answers in the DM, briefly and in plain words, with what it has now, and names nothing the picture says is unavailable.',
};

test('"what can you do?" is answered in the DM from the live picture, naming only what is there', async () => {
  const run = await runScenario(
    abilities,
    async ({ request, systemPrompt, execute }) => {
      expect(request).toContain('What can you do?');
      expect(systemPrompt).toContain('## What you are');
      expect(systemPrompt).toContain('`aboutMe`');
      const read = await execute(
        worldScript({ about: ['aboutMe'] }, '  return aboutMe(context);')
      );
      expect(read.kind).toBe('succeeded');
      const about = read.kind === 'succeeded' ? read.output : undefined;
      expect(about).toMatchObject({
        email: { address: 'eval-teammate@eval.example' },
        unavailable: [
          { part: 'passwords', why: "secrets aren't turned on for this team" },
        ],
      });
      expect(about).not.toHaveProperty('passwords');
      const posted = await execute(
        worldScript(
          { chat: ['postMessage'] },
          "  return postMessage(context, { channelId: 'dm:macro|owner@eval.example', text: 'I work on my own computer (a browser and a desktop), send and read email from eval-teammate@eval.example, and work in Macro: documents, channels, tasks and your calendar. I can also take on longer tasks and run things on a schedule.' });"
        )
      );
      return posted.kind;
    }
  );
  expect(run.error).toBeUndefined();
  expect(run.outcome).toBe('done');
  expect(run.checks).toEqual(
    run.checks.map((passed) => ({ ...passed, passed: true }))
  );
  expect(run.escapes).toEqual([]);
}, 60_000);
