import { syncLoginStorage } from '@core/util/cookies';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { createRetirableCacheHost } from '@graphql-cache/host/retirable-host';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import {
  beginCacheWriteSession,
  captureCacheWriteSession,
} from '@graphql-cache/session-writes';
import { setEmailOutboxSession } from '@queries/email/outbox-session';
import { notificationKeys } from '@queries/notification/keys';
import { graphqlSoupKeys } from '@queries/soup/graphql/keys';
import { isCancelledError, QueryClient } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

const { client, isTauri, soup } = vi.hoisted(() => ({
  client: { current: undefined as QueryClient | undefined },
  isTauri: vi.fn(() => false),
  soup: { client: {}, host: undefined as CacheHost | undefined },
}));
vi.mock('@queries/client', async () => ({
  queryPersistence: {
    clear: async () => {
      client.current?.clear();
    },
    dispose: () => {},
  },
  queryPersistenceScope: (
    await import('@graphql-cache/scope')
  ).getOrCreateCacheScope(),
  get queryClient() {
    return client.current;
  },
}));
vi.mock('@app/observability/reload', () => ({
  reloadApp: () => window.location.reload(),
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn(), reset: vi.fn() }),
}));
vi.mock('@ui', () => ({ confirmDialog: vi.fn(async () => false) }));
vi.mock('@queries/email/local-drafts', () => ({
  clearLocalDrafts: vi.fn(async () => {}),
  flushLocalDrafts: vi.fn(async () => {}),
  listLocalDrafts: vi.fn(async () => []),
}));
vi.mock('@queries/email/send-queue', () => ({
  readEmailSendIntents: vi.fn(async () => []),
  settledSendAttempt: () => ({ status: 'ACCEPTED' }),
}));
vi.mock('@queries/email/outbox-session', () => ({
  setEmailOutboxSession: vi.fn(),
}));
vi.mock('@core/constant/servers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/servers')>()),
  SERVER_HOSTS: { 'auth-logout': 'https://auth.example.com/oauth2/logout' },
}));
vi.mock('@core/util/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/util/platform')>()),
  isTauri,
}));
vi.mock('@core/util/cookies', () => ({ syncLoginStorage: vi.fn() }));
vi.mock('@graphql-cache/lifecycle', async (importOriginal) => {
  const original =
    await importOriginal<typeof import('@graphql-cache/lifecycle')>();
  return {
    ...original,
    clearRegisteredCaches: vi.fn(original.clearRegisteredCaches),
  };
});
vi.mock('@service-storage/graphql-soup', () => ({
  closeGraphqlSoupWebSockets: vi.fn(),
  getGraphqlSoupClient: () => soup.client,
  getGraphqlSoupCacheHost: () => soup.host,
  recordGraphqlMutationQueueCleared: vi.fn(async () => {}),
  setGraphqlSoupSessionActive: vi.fn(),
}));
vi.mock('@queries/auth/user-info', () => ({
  authKeys: {
    userInfo: { queryKey: ['auth', 'user-info'] },
    aiBillingSummary: { queryKey: ['auth', 'ai-billing-summary'] },
  },
}));
vi.mock('@queries/soup/sync/sync-debug', () => ({
  clearSyncDebug: vi.fn(),
}));
vi.mock('@queries/storage/document-cache', () => ({
  clearDocumentQueryCache: vi.fn(),
}));
vi.mock('@service-auth/client', async () => {
  const { ok } = await import('neverthrow');
  return { authServiceClient: { logout: vi.fn(async () => ok({})) } };
});
vi.mock('./session-refresh', async () => {
  const { ok } = await import('neverthrow');
  return {
    ensureFreshSession: vi.fn(async () => ok(undefined)),
    suspendSessionRefresh: vi.fn(async () => {}),
    resumeSessionRefresh: vi.fn(),
    refreshSessionForSignOut: vi.fn(async () => ok(undefined)),
  };
});
vi.mock('./push-registration-lifecycle', () => ({
  hasPushRegistrations: vi.fn(() => true),
  unregisterPushRegistrationsForLogout: vi.fn(async () => {}),
}));

