// Asking people for a credential with a card, and learning what they gave:
// an item's handle, never its value, by asking the vault as access requests do.
import { expect, test } from 'bun:test';
import {
  answeredHint,
  noteAccess,
  pollAccess,
} from '../../../events/handlers/secrets.ts';
import { type Body, textOf } from '../../chat/macro.ts';
import type { Receipt } from '../../chat/receipts.ts';
import { pollSchedule } from '../config.ts';
import { requestFromPeople, requestSecretAccess } from '../index.ts';
import { readAsked } from '../requests.ts';
import { rig, teamId } from './rig.ts';

const password = 'pw-0123456789abcdef';

/**
 * The rig with a stand-in for waking the agent: every wake is `wake-1`, and
 * posts in the conversations `postsIn` holds. What else is posted, with no
 * model turn, lands in `notices`.
 */
const setup = () => {
  const made = rig();
  const woken: string[] = [];
  const postsIn = new Set<string>();
  const receipts = new Map<string, Receipt[]>();
  const notices: (readonly [string, string])[] = [];
  const handling = {
    ...made.context,
    wake: async (request: string) => {
      woken.push(request);
      receipts.set(
        'wake-1',
        [...postsIn].map((channelId) => ({
          kind: 'post' as const,
          channelId,
          messageId: `m-${channelId}`,
          at: '2026-11-11T12:05:00Z',
        }))
      );
      return { kind: 'done' as const, reply: 'Done.' };
    },
    wakes: { of: () => 'wake-1' },
    receipts: {
      of: async (wakeId: string) => receipts.get(wakeId) ?? [],
      clear: async (wakeId: string) => {
        receipts.delete(wakeId);
      },
    },
    chat: {
      send: async (channelId: string, text: Body) => {
        notices.push([channelId, textOf(text)]);
        return { channelId, messageId: `n-${notices.length}` };
      },
    },
  };
  return { ...made, woken, handling, postsIn, notices };
};

/** Lets the work a wake started after it end. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

const firing = { name: pollSchedule, due: '2026-11-11T12:05:00Z' };

test('a card is posted in the conversation for a site, once, and polled until someone answers with an item, never its value', async () => {
  const { context, stub, woken, handling, polling, notices } = setup();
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
    link: 'https://macro.com/app/channel/dm-owner',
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
    `Requests you posted for people have ended:

- a login for app.example.com (you asked: "Signing in to Example to export the Q4 report.", in https://macro.com/app/channel/dm-owner): answered with the vault item \`${itemId}\` (team \`${teamId}\`, kind \`login\`, version 1). It is usable now through your vault functions; pass it as \`item\` with that team, id and kind.

Pick up the work you asked for each one for, and tell the people in the conversation each card is in what came of it, with a post or a reply there, before you end: with an item, say you have it and carry on, handing it to any task of yours waiting on it; declined or expired, say what you will do instead. If you post nothing there, a plain notice of the outcome is posted for you. You never see a value: use the item through your vault functions.`,
  ]);
  expect(woken.join('')).not.toContain(password);
  expect(await readAsked(context)).toEqual([]);
  expect(polling.on).toBe(false);
  // The wake posted nothing in the DM, so the outcome is posted there for it.
  await settled();
  expect(notices).toEqual([
    [
      'dm-owner',
      `What came of the requests I posted here:

- a login for app.example.com ("Signing in to Example to export the Q4 report."): answered with a vault item.`,
    ],
  ]);
});

test('cards answered and declined in quick succession during a wake about something else each wake the agent, once, when the hint arrives', async () => {
  const { context, stub, woken, handling, polling, notices, postsIn } = setup();
  const ask = (need: 'card' | 'login', channelId: string, purpose: string) =>
    requestFromPeople(context, {
      kind: 'credential',
      need,
      site: 'shop.example.com',
      purpose,
      channelId,
    });
  const card = await ask('card', 'c-1', 'Paying for the team plan.');
  const login = await ask('login', 'c-1', 'Signing in to the shop.');
  const other = await ask('login', 'c-2', 'Signing in for the other team.');
  const itemId = stub.add({
    name: 'Shop',
    kind: 'login',
    slots: { username: 'ada', password },
  });
  stub.answerCard(card.requestId, itemId);
  stub.answerCard(login.requestId, itemId);
  stub.endCard(other.requestId, 'declined');

  // A wake about a new message comes first: it is told nothing of the
  // cards, and leaves them for their own wake.
  const added: string[] = [];
  await noteAccess({ add: (text) => added.push(text) }, context);
  expect(added).toEqual([]);
  expect(await readAsked(context)).toHaveLength(3);

  // The three hints, and the schedule, arrive together: one wake says all.
  // It tells the first conversation, and says nothing in the second.
  postsIn.add('c-1');
  await Promise.all([
    answeredHint({ requestId: card.requestId }, handling),
    answeredHint({ requestId: login.requestId }, handling),
    answeredHint({ requestId: other.requestId }, handling),
    pollAccess(firing, handling),
  ]);
  expect(woken).toHaveLength(1);
  expect(woken[0]).toContain(
    '- a payment card for shop.example.com (you asked: "Paying for the team plan.", in https://macro.com/app/channel/c-1): answered with the vault item'
  );
  expect(woken[0]).toContain(
    '- a login for shop.example.com (you asked: "Signing in to the shop.", in https://macro.com/app/channel/c-1): answered with the vault item'
  );
  expect(woken[0]).toContain(
    '- a login for shop.example.com (you asked: "Signing in for the other team.", in https://macro.com/app/channel/c-2): declined.'
  );
  expect(woken.join('')).not.toContain(password);
  expect(await readAsked(context)).toEqual([]);
  expect(polling.on).toBe(false);
  await settled();
  expect(notices).toEqual([
    [
      'c-2',
      `What came of the requests I posted here:

- a login for shop.example.com ("Signing in for the other team."): declined.`,
    ],
  ]);
});

test('an expired card, which sends no hint, wakes the agent from the schedule', async () => {
  const { context, stub, woken, handling } = setup();
  const card = await requestFromPeople(context, {
    kind: 'credential',
    need: 'code',
    purpose: 'The code your bank sent.',
    channelId: 'c-1',
  });
  stub.endCard(card.requestId, 'expired');
  await pollAccess(firing, handling);
  expect(woken).toHaveLength(1);
  expect(woken[0]).toContain(
    '- a one-time code (you asked: "The code your bank sent.", in https://macro.com/app/channel/c-1): nobody answered in time, so the card expired.'
  );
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

test('an access_request.resolved SSE hint wakes the agent immediately without waiting for the 5-minute poll', async () => {
  const { context, stub, woken, handling, polling } = setup();
  const itemId = stub.add({
    name: 'Production login',
    kind: 'login',
    slots: { username: 'ada', password },
  });
  await requestSecretAccess(context, {
    item: { teamId, itemId, name: 'Production login', kind: 'login' },
  });
  expect(polling.on).toBe(true);
  stub.owner.approve(itemId, 'view');
  await answeredHint(
    { kind: 'access_request', itemId, requestId: 'req-1' },
    handling
  );
  expect(woken).toHaveLength(1);
  expect(woken[0]).toContain('"Production login": approved: usable now');
  expect(polling.on).toBe(false);
});
