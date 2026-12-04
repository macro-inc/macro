import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { clearNativeDiagnostics } from '@app/observability/native-diagnostics';
import { reloadApp } from '@app/observability/reload';
import { SERVER_HOSTS } from '@core/constant/servers';
import { clearRecentBackgrounds } from '@core/media/recent-background-state';
import { clearPipedreamCallbacks } from '@core/pipedream/connect-callback';
import { syncLoginStorage } from '@core/util/cookies';
import { isTauri } from '@core/util/platform';
import { clearPostLoginRedirect } from '@core/util/postLoginRedirect';
import { clearRegisteredCaches } from '@graphql-cache/lifecycle';
import { getOrCreateCacheScope, rotateCacheScope } from '@graphql-cache/scope';
import { type Span, Telemetry } from '@macro-inc/observability';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import { clearTeamCalendarQueries } from '@queries/calendar/team-cache';
import {
  queryClient,
  queryPersistence,
  queryPersistenceScope,
} from '@queries/client';
import {
  clearLocalDrafts,
  flushLocalDrafts,
  listLocalDrafts,
} from '@queries/email/local-drafts';
import { setEmailOutboxSession } from '@queries/email/outbox-session';
import {
  readEmailSendIntents,
  settledSendAttempt,
} from '@queries/email/send-queue';
import { deleteRetiredScopeStores } from '@queries/persistence/account-scoped-stores';
import { resetGraphqlSoupDoneSession } from '@queries/soup/graphql/done-session';
import { resetSoupFeedInserts } from '@queries/soup/graphql/feed-inserts';
import { clearSyncDebug } from '@queries/soup/sync/sync-debug';
import { clearDocumentQueryCache } from '@queries/storage/document-cache';
import { clearOfflineDocumentContexts } from '@queries/storage/documentLoad/offline-context-runtime';
import { authServiceClient } from '@service-auth/client';
import {
  closeGraphqlSoupWebSockets,
  recordGraphqlMutationQueueCleared,
  setGraphqlSoupSessionActive,
} from '@service-storage/graphql-soup';
import { raceTimeout } from '@solid-primitives/promise';
import { createCallback } from '@solid-primitives/rootless';
import { confirmDialog } from '@ui';
import { getOwner } from 'solid-js';
import {
  clearComposerStorage,
  endComposerStorageClear,
} from './clear-composer-storage';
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

const unauthenticatedUserInfo: UserInfoData = {
  id: '',
  permissions: [],
  email: '',
  name: null,
  licenseStatus: 'inactive',
  tutorialComplete: false,
  isAgent: false,
  group: null,
  hasChromeExt: false,
  authenticated: false,
  userId: '',
  hasTrialed: false,
  aiDataConsent: false,
  referralCode: '',
  createdAt: undefined,
};

/** Bounds the deletion of retired scopes' stores; the next session never reads them. */
const RETIRED_STORE_DELETE_TIMEOUT_MS = 5000;
/** Bounds emptying the recent background list behind its queued writes. */
const RECENT_BACKGROUNDS_CLEAR_TIMEOUT_MS = 5000;
/**
 * Bounds the server sign-out, including the refresh and retry an older auth
 * service needs: past it the device is signed out locally regardless.
 */
export const SERVER_SIGN_OUT_TIMEOUT_MS = 15_000;

export function clearLocalAuthSession(
  cause: 'logout' | 'session-expired' = 'logout'
): Promise<void> {
  return Telemetry.span('auth.logout.clear_local', async (span) => {
    span.setAttr('auth.logout.cause', cause);
    try {
      await clearLocalSession(span, cause);
    } catch (error) {
      span.error(error);
      throw error;
    }
  });
}

function clearLocalSession(
  span: Span,
  cause: 'logout' | 'session-expired'
): Promise<void> {
  return clearRegisteredCaches(async (clearCaches) => {
    try {
      await wipeLocalSession(span, clearCaches, cause);
    } finally {
      // Even after a failed wipe: a fence left up would keep every composer
      // from saving a draft until the page reloads.
      endComposerStorageClear();
    }
  });
}