import {
  clearRegisteredCaches,
  recordSessionCacheWrite,
  registerCacheHost,
  replaceCacheWriteSession,
} from '@graphql-cache/lifecycle';
import {
  clearLocalDrafts,
  flushLocalDrafts,
  listLocalDrafts,
} from '@queries/email/local-drafts';
import { readEmailSendIntents } from '@queries/email/send-queue';
import { clearSyncDebug } from '@queries/soup/sync/sync-debug';
import { authServiceClient } from '@service-auth/client';
import {
  closeGraphqlSoupWebSockets,
  setGraphqlSoupSessionActive,
} from '@service-storage/graphql-soup';
import { confirmDialog } from '@ui';
import { err } from 'neverthrow';
import {
  composerStorageGeneration,
  composerStorageWritable,
} from './clear-composer-storage';
import {
  clearLocalAuthSession,
  endServerSession,
  SERVER_SIGN_OUT_TIMEOUT_MS,
  signOutDevice,
  useLogout,
} from './logout';
import {
  hasPushRegistrations,
  unregisterPushRegistrationsForLogout,
} from './push-registration-lifecycle';
import {
  ensureFreshSession,
  refreshSessionForSignOut,
  resumeSessionRefresh,
  suspendSessionRefresh,
} from './session-refresh';

describe('logout GraphQL session teardown', () => {
  it('ends the GraphQL session only after the cache wipe', async () => {
    client.current = new QueryClient();
    const order: string[] = [];
    vi.mocked(clearRegisteredCaches).mockImplementationOnce(
      async (clearSession) => {
        await clearSession?.(async () => {
          order.push('wipe');
        });
      }
    );
    vi.mocked(setGraphqlSoupSessionActive).mockImplementationOnce(() => {
      order.push('teardown');
    });
    await clearLocalAuthSession();
    expect(order).toEqual(['wipe', 'teardown']);
    expect(setGraphqlSoupSessionActive).toHaveBeenCalledWith(false);
    client.current.clear();
  });

  it('lets composers save drafts again when a wipe fails', async () => {
    client.current = new QueryClient();
    vi.mocked(clearRegisteredCaches).mockImplementationOnce(
      async (clearSession) => {
        await clearSession?.(async () => {});
      }
    );
    vi.mocked(setGraphqlSoupSessionActive).mockImplementationOnce(() => {
      throw new Error('teardown failed');
    });
    await expect(clearLocalAuthSession()).rejects.toThrow('teardown failed');
    expect(composerStorageWritable(composerStorageGeneration())).toBe(true);
    client.current.clear();
  });
});

describe('logout sync debug history', () => {
  // The debug view records nothing without the login marker, so clearing it
  // after the marker leaves nothing a sync the wipe restarts could store.
  it('clears the history once the login marker is gone, before the cache wipe', async () => {
    client.current = new QueryClient();
    const order: string[] = [];
    vi.mocked(syncLoginStorage).mockImplementationOnce(() => {
      order.push('login cleared');
    });
    vi.mocked(clearSyncDebug).mockImplementationOnce(() => {
      order.push('history cleared');
    });
    vi.mocked(clearRegisteredCaches).mockImplementationOnce(
      async (clearSession) => {
        await clearSession?.(async () => {
          order.push('wipe');
        });
      }
    );
    await clearLocalAuthSession();
    expect(order).toEqual(['login cleared', 'history cleared', 'wipe']);
    client.current.clear();
  });
});

