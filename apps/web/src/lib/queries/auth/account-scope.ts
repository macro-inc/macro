import { scheduledActionKeys } from '@app/features/routines/queries/keys';
import { thrownResultErrorHasCode } from '@core/util/result';
import { resetMacroApiToken } from '@service-auth/fetch';
import { promiseTimeout, until } from '@solid-primitives/promise';
import {
  hashKey,
  type MutationFunctionContext,
  partialMatchKey,
} from '@tanstack/solid-query';
import { channelKeys } from '../channel/keys';
import { forgetOwnChannelWrites } from '../channel/own-writes';
import { queryClient } from '../client';
import { emailKeys } from '../email/keys';
import { forgetInboxRemovals } from '../email/link-removal';
import { storageKeys } from '../storage/keys';
import { accountSession, setAccountSession } from './account-session';
import { authKeys } from './keys';

const ACCOUNT_SOURCE_PREFIXES = [
  channelKeys.directory._def,
  channelKeys.joinedNames._def,
  channelKeys.quickAccessGraphql._def,
  emailKeys.links._def,
  emailKeys.inboxSuggestion._def,
  authKeys.emailConnectionProviders._def,
  emailKeys.linksHealthProbe._def,
  emailKeys.userLabels._def,
  authKeys.userNameSelf._def,
  scheduledActionKeys.draftJobs.queryKey,
  storageKeys.deleted.list.queryKey,
];

/** Captured before async work; a new login fences even a return to the same account. */
export type QueryAccount = { userId: string; session: number };
let stopWaitingForIdentity: (() => void) | undefined;

export class QueryAccountChangedError extends Error {
  constructor() {
    super('Query account changed');
  }
}

export function captureQueryAccount(
  userId: string | undefined
): QueryAccount | undefined {
  const current = accountSession();
  return userId && !current.pending
    ? { userId, session: current.epoch }
    : undefined;
}

export function queryAccountSessionPending(): boolean {
  return accountSession().pending;
}

export { queryAccountSession } from './account-session';

export function currentQueryAccount(): QueryAccount | undefined {
  if (
    thrownResultErrorHasCode(
      queryClient.getQueryState(authKeys.userInfo.queryKey)?.error,
      'UNAUTHORIZED'
    )
  )
    return;
  return captureQueryAccount(knownUserId());
}

/** Who the identity read last said is signed in. */
function knownUserId(): string | undefined {
  const identity = queryClient.getQueryData<{
    id?: string;
    authenticated?: boolean;
  }>(authKeys.userInfo.queryKey);
  return identity?.authenticated === true ? identity.id : undefined;
}

export function isCurrentQueryAccount(
  account: QueryAccount | undefined
): account is QueryAccount {
  const current = currentQueryAccount();
  return (
    !!account &&
    current?.userId === account.userId &&
    current.session === account.session
  );
}

export function assertQueryAccount(
  account: QueryAccount | undefined
): asserts account is QueryAccount {
  if (!isCurrentQueryAccount(account)) throw new QueryAccountChangedError();
}

/** How long to wait for a sign-in under way to say who signed in. */
const IDENTITY_WAIT_MS = 10_000;

/**
 * Whether a sign-in may have replaced `userId`, who the app can keep showing
 * after it: while one has not said who signed in this waits for that, or
 * assumes so after a while.
 */
export async function replacedBySignIn(userId: string): Promise<boolean> {
  if (!accountSession().pending) {
    const current = currentQueryAccount();
    return current !== undefined && current.userId !== userId;
  }
  const proven = until(() => !accountSession().pending);
  try {
    await Promise.race([proven, promiseTimeout(IDENTITY_WAIT_MS)]);
  } finally {
    proven.dispose();
  }
  return currentQueryAccount()?.userId !== userId;
}

/** MutationFunctionContext.meta is captured by TanStack at execute, unlike live observer options. */
export function mutationQueryAccount(
  context: MutationFunctionContext
): QueryAccount | undefined {
  const value = context.meta?.queryAccount;
  if (
    !value ||
    typeof value !== 'object' ||
    !('userId' in value) ||
    !('session' in value) ||
    typeof value.userId !== 'string' ||
    typeof value.session !== 'number'
  )
    return;
  return { userId: value.userId, session: value.session };
}

/** Keep the app shell's retained identity, but stop account-source reads until
 * a new auth request confirms the replacement session. Cached/manual writes
 * cannot reopen this gate. An old auth request is canceled before invalidation.
 * The channel writes the old sign-in made, which directories lay over what
 * they read, go with its queries. */
export async function resetQueryAccountSession(): Promise<void> {
  stopWaitingForIdentity?.();
  resetMacroApiToken();
  const epoch = accountSession().epoch + 1;
  setAccountSession({ epoch, pending: true });
  forgetOwnChannelWrites(queryClient);
  forgetInboxRemovals(queryClient);
  const cache = queryClient.getQueryCache();
  for (const query of cache.findAll({
    predicate: (query) =>
      ACCOUNT_SOURCE_PREFIXES.some((prefix) =>
        partialMatchKey(query.queryKey, prefix)
      ),
  }))
    query.reset();
  const identity = cache.find({
    queryKey: authKeys.userInfo.queryKey,
    exact: true,
  });
  // Drain the canceled request's continuations before observing fresh success.
  // A promise already resolved just before login may still be publishing data.
  if (identity) await identity.cancel({ revert: true });
  if (accountSession().epoch !== epoch) return;
  stopWaitingForIdentity = cache.subscribe((event) => {
    if (
      event.type !== 'updated' ||
      event.action.type !== 'success' ||
      event.action.manual ||
      event.query.queryHash !== hashKey(authKeys.userInfo.queryKey) ||
      accountSession().epoch !== epoch
    )
      return;
    stopWaitingForIdentity?.();
    stopWaitingForIdentity = undefined;
    setAccountSession({ epoch, pending: false, userId: knownUserId() });
  });
}