async function wipeLocalSession(
  span: Span,
  clearCaches: () => Promise<void>,
  cause: 'logout' | 'session-expired'
): Promise<void> {
  const diagnosticsCleared = clearNativeDiagnostics();
  clearPipedreamCallbacks();
  document.cookie =
    'login=false; expires=Thu, 01 Jan 1970 00:00:00 UTC; max-age=0; path=/; SameSite=Lax';
  setEmailOutboxSession(undefined);
  syncLoginStorage(false);
  // After the login marker is gone: the sync debug view records nothing
  // from here on, even from a sync the cache wipe below restarts.
  clearSyncDebug();
  const documentContextsCleared = clearOfflineDocumentContexts();
  clearDocumentQueryCache(queryClient);
  clearTeamCalendarQueries();
  // Device-wide, not per account; settles whether or not storage took it.
  const backgroundsCleared = raceTimeout(
    clearRecentBackgrounds(),
    RECENT_BACKGROUNDS_CLEAR_TIMEOUT_MS
  );
  // Start every wipe before waiting, including stores not hydrated this session.
  const results = await Promise.allSettled([
    diagnosticsCleared,
    // Reads the queue before the cache wipe below deletes it.
    recordGraphqlMutationQueueCleared(cause),
    Promise.resolve().then(clearComposerStorage),
    documentContextsCleared,
    // Publishing a signed-out query can retire the physical cache host.
    // Keep that publication behind its write drain and storage cleanup.
    (async () => {
      try {
        await clearCaches();
      } finally {
        span.setAttr(
          'auth.logout.scopes_cleared',
          await queryPersistence.clear()
        );
      }
    })(),
    clearLocalDrafts(),
  ]);
  const failedSteps = results.filter(
    (result) => result.status === 'rejected'
  ).length;
  span.setAttr('auth.logout.failed_steps', failedSteps);
  span.setAttr(
    'auth.logout.recent_backgrounds_cleared',
    (await backgroundsCleared) === true
  );
  if (failedSteps > 0) await rotateCacheScope();
  const nextScope = getOrCreateCacheScope();
  // After a rotation this page's stores are retired: no later write may
  // recreate one, including the signed-out marker set below.
  if (nextScope !== queryPersistenceScope) queryPersistence.dispose();
  // A rotated scope is never read again: delete its stores, and those of
  // scopes earlier logouts rotated, so none of their records stay behind.
  await span.span('auth.logout.delete_retired_stores', async (deletion) => {
    const retired = await raceTimeout(
      deleteRetiredScopeStores(nextScope, queryPersistenceScope),
      RETIRED_STORE_DELETE_TIMEOUT_MS
    );
    deletion.setAttr(
      'auth.logout.retired_stores_deleted',
      retired?.deleted ?? 0
    );
    deletion.setAttr(
      'auth.logout.retired_stores_blocked',
      retired?.blocked ?? 0
    );
    deletion.setAttr('auth.logout.retired_stores_failed', retired?.failed ?? 0);
    deletion.setAttr(
      'auth.logout.retired_stores_timed_out',
      retired === undefined
    );
  });
  // Only after the wipes: clearing the cache needs its registered host.
  setGraphqlSoupSessionActive(false);
  resetGraphqlSoupDoneSession();
  resetSoupFeedInserts();
  queryClient.setQueryData(authKeys.userInfo.queryKey, unauthenticatedUserInfo);
}

/**
 * Tells the auth service to clear this device's session cookies and end the
 * account's single sign-on sessions, which it does from an expired access
 * token too. An auth service that predates optional-auth logout answers
 * 401 to an expired access token without clearing anything, so a 401 gets
 * one refresh and one retry. Settles within SERVER_SIGN_OUT_TIMEOUT_MS; an
 * answer after that still clears the cookies.
 */
export function endServerSession(): Promise<void> {
  return Telemetry.span('auth.logout.server', async (span) => {
    const ended = await raceTimeout(
      signOutOfServer(span),
      SERVER_SIGN_OUT_TIMEOUT_MS
    );
    span.setAttr('auth.logout.server_timed_out', ended === undefined);
  });
}

async function signOutOfServer(span: Span): Promise<true> {
  let result = await authServiceClient.logout();
  if (
    result.isErr() &&
    result.error.some((error) => error.code === 'UNAUTHORIZED')
  ) {
    span.setAttr('auth.logout.retried', true);
    const refreshed = await refreshSessionForSignOut();
    if (refreshed.isOk()) result = await authServiceClient.logout();
  }
  span.setAttr('auth.logout.server_ok', result.isOk());
  if (result.isErr()) {
    span.setAttr(
      'auth.logout.server_error',
      result.error[0]?.code ?? 'UNKNOWN_ERROR'
    );
  }
  return true;
}

