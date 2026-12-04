/** @vitest-environment jsdom */
import { hasLoginCookie, syncLoginStorage } from '@core/util/cookies';
import { ThrownResultError } from '@core/util/result';
import { setEmailOutboxSession } from '@queries/email/outbox-session';
import {
  setGraphqlSoupSessionAccount,
  setGraphqlSoupSessionActive,
} from '@service-storage/graphql-soup';
import { batch, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useSyncLoginCookie } from './use-sync-login-cookie';

const mocks = vi.hoisted(() => ({
  query: vi.fn(),
  sessionPending: vi.fn(() => false),
}));
vi.mock('@queries/auth/account-scope', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/auth/account-scope')>()),
  queryAccountSessionPending: () => mocks.sessionPending(),
}));
vi.mock('@queries/auth/user-info', () => ({
  useUserInfoQuery: () => mocks.query(),
}));
vi.mock('@service-storage/graphql-soup', () => ({
  setGraphqlSoupSessionAccount: vi.fn(),
  setGraphqlSoupSessionActive: vi.fn(),
}));
vi.mock('@queries/email/outbox-session', () => ({
  setEmailOutboxSession: vi.fn(),
}));

let dispose: (() => void) | undefined;
beforeEach(() => {
  vi.clearAllMocks();
  mocks.sessionPending.mockImplementation(() => false);
  document.cookie = 'login=true; path=/';
  syncLoginStorage(true);
});
afterEach(() => {
  dispose?.();
  document.cookie = 'login=; max-age=0; path=/';
  syncLoginStorage(false);
});

it('disables the cache and clears stale login hints on a 401 with retained identity', () => {
  const [error, setError] = createSignal<Error | null>(null);
  mocks.query.mockReturnValue({
    get error() {
      return error();
    },
    get isSuccess() {
      return error() === null;
    },
    data: { authenticated: true, id: 'account' },
  });
  createRoot((cleanup) => {
    dispose = cleanup;
    useSyncLoginCookie();
  });
  expect(setGraphqlSoupSessionActive).toHaveBeenLastCalledWith(true);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith('account');
  expect(setEmailOutboxSession).toHaveBeenLastCalledWith('account');

  setError(new ThrownResultError([{ code: 'UNAUTHORIZED', message: '' }]));

  expect(setGraphqlSoupSessionActive).toHaveBeenLastCalledWith(false);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith(undefined);
  // The session ends before the account goes, so no live socket is asked
  // who it is again.
  expect(
    vi.mocked(setGraphqlSoupSessionActive).mock.invocationCallOrder.at(-1)
  ).toBeLessThan(
    vi.mocked(setGraphqlSoupSessionAccount).mock.invocationCallOrder.at(-1) ?? 0
  );
  expect(setEmailOutboxSession).toHaveBeenLastCalledWith(undefined);
  expect(hasLoginCookie()).toBe(false);

  setError(null);
  expect(setGraphqlSoupSessionActive).toHaveBeenLastCalledWith(true);
  expect(setEmailOutboxSession).toHaveBeenLastCalledWith('account');
  expect(hasLoginCookie()).toBe(true);
});

it.each([null, 'NETWORK_ERROR', 'INTERNAL_SERVER_ERROR'])(
  'preserves the session for pending or transient auth failures: %s',
  (code) => {
    mocks.query.mockReturnValue({
      isSuccess: false,
      error: code ? new ThrownResultError([{ code, message: '' }]) : null,
      get data() {
        throw new Error('Must not read pending query data');
      },
    });
    createRoot((cleanup) => {
      dispose = cleanup;
      useSyncLoginCookie();
    });
    expect(setGraphqlSoupSessionActive).not.toHaveBeenCalled();
    expect(setEmailOutboxSession).not.toHaveBeenCalled();
    expect(hasLoginCookie()).toBe(true);
  }
);

it('keeps a successful signed-out response off the cache', () => {
  mocks.query.mockReturnValue({
    isSuccess: true,
    error: null,
    data: { authenticated: false },
  });
  createRoot((cleanup) => {
    dispose = cleanup;
    useSyncLoginCookie();
  });
  expect(setGraphqlSoupSessionActive).toHaveBeenCalledWith(false);
  expect(setEmailOutboxSession).toHaveBeenCalledWith(undefined);
  expect(hasLoginCookie()).toBe(false);
});

it('forgets the account while a login replaces the session, and reports the one the query then shows', () => {
  const [pending, setPending] = createSignal(false);
  const [fetching, setFetching] = createSignal(false);
  const [id, setId] = createSignal('old-account');
  mocks.sessionPending.mockImplementation(pending);
  mocks.query.mockReturnValue({
    isSuccess: true,
    error: null,
    get isFetching() {
      return fetching();
    },
    get data() {
      return { authenticated: true, id: id() };
    },
  });
  createRoot((cleanup) => {
    dispose = cleanup;
    useSyncLoginCookie();
  });
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith('old-account');

  // The retained identity may be the previous account's.
  setPending(true);
  setFetching(true);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith(undefined);
  expect(setGraphqlSoupSessionActive).not.toHaveBeenCalledWith(false);
  expect(hasLoginCookie()).toBe(true);

  // The session stops being pending before the query's store has the new
  // identity: the retained one must not be reported.
  setPending(false);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith(undefined);
  expect(setGraphqlSoupSessionAccount).not.toHaveBeenLastCalledWith(
    'old-account'
  );

  batch(() => {
    setId('new-account');
    setFetching(false);
  });
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith('new-account');
});

it('reports the same account again after a login replaced the session', () => {
  const [pending, setPending] = createSignal(false);
  mocks.sessionPending.mockImplementation(pending);
  mocks.query.mockReturnValue({
    isSuccess: true,
    isFetching: false,
    error: null,
    data: { authenticated: true, id: 'account' },
  });
  createRoot((cleanup) => {
    dispose = cleanup;
    useSyncLoginCookie();
  });
  setPending(true);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith(undefined);
  setPending(false);
  expect(setGraphqlSoupSessionAccount).toHaveBeenLastCalledWith('account');
});
