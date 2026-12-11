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
import { setCacheSessionAccount } from '@service-storage/cache-session-host';
import { setCrmAccessAccount } from '@service-storage/crm-access-authority';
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
      setCacheSessionAccount(undefined);
      setCrmAccessAccount(undefined);
      return;
    }
    if (!query.isSuccess) return;
    const account = captureQueryAccount(
      query.data.authenticated ? query.data.id : undefined
    );
    setCacheSessionAccount(account?.userId, account?.session);
    setCrmAccessAccount(account?.userId, account?.session);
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
        if (authenticated) {
          // Before the clients exist, so their sockets are checked against it.
          setGraphqlSoupSessionAccount(accountId);
          setGraphqlSoupSessionActive(true);
        } else {
          // Ends the session first: taking the account from a live socket
          // reads as a login and would ask that socket who it is again.
          setGraphqlSoupSessionActive(false);
          setGraphqlSoupSessionAccount(undefined);
        }
        setEmailOutboxSession(accountId || undefined);
      }
    )
  );
}
