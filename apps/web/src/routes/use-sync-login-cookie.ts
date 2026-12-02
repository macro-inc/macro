import {
  getLoginCookieOptions,
  syncLoginStorage,
  updateCookie,
} from '@core/util/cookies';
import { thrownResultErrorHasCode } from '@core/util/result';
import {
  captureQueryAccount,
  queryAccountSessionPending,
} from '@queries/auth/account-scope';
import { useUserInfoQuery } from '@queries/auth/user-info';
import { setEmailOutboxSession } from '@queries/email/outbox-session';
import { setCrmAccessSession } from '@service-storage/crm-access-cache';
import {
  setGraphqlSoupSessionAccount,
  setGraphqlSoupSessionActive,
} from '@service-storage/graphql-soup';
import { createEffect, on } from 'solid-js';

/** Keep session clients and login hints in sync with definitive auth results. */
export function useSyncLoginCookie() {
  const query = useUserInfoQuery();
  createEffect(() => {
    if (thrownResultErrorHasCode(query.error, 'UNAUTHORIZED')) {
      setCrmAccessSession(undefined);
      return;
    }
    if (!query.isSuccess) return;
    const account = captureQueryAccount(
      query.data.authenticated ? query.data.id : undefined
    );
    setCrmAccessSession(account?.userId, account?.session);
  });

  // Set while a login replaces the session, until the query shows the identity
  // it read: the session stops being pending before solid-query's store has
  // the new identity, so the retained previous one shows for a moment.
  let awaitingIdentity = false;
  createEffect(
    on(
      () => {
        // A 401 wins over retained identity from a previous successful fetch.
        if (thrownResultErrorHasCode(query.error, 'UNAUTHORIZED')) return false;
        // A login is replacing the session: the retained identity may be the
        // previous account's until the new one is read.
        if (queryAccountSessionPending()) {
          awaitingIdentity = true;
          return null;
        }
        if (awaitingIdentity) {
          if (query.isFetching) return null;
          awaitingIdentity = false;
        }
        // Loading and transient failures must preserve offline session state.
        if (!query.isSuccess) return undefined;
        return query.data.authenticated ? query.data.id : false;
      },
      (accountId) => {
        if (accountId === undefined) return;
        if (accountId === null) {
          // Live notifications wait until the new account is known.
          setGraphqlSoupSessionAccount(undefined);
          return;
        }
        const authenticated = accountId !== false;
        const { value, ...options } = getLoginCookieOptions(authenticated);
        updateCookie('login', value, options);
        syncLoginStorage(authenticated);
        setGraphqlSoupSessionAccount(accountId || undefined);
        setGraphqlSoupSessionActive(authenticated);
        setEmailOutboxSession(accountId || undefined);
      }
    )
  );
}
