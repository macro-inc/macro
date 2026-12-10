import { createEmailInboxSource } from '@app/features/email-compose/queries/inbox-source';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createCacheSessionExchange } from '@graphql-cache/exchange/session-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import type { Link } from '@service-email/generated/schemas';
import type { MailAccountsQuery } from '@service-storage/graphql/generated/graphql';
import { QueryClient } from '@tanstack/solid-query';
import { type Client, createClient, fetchExchange } from '@urql/core';
import { ok } from 'neverthrow';
import { createEffect, createRoot } from 'solid-js';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import { captureQueryAccount } from '../auth/account-scope';
import { authKeys } from '../auth/keys';
import { emailKeys } from './keys';
import { forgetInboxRemovals, rememberInboxRemoval } from './link-removal';
import { refreshMailAccounts, useMailAccountsQuery } from './mail-accounts';
import { useUpdateEmailSettingsMutation } from './settings';
import { mountEmailMutation } from './tests/mutation';

const fixture = vi.hoisted(() => ({
  client: undefined as Client | undefined,
  cacheEnabled: true,
  patchSettings: vi.fn(),
  reportError: vi.fn(),
}));
let queryClient: QueryClient;
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|self@example.com',
  useIsAuthenticated: () => () => true,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => fixture.client,
  graphqlCacheEnabled: () => fixture.cacheEnabled,
}));
vi.mock('@service-email/client', () => ({
  emailClient: { patchSettings: fixture.patchSettings },
}));
vi.mock('../client', () => ({
  get queryClient() {
    return queryClient;
  },
}));
vi.mock('./link', async () => {
  const { useQuery } = await import('@tanstack/solid-query');
  return {
    useNonPrimaryEmailLinkIdHeader: () => (id: string) => id,
    useEmailLinksQuery: () =>
      useQuery(() => ({
        queryKey: emailKeys.links('macro|self@example.com').queryKey,
        enabled: false,
      })),
  };
});

function accounts(signature: string, replySignature = true): MailAccountsQuery {
  return {
    user: {
      id: 'macro|self@example.com',
      emailLinks: [
        {
          id: 'inbox-1',
          provider: 'GMAIL',
          macroId: 'macro|self@example.com',
          emailAddress: 'self@example.com',
          photoUrl: null,
          isPrimary: true,
          needsReauth: false,
          draftIsSignal: true,
          syncStatus: 'UP_TO_DATE',
          senderName: null,
          sendAs: [],
          aliasSignatures: [],
          settings: {
            signature,
            signatureOnRepliesForwards: replySignature,
          },
        },
      ],
    },
  };
}

function setupCatalog(initial: unknown = accounts('Old signature')) {
  let stored: unknown = initial;
  const persisted = Promise.withResolvers<void>();
  let server = accounts('Old signature');
  let offline = false;
  let persistence: Promise<void> | undefined;
  const fetch = vi.fn<typeof globalThis.fetch>(async () => {
    if (offline) throw new TypeError('offline');
    return new Response(JSON.stringify({ data: server }), {
      headers: { 'Content-Type': 'application/json' },
    });
  });
  // Keep the production exchange, Solid bridge, account source, and mutation.
  // Only durable storage and the network are simulated.
  const host = {
    clientId: 'settings-test',
    onOpsAffected: () => () => {},
    onCacheGenerationChanged: () => () => {},
    onMutationSettled: () => () => {},
    claimNextMutation: async () => undefined,
    readQuery: async () =>
      stored === null
        ? { kind: 'miss' }
        : { kind: 'hit', data: structuredClone(stored) },
    writeQuery: async (args) => {
      await persistence;
      stored = structuredClone(args.data);
      persisted.resolve();
      return {
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: false,
        affectedOps: [],
        changed: [],
        reset: false,
      };
    },
    teardown: async () => {},
  } satisfies Pick<
    CacheHost,
    | 'clientId'
    | 'onOpsAffected'
    | 'onCacheGenerationChanged'
    | 'onMutationSettled'
    | 'claimNextMutation'
    | 'readQuery'
    | 'writeQuery'
    | 'teardown'
  >;
  const newClient = () => {
    const lifecycle = new AbortController();
    onTestFinished(() => lifecycle.abort());
    fixture.client = createClient({
      url: 'http://settings.test/graphql',
      exchanges: [
        createCacheSessionExchange(lifecycle.signal),
        normalizedCacheExchange(host as unknown as CacheHost),
        fetchExchange,
      ],
      fetch,
      preferGetMethod: false,
    });
  };
  newClient();
  return {
    fetch,
    stored: () => stored,
    persisted: persisted.promise,
    setServer: (data: MailAccountsQuery) => {
      server = data;
    },
    delayPersistence: (pending: Promise<void>) => {
      persistence = pending;
    },
    goOffline: () => {
      offline = true;
    },
    newClient,
  };
}