/**
 * Signs this device out of the server and clears what it kept locally. First
 * nothing may refresh the session: a refresh or a Soup websocket reconnect
 * (which refreshes) finishing after the server cleared the cookies would put
 * the signed-out account's back.
 */
export async function signOutDevice(): Promise<void> {
  let results: PromiseSettledResult<void>[];
  try {
    await suspendSessionRefresh();
    closeGraphqlSoupWebSockets();
    // Both settle before anything resumes: a refresh let through while the
    // server is still signing out would land after it.
    results = await Promise.allSettled([
      clearLocalAuthSession(),
      endServerSession(),
    ]);
  } catch (error) {
    resumeSessionRefresh();
    throw error;
  }
  const failed = results.find((result) => result.status === 'rejected');
  if (failed) {
    // Still signed in here: let the session refresh again.
    resumeSessionRefresh();
    throw failed.reason;
  }
}

export function useLogout() {
  const analytics = useAnalytics();
  const owner = getOwner();

  return createCallback(async () => {
    let warning: string | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const inspectDrafts = async () => {
        await flushLocalDrafts();
        const [drafts, sends] = await Promise.all([
          listLocalDrafts(),
          readEmailSendIntents(),
        ]);
        return { drafts, sends };
      };
      const { drafts, sends } = await Promise.race([
        inspectDrafts(),
        new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(new Error('Draft storage timed out')),
            3000
          );
        }),
      ]);
      const unsynced = drafts.filter((draft) => draft.status !== 'synced');
      if (unsynced.length)
        warning = `${unsynced.length} draft(s) have changes saved only on this device. Signing out removes those changes and their pending attachments.`;
      if (sends.some((send) => settledSendAttempt(send)?.status !== 'SENT'))
        warning = [
          warning,
          'Pending sends remain saved for this account and resume when you sign in again. Sends already accepted by the server may still be delivered; signing out does not cancel them.',
        ]
          .filter(Boolean)
          .join(' ');
    } catch {
      warning =
        'Draft storage could not be checked. Signing out removes unsubmitted drafts and their pending attachments. Approved sends stay saved for this account; sends already accepted by the server may still be delivered.';
    } finally {
      clearTimeout(timer);
    }
    if (
      warning &&
      !(await confirmDialog(
        {
          title: 'Sign out and remove local drafts?',
          body: warning,
          confirmLabel: 'Sign out',
        },
        { owner }
      ))
    )
      return;
    clearPostLoginRedirect();
    // Refresh first if the access token is stale: the unregister below may
    // outlast its time box, and once signing out suspends refreshes, a late
    // 401 could no longer refresh and retry, leaving this device registered.
    // Only where something is registered: elsewhere the refresh would only
    // mint tokens the sign-out discards, and one still under way holds the
    // sign-out (which waits for it) for up to its 12 s deadline.
    if (hasPushRegistrations()) await raceTimeout(ensureFreshSession(), 3000);
    // Must run before the session is torn down — the unregister call is
    // authenticated. Time-boxed so a hung request can't block logout.
    await raceTimeout(unregisterPushRegistrationsForLogout(), 3000);
    await signOutDevice();
    analytics.track('sign_out');
    analytics.reset();

    // The Tauri shell (desktop and mobile alike) can never navigate to the
    // identity provider: its navigation plugin treats any off-origin URL as
    // external and hands it to the system browser, which leaves the webview
    // sitting on the signed-in screen. End the provider session with a
    // background request instead and route the webview to /login in place.
    if (isTauri()) {
      await fetch(SERVER_HOSTS['auth-logout'], {
        credentials: 'include',
        mode: 'no-cors',
        redirect: 'manual',
      }).catch(() => {});
      // Write the login URL directly: the router commits a navigation only
      // after its transition settles, which lands after the reload has
      // already restarted the signed-in route with no session to load.
      window.history.replaceState(null, '', '#/login');
      // Native login reuses this WebView. End the document lifetime so queued
      // editor callbacks can never adopt the next account's draft session.
      reloadApp('logout');
    } else {
      window.location.href = SERVER_HOSTS['auth-logout'];
    }
  });
}