describe('logout notification cache isolation', () => {
  it('retires pending Done buckets and rotates the display-intent session', async () => {
    const queryClient = new QueryClient();
    client.current = queryClient;
    const first = graphqlSoupKeys.pendingDone('alice', 'old-session').queryKey;
    const second = graphqlSoupKeys.pendingDone('bob', 'older-session').queryKey;
    queryClient.setQueryData(first, [{ entityId: 'shared' }]);
    queryClient.setQueryData(second, [{ entityId: 'shared' }]);
    queryClient.setQueryData(
      graphqlSoupKeys.doneSession.queryKey,
      'old-session'
    );
    await clearLocalAuthSession();
    expect(clearLocalDrafts).toHaveBeenCalled();
    expect(queryClient.getQueryData(first)).toBeUndefined();
    expect(queryClient.getQueryData(second)).toBeUndefined();
    expect(
      queryClient.getQueryData(graphqlSoupKeys.doneSession.queryKey)
    ).toEqual(expect.any(String));
    expect(
      queryClient.getQueryData(graphqlSoupKeys.doneSession.queryKey)
    ).not.toBe('old-session');
    queryClient.clear();
  });

  it('cancels an old in-flight snapshot even when its transport ignores abort', async () => {
    const queryClient = new QueryClient();
    client.current = queryClient;
    const queryKey = notificationKeys.unsubscribes.queryKey;
    let resolveTransport!: (value: { owner: string }) => void;
    const transport = new Promise<{ owner: string }>((resolve) => {
      resolveTransport = resolve;
    });
    const request = queryClient
      .fetchQuery({ queryKey, queryFn: () => transport, retry: false })
      .catch((error: unknown) => error);
    expect(queryClient.getQueryState(queryKey)?.fetchStatus).toBe('fetching');

    await clearLocalAuthSession();
    expect(isCancelledError(await request)).toBe(true);
    expect(queryClient.getQueryData(queryKey)).toBeUndefined();

    queryClient.setQueryData(queryKey, { owner: 'bob' });
    resolveTransport({ owner: 'alice' });
    await transport;
    await Promise.resolve();
    expect(queryClient.getQueryData(queryKey)).toEqual({ owner: 'bob' });
    queryClient.clear();
  });

  it('evicts account notification snapshots and preferences before another login', async () => {
    const queryClient = new QueryClient();
    client.current = queryClient;
    const keys = [
      notificationKeys.entity({ eventItemId: 'reminder-1' }).queryKey,
      notificationKeys.unsubscribes.queryKey,
      notificationKeys.preferences.queryKey,
    ];
    for (const key of keys) queryClient.setQueryData(key, { owner: 'alice' });
    await clearLocalAuthSession();
    for (const key of keys)
      expect(queryClient.getQueryData(key)).toBeUndefined();
    queryClient.clear();
  });
});

