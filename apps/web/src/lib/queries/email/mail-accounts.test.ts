import type {
  MailAccountsQuery,
  MailAccountsWithoutAliasSignaturesQuery,
} from '@service-storage/graphql/generated/graphql';
import {
  type Client,
  CombinedError,
  createClient,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { delay, filter, map, pipe } from 'wonka';
import {
  createMailAccountLinksQuery,
  refreshMailAccounts,
  toMailAccount,
} from './mail-accounts';

const soup = vi.hoisted(() => ({ client: undefined as Client | undefined }));
vi.mock('@service-storage/graphql-soup', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@service-storage/graphql-soup')>()),
  getGraphqlSoupClient: () => soup.client,
}));

type Link =
  MailAccountsWithoutAliasSignaturesQuery['user']['emailLinks'][number];

const LINK: Link = {
  id: 'link-1',
  macroId: 'macro|work@example.com',
  provider: 'GMAIL',
  emailAddress: 'work@example.com',
  photoUrl: null,
  isPrimary: true,
  needsReauth: false,
  draftIsSignal: false,
  senderName: null,
  syncStatus: 'UP_TO_DATE',
  sendAs: [{ emailAddress: 'sales@example.com', displayName: 'Sales' }],
  settings: { signature: '<p>Work</p>', signatureOnRepliesForwards: true },
};

const operationName = (operation: Operation) =>
  operation.query.definitions.flatMap((definition) =>
    definition.kind === 'OperationDefinition' && definition.name
      ? [definition.name.value]
      : []
  )[0];

/** A server from before alias signatures, answering over the network: GraphQL
 * validation refuses any document that selects them. */
function olderServer() {
  const asked: string[] = [];
  const answer = (operation: Operation): OperationResult => {
    const name = operationName(operation);
    asked.push(name);
    if (name === 'MailAccounts')
      return {
        operation,
        data: undefined,
        error: new CombinedError({
          graphQLErrors: [
            'Unknown field "aliasSignatures" on type "GraphqlEmailLink".',
          ],
        }),
        stale: false,
        hasNext: false,
      };
    const data: MailAccountsWithoutAliasSignaturesQuery = {
      user: { id: 'macro|work@example.com', emailLinks: [LINK] },
    };
    return { operation, data, stale: false, hasNext: false };
  };
  const client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [
      () => (operations) =>
        pipe(
          operations,
          filter((operation) => operation.kind === 'query'),
          delay(0),
          map(answer)
        ),
    ],
  });
  return { client, asked };
}

it('reads the accounts without alias signatures from a server that refuses them', async () => {
  const server = olderServer();
  const state = createRoot((dispose) => ({
    dispose,
    query: createMailAccountLinksQuery(
      () => server.client,
      () => true
    ),
  }));
  try {
    await vi.waitFor(() => expect(state.query.data).toHaveLength(1));
    expect(server.asked).toEqual([
      'MailAccounts',
      'MailAccountsWithoutAliasSignatures',
    ]);
    const account = toMailAccount(state.query.data![0]!);
    expect(account.sendAs).toEqual([
      { email_address: 'sales@example.com', displayName: 'Sales' },
    ]);
    expect(account.settings).toEqual({
      signature: '<p>Work</p>',
      signature_on_replies_forwards: true,
      alias_signatures: [],
    });
  } finally {
    state.dispose();
  }

  // Later readers on the same client skip the refused read.
  const later = createRoot((dispose) => ({
    dispose,
    query: createMailAccountLinksQuery(
      () => server.client,
      () => true
    ),
  }));
  try {
    await vi.waitFor(() => expect(later.query.data).toHaveLength(1));
    expect(server.asked.at(-1)).toBe('MailAccountsWithoutAliasSignatures');
    expect(server.asked.filter((name) => name === 'MailAccounts')).toHaveLength(
      1
    );
  } finally {
    later.dispose();
  }
});

it('refreshes the accounts after an edit from a server that refuses alias signatures', async () => {
  const server = olderServer();
  soup.client = server.client;
  await expect(refreshMailAccounts()).resolves.toBeUndefined();
  expect(server.asked).toEqual([
    'MailAccounts',
    'MailAccountsWithoutAliasSignatures',
  ]);
});

it('maps the alias signatures a current server returns', () => {
  const link: MailAccountsQuery['user']['emailLinks'][number] = {
    ...LINK,
    aliasSignatures: [
      { emailAddress: 'sales@example.com', signature: '<p>Sales</p>' },
    ],
  };
  expect(toMailAccount(link).settings.alias_signatures).toEqual([
    { email_address: 'sales@example.com', signature: '<p>Sales</p>' },
  ]);
});
