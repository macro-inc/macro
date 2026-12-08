import { expect, test } from 'bun:test';
import {
  type ContactPorts,
  chatOutsiders,
  clearContact,
  emailOutsiders,
} from '../contact.ts';

const ports = (
  approved: ReadonlySet<string> = new Set()
): ContactPorts & { readonly used: string[] } => {
  const used: string[] = [];
  return {
    used,
    team: async () => ({
      ids: new Set(['macro|owner@example.com', 'macro|ada@example.com']),
    }),
    mine: async () =>
      new Set(['agent@agents.example.com', 'agent-account@example.com']),
    mailedMe: async () => new Set(['grace@example.org']),
    others: async (channelId) =>
      channelId === 'shared'
        ? [
            'macro|ada@example.com',
            'macro|grace@example.org',
            'macro|bob@example.net',
          ]
        : ['macro|ada@example.com'],
    posted: async (channelId) =>
      channelId === 'shared' ? new Set(['macro|grace@example.org']) : new Set(),
    useApproval: async (approval) => {
      used.push(approval);
      return approved.has(approval);
    },
  };
};

test('outside the team and never wrote first: only those count', async () => {
  const contact = ports();

  expect(
    await emailOutsiders(contact, [
      'ada@example.com',
      'Grace <GRACE@example.org>',
      'bob@example.net',
    ])
  ).toEqual(['bob@example.net']);
  expect(await chatOutsiders(contact, 'shared')).toEqual([
    'macro|bob@example.net',
  ]);
  expect(await chatOutsiders(contact, 'team')).toEqual([]);
});

test('mail to the agent itself is never contact with an outsider', async () => {
  const contact = ports();

  expect(
    await emailOutsiders(contact, [
      'Agent <AGENT@agents.example.com>',
      'agent-account@example.com',
    ])
  ).toEqual([]);
  expect(
    await emailOutsiders(contact, [
      'agent@agents.example.com',
      'bob@example.net',
    ])
  ).toEqual(['bob@example.net']);
});

test('mail to someone who wrote reads nothing more, and mail to the agent itself never reads the team', async () => {
  const unread = async (): Promise<never> => {
    throw new Error('not read');
  };
  expect(
    await emailOutsiders({ ...ports(), mine: unread, team: unread }, [
      'grace@example.org',
    ])
  ).toEqual([]);
  expect(
    await emailOutsiders({ ...ports(), team: unread }, [
      'agent@agents.example.com',
    ])
  ).toEqual([]);
});

test('a first message to an outsider goes only with an approval it uses up', async () => {
  const contact = ports(new Set(['approved-1']));

  await clearContact(contact, [], undefined, 'email: hello');
  await expect(
    clearContact(contact, ['bob@example.net'], undefined, 'email: hello')
  ).rejects.toMatchObject({
    danger: 'contact_outsider',
    refusal: 'unapproved',
    action: 'email: hello',
    reason:
      "I haven't sent it: a first message to someone outside the team waits for a person's OK.",
  });
  await expect(
    clearContact(contact, ['bob@example.net'], 'other-1', 'email: hello')
  ).rejects.toMatchObject({
    danger: 'contact_outsider',
    refusal: 'approval_unusable',
  });
  await clearContact(
    contact,
    ['bob@example.net'],
    'approved-1',
    'email: hello'
  );

  expect(contact.used).toEqual(['other-1', 'approved-1']);
});