describe('local draft logout warning', () => {
  // The Tauri shell, desktop included: a webview navigation to the identity
  // provider would be handed to the system browser by the navigation plugin,
  // leaving the app itself signed in.
  // The router writes a navigation's URL only once its transition settles, so
  // the login URL must already be in place when the reload starts.
  it('reloads the Tauri webview onto the login route after local cleanup', async () => {
    const order: string[] = [];
    client.current = new QueryClient();
    isTauri.mockReturnValue(true);
    vi.mocked(clearLocalDrafts).mockImplementationOnce(async () => {
      order.push('clear');
    });
    const location = {
      hash: '#/home',
      reload: vi.fn(() => {
        order.push(`reload ${location.hash}`);
      }),
    };
    const replaceState = vi.fn(
      (_state: unknown, _unused: string, url: string) => {
        location.hash = url;
      }
    );
    const fetchMock = vi.fn(async () => new Response());
    vi.stubGlobal('window', { location, history: { replaceState } });
    vi.stubGlobal('fetch', fetchMock);
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(order).toEqual(['clear', 'reload #/login']);
      expect(fetchMock).toHaveBeenCalledWith(
        'https://auth.example.com/oauth2/logout',
        expect.objectContaining({ credentials: 'include', mode: 'no-cors' })
      );
      expect(location.reload).toHaveBeenCalledOnce();
    } finally {
      dispose();
      isTauri.mockReturnValue(false);
      vi.mocked(authServiceClient.logout).mockClear();
      vi.unstubAllGlobals();
      client.current.clear();
    }
  });
  it('allows cancelling logout when drafts have unsynced changes', async () => {
    vi.mocked(listLocalDrafts).mockResolvedValueOnce([
      { status: 'failed' },
    ] as Awaited<ReturnType<typeof listLocalDrafts>>);
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(confirmDialog).toHaveBeenLastCalledWith(
        expect.objectContaining({
          body: expect.stringContaining('1 draft(s)'),
        }),
        expect.anything()
      );
      expect(authServiceClient.logout).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('warns about queued sends after their working copies have been retired', async () => {
    vi.mocked(readEmailSendIntents).mockResolvedValueOnce([
      { uuid: 'send' },
    ] as Awaited<ReturnType<typeof readEmailSendIntents>>);
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(confirmDialog).toHaveBeenLastCalledWith(
        expect.objectContaining({
          body: expect.stringContaining('signing out does not cancel them'),
        }),
        expect.anything()
      );
      expect(authServiceClient.logout).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('offers a warning and cancellation when local storage cannot be checked', async () => {
    vi.mocked(flushLocalDrafts).mockRejectedValueOnce(
      new Error('Disk unavailable')
    );
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(confirmDialog).toHaveBeenLastCalledWith(
        expect.objectContaining({
          body: expect.stringContaining('could not be checked'),
        }),
        expect.anything()
      );
      expect(authServiceClient.logout).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });
});

it('keeps replacement contact writes closed until every logout wipe and teardown finishes', async () => {
  client.current = new QueryClient();
  await beginCacheWriteSession(async () => {}).ready;
  let wiped!: () => void;
  const cacheWiped = new Promise<void>((resolve) => {
    wiped = resolve;
  });
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    clear: async () => {
      wiped();
      return createNoopCacheHost().clear();
    },
  };
  const unregister = registerCacheHost(host);
  let release!: () => void;
  const otherWipe = new Promise<void>((resolve) => {
    release = resolve;
  });
  vi.mocked(clearLocalDrafts).mockImplementationOnce(() => otherWipe);
  const logout = clearLocalAuthSession();
  await cacheWiped;
  const replacement = replaceCacheWriteSession();
  const capturedDuringLogout = captureCacheWriteSession();
  const wrote = vi.fn(async () => {});
  try {
    await capturedDuringLogout.run(wrote);
    expect(replacement.isCurrent()).toBe(false);
    expect(wrote).not.toHaveBeenCalled();
  } finally {
    release();
    await Promise.all([logout, replacement.ready]);
    unregister();
    client.current.clear();
  }
  expect(replacement.isCurrent()).toBe(true);
  expect(capturedDuringLogout.isCurrent()).toBe(false);
  await captureCacheWriteSession().run(wrote);
  expect(wrote).toHaveBeenCalledOnce();
});

it('starts local and server sign-out while a write is held, and waits for physical cleanup before reload', async () => {
  client.current = new QueryClient();
  await beginCacheWriteSession(async () => {}).ready;
  const generation = cacheSessionGeneration.capture();
  isTauri.mockReturnValue(true);
  const held = Promise.withResolvers<void>();
  const writingStarted = Promise.withResolvers<void>();
  const serverStarted = Promise.withResolvers<void>();
  const localStarted = Promise.withResolvers<void>();
  const stored = new Set<string>();
  const order: string[] = [];
  const inner = {
    ...createNoopCacheHost(),
    disabled: false,
    writeQuery: async () => {
      writingStarted.resolve();
      await held.promise;
      stored.add('GraphqlSoupCrmContact:old-contact');
      order.push('write');
      return createNoopCacheHost().writeQuery({
        generation,
        query: '',
        data: {},
      });
    },
    clear: async () => {
      stored.clear();
      order.push('clear');
      return createNoopCacheHost().clear();
    },
    dispose: vi.fn(() => {
      order.push('dispose');
    }),
  };
  const host = createRetirableCacheHost(inner);
  const unregister = registerCacheHost(host);
  const writing = captureCacheWriteSession().run(async () => {
    recordSessionCacheWrite(host, 'GraphqlSoupCrmContact:old-contact');
    await host.writeQuery({ generation, query: '', data: {} });
  });
  await writingStarted.promise;
  vi.mocked(syncLoginStorage).mockImplementationOnce(() => {
    // The real login-cookie effect retires its public host on false auth.
    unregister();
    host.dispose();
    localStarted.resolve();
  });
  vi.mocked(authServiceClient.logout).mockImplementationOnce(async () => {
    serverStarted.resolve();
    return ok({});
  });
  const location = {
    hash: '#/home',
    reload: vi.fn(() => {
      order.push('reload');
    }),
  };
  vi.stubGlobal('window', { location, history: { replaceState: vi.fn() } });
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response())
  );
  const { logout, dispose } = createRoot((dispose) => ({
    logout: useLogout(),
    dispose,
  }));
  const ending = logout();
  try {
    await Promise.all([localStarted.promise, serverStarted.promise]);
    expect(setEmailOutboxSession).toHaveBeenLastCalledWith(undefined);
    expect(host.disabled).toBe(true);
    expect(inner.dispose).not.toHaveBeenCalled();
    expect(order).toEqual([]);
    expect(location.reload).not.toHaveBeenCalled();
    const replacement = replaceCacheWriteSession();
    expect(replacement.isCurrent()).toBe(false);
    held.resolve();
    await Promise.all([writing, ending, replacement.ready]);
    expect(order).toEqual(['write', 'clear', 'dispose', 'reload']);
    expect(stored.size).toBe(0);
    expect(replacement.isCurrent()).toBe(true);
  } finally {
    held.resolve();
    await Promise.allSettled([writing, ending]);
    unregister();
    dispose();
    isTauri.mockReturnValue(false);
    vi.mocked(authServiceClient.logout).mockClear();
    vi.unstubAllGlobals();
    client.current.clear();
  }
});