function mountComposerAccounts() {
  return mountEmailMutation(
    () => ({
      inboxes: createEmailInboxSource(
        () => 'self@example.com',
        useMailAccountsQuery(),
        () => undefined
      ),
      update: useUpdateEmailSettingsMutation(),
    }),
    queryClient
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.spyOn(Telemetry, 'error').mockImplementation(fixture.reportError);
  fixture.cacheEnabled = true;
  queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'macro|self@example.com',
    authenticated: true,
  });
  queryClient.setQueryData(emailKeys.links('macro|self@example.com').queryKey, {
    links: [
      {
        id: 'inbox-1',
        settings: {
          signature: 'Old signature',
          signature_on_replies_forwards: true,
        },
      },
    ],
  });
});
afterEach(() => vi.restoreAllMocks());

describe('email settings account reconciliation', () => {
  it('reads the completed removal after an older catalog request settles', async () => {
    const removing = accounts('Old signature');
    removing.user.emailLinks[0].syncStatus = 'REMOVING';
    const catalog = setupCatalog(removing);
    const started = Promise.withResolvers<void>();
    const pending = Promise.withResolvers<Response>();
    catalog.fetch.mockImplementationOnce(() => {
      started.resolve();
      return pending.promise;
    });
    const reader = mountEmailMutation(
      () => useMailAccountsQuery(),
      queryClient
    );
    await started.promise;

    catalog.setServer({ user: { id: removing.user.id, emailLinks: [] } });
    const refreshed = refreshMailAccounts(undefined, { afterPending: true });
    pending.resolve(
      new Response(JSON.stringify({ data: removing }), {
        headers: { 'Content-Type': 'application/json' },
      })
    );
    await refreshed;
    expect(catalog.stored()).toMatchObject({ user: { emailLinks: [] } });
    expect(catalog.fetch).toHaveBeenCalledTimes(2);
    expect(reader.data?.removing).toEqual([]);
  });

  it('keeps a confirmed removal out of a mounted sender catalog through stale refetches', async () => {
    const initial = accounts('Old signature');
    const removed = initial.user.emailLinks[0];
    initial.user.emailLinks.push({
      ...removed,
      id: 'inbox-2',
      emailAddress: 'second@example.com',
      isPrimary: false,
    });
    const catalog = setupCatalog(initial);
    catalog.setServer(initial);
    const composer = mountComposerAccounts();
    await vi.waitFor(() => expect(composer.inboxes.inboxes()).toHaveLength(2));
    const account = captureQueryAccount(initial.user.id)!;
    rememberInboxRemoval(queryClient, account, {
      id: removed.id,
      macro_id: account.userId,
      email_address: removed.emailAddress,
    } as Link);
    expect(composer.inboxes.inboxes().map((inbox) => inbox.id)).toEqual([
      'inbox-2',
    ]);
    const updated = structuredClone(initial);
    updated.user.emailLinks[1].settings.signature = 'Updated signature';
    updated.user.emailLinks[1].senderName = 'Updated sender';
    catalog.setServer(updated);
    await refreshMailAccounts();
    await vi.waitFor(() =>
      expect(composer.inboxes.inboxes()).toMatchObject([
        {
          id: 'inbox-2',
          displayName: 'Updated sender',
          settings: { signature: 'Updated signature' },
        },
      ])
    );
    expect(composer.inboxes.inboxes()).toHaveLength(1);
    catalog.goOffline();
    catalog.newClient();
    const reopened = mountComposerAccounts();
    await vi.waitFor(() =>
      expect(reopened.inboxes.inboxes().map((inbox) => inbox.id)).toEqual([
        'inbox-2',
      ])
    );
    forgetInboxRemovals(queryClient);
    expect(reopened.inboxes.inboxes()).toHaveLength(2);
  });

  it('updates a mounted composer and persists canonical settings for offline reopening', async () => {
    const catalog = setupCatalog();
    const composer = mountComposerAccounts();
    await vi.waitFor(() => expect(catalog.fetch).toHaveBeenCalledOnce());
    await vi.waitFor(() =>
      expect(composer.inboxes.inboxes()[0]?.settings.signature).toBe(
        'Old signature'
      )
    );
    const canonical = '<p>Sanitized signature</p>';
    catalog.setServer(accounts(canonical, false));
    fixture.patchSettings.mockResolvedValue(
      ok({
        settings: {
          signature: canonical,
          signature_on_replies_forwards: false,
        },
      })
    );
    const persistence = Promise.withResolvers<void>();
    catalog.delayPersistence(persistence.promise);
    let completed = false;
    async function saveSettings() {
      await composer.update.mutateAsync({
        linkId: 'inbox-1',
        settings: {
          signature: '<p>Edited signature</p>',
          signature_on_replies_forwards: false,
        },
      });
      completed = true;
    }
    const save = saveSettings();
    await vi.waitFor(() =>
      expect(composer.inboxes.inboxes()[0]?.settings).toEqual({
        signature: canonical,
        signature_on_replies_forwards: false,
        alias_signatures: [],
      })
    );
    expect(completed).toBe(false);
    persistence.resolve();
    await save;
    expect(catalog.stored()).toMatchObject(accounts(canonical, false));
    expect(fixture.patchSettings).toHaveBeenCalledWith(
      {
        settings: {
          signature: '<p>Edited signature</p>',
          signature_on_replies_forwards: false,
        },
      },
      'inbox-1',
      undefined
    );

    catalog.goOffline();
    catalog.newClient();
    queryClient.removeQueries({
      queryKey: emailKeys.links('macro|self@example.com').queryKey,
    });
    const reopened = mountComposerAccounts();
    await vi.waitFor(() =>
      expect(reopened.inboxes.inboxes()[0]?.settings).toEqual({
        signature: canonical,
        signature_on_replies_forwards: false,
        alias_signatures: [],
      })
    );
  });

  it('keeps a committed settings save successful when GraphQL refresh fails', async () => {
    const catalog = setupCatalog();
    const composer = mountComposerAccounts();
    await vi.waitFor(() => expect(catalog.fetch).toHaveBeenCalledOnce());
    catalog.goOffline();
    const response = { settings: { signature: 'Saved signature' } };
    fixture.patchSettings.mockResolvedValue(ok(response));
    await expect(
      composer.update.mutateAsync({
        linkId: 'inbox-1',
        settings: response.settings,
      })
    ).resolves.toEqual(response);
    expect(fixture.reportError).toHaveBeenCalledOnce();
    expect(fixture.patchSettings).toHaveBeenCalledOnce();
    expect(
      queryClient.getQueryData(
        emailKeys.links('macro|self@example.com').queryKey
      )
    ).toMatchObject({
      links: [{ id: 'inbox-1', settings: { signature: 'Saved signature' } }],
    });
  });
});

it.each(['GMAIL', 'OUTLOOK', 'IMAP'] as const)(
  'warms an empty %s sender catalog before first composition and reopens it offline',
  async (provider) => {
    const catalog = setupCatalog(null);
    const response = accounts('Old signature');
    response.user.emailLinks[0].provider = provider;
    catalog.setServer(response);
    const disposeBackground = createRoot((dispose) => {
      useMailAccountsQuery(() => true);
      return dispose;
    });
    await catalog.persisted;
    expect(catalog.stored()).toEqual(response);
    disposeBackground();
    catalog.goOffline();
    catalog.newClient();
    const composer = mountComposerAccounts();
    const loaded = Promise.withResolvers<void>();
    const stop = createRoot((dispose) => {
      createEffect(() => {
        if (composer.inboxes.inboxes().length) loaded.resolve();
      });
      return dispose;
    });
    try {
      await loaded.promise;
      expect(composer.inboxes.inboxes()[0]).toMatchObject({
        id: 'inbox-1',
        email_address: 'self@example.com',
        provider,
      });
    } finally {
      stop();
    }
  }
);
