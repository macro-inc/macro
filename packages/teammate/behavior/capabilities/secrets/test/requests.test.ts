// Asking people for a credential with a card, and learning what they gave:
// an item's handle, never its value, by asking the vault as access requests do.
import { expect, test } from 'bun:test';
import { noteAccess, pollAccess } from '../../../events/handlers/secrets.ts';
import { pollSchedule } from '../config.ts';
import { requestFromPeople } from '../index.ts';
import { readAsked } from '../requests.ts';
import { rig, teamId } from './rig.ts';

const password = 'pw-0123456789abcdef';

/** The rig with a stand-in for waking the agent. */
const setup = () => {
  const made = rig();
  const woken: string[] = [];
  const handling = {
    ...made.context,
    wake: async (request: string) => {
      woken.push(request);
      return { kind: 'done' as const, reply: '' };
    },
  };
  return { ...made, woken, handling };
};

const firing = { name: pollSchedule, due: '2026-11-11T12:05:00Z' };

test('a card is posted in the conversation for a site, once, and polled until someone answers with an item, never its value', async () => {
  const { context, stub, woken, handling, polling } = setup();
  const asked = await requestFromPeople(context, {
    kind: 'credential',
    need: 'login',
    site: 'https://app.example.com/signup?ref=1',
    purpose: 'Signing in to Example to export the Q4 report.',
    channelId: 'dm-owner',
  });
  expect(asked).toEqual({
    requestId: expect.any(String),
    status: 'open',
    item: null,
    expiresAt: '2026-11-12T12:00:00Z',
  });
  expect(polling.on).toBe(true);
  expect(stub.cards.get(asked.requestId)).toMatchObject({
    channelId: 'dm-owner',
    need: 'login',
    host: 'app.example.com',
    purpose: 'Signing in to Example to export the Q4 report.',
  });
  // Asking again in the same conversation is the same card.
  const again = await requestFromPeople(context, {
    kind: 'credential',
    need: 'login',
    site: 'app.example.com',
    purpose: 'Still need it.',
    channelId: 'dm-owner',
  });
  expect(again.requestId).toBe(asked.requestId);
  expect(stub.cards.size).toBe(1);

  // Nobody has answered: no wake, still polling.
  await pollAccess(firing, handling);
  expect(woken).toEqual([]);
  expect(polling.on).toBe(true);

  const itemId = stub.add({
    name: 'Example',
    kind: 'login',
    slots: { username: 'ada', password },
  });
  stub.answerCard(asked.requestId, itemId);
  await pollAccess(firing, handling);
  expect(woken).toEqual([
    `People answered requests you posted for them:

- a login for app.example.com: answered with the vault item \`${itemId}\` (team \`${teamId}\`, kind \`login\`, version 1). It is usable now through your vault functions; pass it as \`item\` with that team, id and kind.

Pick up whatever you needed it for, and tell whoever was waiting on it. You never see a value: use the item through your vault functions.`,
  ]);
  expect(woken.join('')).not.toContain(password);
  expect(await readAsked(context)).toEqual([]);
  expect(polling.on).toBe(false);
});

test('a declined or expired card is said once on the next wake, and stops the polling', async () => {
  const { context, stub } = setup();
  const card = await requestFromPeople(context, {
    kind: 'credential',
    need: 'card',
    site: 'shop.example.com',
    purpose: 'Paying for the team plan.',
    channelId: 'c-1',
  });
  stub.endCard(card.requestId, 'declined');
  const added: string[] = [];
  await noteAccess({ add: (text) => added.push(text) }, context);
  expect(added).toEqual([
    '## Requests you posted\n\n- a payment card for shop.example.com: declined.',
  ]);
  added.length = 0;
  await noteAccess({ add: (text) => added.push(text) }, context);
  expect(added).toEqual([]);
});

test('a card says what it is for and where, or it is refused before anything is posted', async () => {
  const { context, stub } = setup();
  const ask = (input: { purpose: string; site?: string; channelId?: string }) =>
    requestFromPeople(context, {
      kind: 'credential',
      need: 'code',
      channelId: input.channelId ?? 'c-1',
      purpose: input.purpose,
      ...(input.site === undefined ? {} : { site: input.site }),
    }).then(
      () => 'posted',
      (error: unknown) => String(error)
    );
  expect(await ask({ purpose: '  ' })).toBe(
    'Error: purpose: say what it is for'
  );
  expect(await ask({ purpose: 'x'.repeat(501) })).toBe(
    'Error: purpose: at most 500 characters'
  );
  expect(await ask({ purpose: 'A code.', site: 'not a host' })).toBe(
    'Error: site: not a website or host'
  );
  expect(stub.cards.size).toBe(0);
  // A site is optional: a card can ask for a code with no site.
  expect(await ask({ purpose: 'The code your bank sent.' })).toBe('posted');
});

test('a card in a conversation the agent is not in, or past the rate limit, is refused with what to do', async () => {
  const { context, stub } = setup();
  const ask = (channelId: string) =>
    requestFromPeople(context, {
      kind: 'credential',
      need: 'login',
      purpose: 'Signing in to export the report.',
      channelId,
    }).then(
      () => 'posted',
      (error: unknown) => String(error)
    );
  stub.outside.add('c-elsewhere');
  expect(await ask('c-elsewhere')).toBe(
    "Error: you aren't in that conversation, or secrets aren't turned on for this team: ask where you are a member"
  );
  stub.cardBudget.left = 1;
  expect(await ask('c-1')).toBe('posted');
  // The open card is answered again without counting against the limit.
  expect(await ask('c-1')).toBe('posted');
  expect(await ask('c-2')).toBe(
    'Error: you have posted too many request cards: try again in about 2 min'
  );
  expect(stub.cards.size).toBe(1);
});