describe('signing the device out of the server', () => {
  const unauthorized = () =>
    err([{ code: 'UNAUTHORIZED' as const, message: 'jwt expired' }]);

  it('stops refreshes and closes the Soup websockets before telling the server', async () => {
    client.current = new QueryClient();
    const order: string[] = [];
    vi.mocked(suspendSessionRefresh).mockImplementationOnce(async () => {
      order.push('suspend refresh');
    });
    vi.mocked(closeGraphqlSoupWebSockets).mockImplementationOnce(() => {
      order.push('close websockets');
    });
    vi.mocked(authServiceClient.logout).mockImplementationOnce(async () => {
      order.push('server logout');
      return ok({});
    });
    try {
      await signOutDevice();
      expect(order).toEqual([
        'suspend refresh',
        'close websockets',
        'server logout',
      ]);
      expect(resumeSessionRefresh).not.toHaveBeenCalled();
    } finally {
      vi.mocked(authServiceClient.logout).mockClear();
      client.current.clear();
    }
  });

  it('refreshes a stale session before unregistering push, and suspends refreshes only after', async () => {
    client.current = new QueryClient();
    const order: string[] = [];
    vi.mocked(ensureFreshSession).mockImplementationOnce(async () => {
      order.push('refresh');
      return ok(undefined);
    });
    vi.mocked(unregisterPushRegistrationsForLogout).mockImplementationOnce(
      async () => {
        order.push('unregister push');
      }
    );
    vi.mocked(suspendSessionRefresh).mockImplementationOnce(async () => {
      order.push('suspend refresh');
    });
    const location = { hash: '#/home', reload: vi.fn() };
    vi.stubGlobal('window', {
      location,
      history: { replaceState: vi.fn() },
    });
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(order).toEqual(['refresh', 'unregister push', 'suspend refresh']);
    } finally {
      dispose();
      vi.unstubAllGlobals();
      vi.mocked(authServiceClient.logout).mockClear();
      client.current.clear();
    }
  });

  it('does not refresh before signing out when nothing is registered for push', async () => {
    client.current = new QueryClient();
    vi.mocked(hasPushRegistrations).mockReturnValueOnce(false);
    vi.mocked(ensureFreshSession).mockClear();
    const location = { hash: '#/home', reload: vi.fn() };
    vi.stubGlobal('window', {
      location,
      history: { replaceState: vi.fn() },
    });
    const { logout, dispose } = createRoot((dispose) => ({
      logout: useLogout(),
      dispose,
    }));
    try {
      await logout();
      expect(ensureFreshSession).not.toHaveBeenCalled();
      expect(suspendSessionRefresh).toHaveBeenCalled();
    } finally {
      dispose();
      vi.unstubAllGlobals();
      vi.mocked(authServiceClient.logout).mockClear();
      client.current.clear();
    }
  });

  it('stops waiting for a server that never answers the sign-out', async () => {
    vi.useFakeTimers();
    vi.mocked(authServiceClient.logout).mockImplementationOnce(
      () => new Promise(() => {})
    );
    try {
      let settled = false;
      const ending = (async () => {
        await endServerSession();
        settled = true;
      })();
      await vi.advanceTimersByTimeAsync(SERVER_SIGN_OUT_TIMEOUT_MS - 1);
      expect(settled).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      await ending;
      expect(settled).toBe(true);
    } finally {
      vi.useRealTimers();
      vi.mocked(authServiceClient.logout).mockClear();
    }
  });

  it('refreshes once and retries when an older auth service answers 401', async () => {
    vi.mocked(authServiceClient.logout)
      .mockImplementationOnce(async () => unauthorized())
      .mockImplementationOnce(async () => ok({}));
    try {
      await endServerSession();
      expect(refreshSessionForSignOut).toHaveBeenCalledOnce();
      expect(authServiceClient.logout).toHaveBeenCalledTimes(2);
    } finally {
      vi.mocked(authServiceClient.logout).mockClear();
      vi.mocked(refreshSessionForSignOut).mockClear();
    }
  });

  it('does not retry when the refresh fails, or for another error', async () => {
    vi.mocked(refreshSessionForSignOut).mockImplementationOnce(async () =>
      err([{ code: 'UNAUTHORIZED', message: 'invalid refresh token' }])
    );
    vi.mocked(authServiceClient.logout)
      .mockImplementationOnce(async () => unauthorized())
      .mockImplementationOnce(async () =>
        err([{ code: 'NETWORK_ERROR', message: 'offline' }])
      );
    try {
      await endServerSession();
      await endServerSession();
      expect(refreshSessionForSignOut).toHaveBeenCalledOnce();
      expect(authServiceClient.logout).toHaveBeenCalledTimes(2);
    } finally {
      vi.mocked(authServiceClient.logout).mockClear();
      vi.mocked(refreshSessionForSignOut).mockClear();
    }
  });

  it('resumes refreshes only after the server sign-out settles, when the local clear fails', async () => {
    const order: string[] = [];
    const serverDone = Promise.withResolvers<void>();
    vi.mocked(clearRegisteredCaches).mockImplementationOnce(async () => {
      throw new Error('wipe failed');
    });
    vi.mocked(authServiceClient.logout).mockImplementationOnce(async () => {
      await serverDone.promise;
      order.push('server logout');
      return ok({});
    });
    vi.mocked(resumeSessionRefresh).mockImplementationOnce(() => {
      order.push('resume');
    });
    vi.useFakeTimers();
    try {
      const signingOut = signOutDevice();
      // Settles everything the sign-out can do before the server answers.
      await vi.advanceTimersByTimeAsync(0);
      expect(order).toEqual([]);
      serverDone.resolve();
      await expect(signingOut).rejects.toThrow('wipe failed');
      expect(order).toEqual(['server logout', 'resume']);
    } finally {
      vi.useRealTimers();
      vi.mocked(authServiceClient.logout).mockClear();
      vi.mocked(resumeSessionRefresh).mockClear();
    }
  });

  it('lets the session refresh again when signing out fails', async () => {
    client.current = new QueryClient();
    vi.mocked(closeGraphqlSoupWebSockets).mockImplementationOnce(() => {
      throw new Error('teardown failed');
    });
    try {
      await expect(signOutDevice()).rejects.toThrow('teardown failed');
      expect(resumeSessionRefresh).toHaveBeenCalledOnce();
    } finally {
      vi.mocked(resumeSessionRefresh).mockClear();
      client.current.clear();
    }
  });
});
