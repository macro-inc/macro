import { ROUTER_BASE_CONCAT, toBaseRelative } from '@app/constants/routerBase';
import { t } from '@app/lib/i18n';
import { updateUserAuth } from '@core/auth';
import {
  createNativeAuthSession,
  openDesktopAuthSession,
} from '@core/auth/native-auth';
import { toast } from '@core/component/Toast/Toast';
import { PaywallKey, usePaywallState } from '@core/constant/PaywallState';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { formatDate, formatTime } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { isPlatform } from '@core/util/platform';
import { getWebOrigin } from '@core/util/webOrigin';
import { Telemetry } from '@macro-inc/observability';
import { useInitGmailLink } from '@queries/auth';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import {
  prefetchEmailConnectionProviders,
  useInitOutlookLink,
} from '@queries/auth/outlook-link';
import { invalidateUserInfo } from '@queries/auth/user-info';
import { invalidateEmailLinks, useEmailLinksQuery } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { ConsentScopes } from '@service-auth/client';
import { findTooManyPendingLinks } from '@service-auth/pending-links-refusal';
import {
  ALREADY_INITIALIZED_CODE,
  emailClient,
  INBOX_BEING_REMOVED_CODE,
  INBOX_CHANGED_CODE,
  INBOX_IDENTITY_CONFLICT_CODE,
  NO_GMAIL_GRANT_CODE,
  SHARED_INBOX_CONFLICT_CODE,
} from '@service-email/client';
import type {
  ListLinksResponse,
  ResyncResponse,
  UserProvider,
} from '@service-email/generated/schemas';
import type { UseQueryResult } from '@tanstack/solid-query';
import type { DialogHandle } from '@ui';
import { isToday, isTomorrow } from 'date-fns';
import { err, okAsync, ResultAsync } from 'neverthrow';
import { batch, createMemo, createSignal, getOwner } from 'solid-js';
import { match } from 'ts-pattern';
import { inboxAuthorizationUrl } from './consent';
import { DESKTOP_INBOX_LINK_RETURN_PATH } from './desktop-return-page';
import {
  announceAlreadyConnected,
  announceConsentCancelled,
  announceLinkedInbox,
  INBOX_CHANGED_MESSAGE,
  INBOX_IDENTITY_CONFLICT_MESSAGE,
  type InboxAddition,
} from './link-outcome';
import { type ConnectPurpose, selectEmailProvider } from './ProviderDialog';
import { rememberInboxLinkReturn } from './return-layout';
import { requestShareInboxConfirmation } from './share-conflict';

const [emailRefetchInterval, setEmailRefetchInterval] = createSignal<
  number | undefined
>();

function hasEmailLinks(query: UseQueryResult<ListLinksResponse, Error>) {
  if (!queryReadyGate(query)) {
    return false;
  }
  return query.data.links.length > 0;
}

export function useEmailLinksStatus() {
  const query = useEmailLinksQuery();
  return createMemo(() => {
    return hasEmailLinks(query);
  });
}

type InitEmailLinkArgs = {
  linkId?: string;
  completionToken?: string;
  forceShare?: boolean;
};

type EmailInitError =
  | { tag: 'PaymentRequired' }
  /** The email link has already been initialized*/
  | { tag: 'AlreadyInitialized' }
  /** No Gmail grant to provision from — scope declined at consent or grant removed. */
  | { tag: 'NoGmailGrant' }
  /** The mailbox is already connected by another user; confirm to share it. */
  | { tag: 'SharedInboxConflict'; emailAddress: string; ownerEmail: string }
  /** The mailbox is still being removed from Macro; retry once that finishes. */
  | { tag: 'InboxBeingRemoved' }
  /** The Microsoft mailbox signed in at consent is not the one an inbox at that address syncs. */
  | { tag: 'IdentityConflict' }
  /** The inbox changed while it was being connected; connecting again works. */
  | { tag: 'Changed' }
  | { tag: 'FailedToInitialize'; message: string };

function parseSharedInboxConflict(message: string): {
  emailAddress: string;
  ownerEmail: string;
} {
  try {
    const parsed = JSON.parse(message) as {
      emailAddress?: string;
      existingOwnerEmail?: string;
    };
    return {
      emailAddress: parsed.emailAddress ?? '',
      ownerEmail: parsed.existingOwnerEmail ?? '',
    };
  } catch {
    return { emailAddress: '', ownerEmail: '' };
  }
}

/**
 * Calls email service to start syncing and initialize a new email link.
 *
 * Pass `linkId` to complete a multi-inbox add via the `/link/gmail` flow — init will
 * read the `in_progress_user_link` row and provision a second `email_links` scoped to
 * that linked email. Omit for the first-time signup path.
 *
 * `completionToken` is the `token` the provider callback returned to the
 * browser that consented. Init refuses a `linkId` without it, so a consent
 * link sent to someone else connects their mailbox to no one.
 *
 * Pass `forceShare` to confirm promoting a mailbox another user already connected into
 * a shared inbox, after the user accepts the `SharedInboxConflict` prompt.
 *
 * @returns ok with the id of the inbox now accessible, err if syncing failed
 */
function initEmailLink(
  args?: InitEmailLinkArgs
): ResultAsync<string, EmailInitError> {
  return ResultAsync.fromSafePromise(
    emailClient.init({
      linkId: args?.linkId,
      completionToken: args?.completionToken,
      forceShare: args?.forceShare,
    })
  ).andThen((initResult) => {
    if (initResult.isErr()) {
      if (isPaymentRequired(initResult.error))
        return err<string, EmailInitError>({ tag: 'PaymentRequired' });
      const conflict = initResult.error.find(
        (e) => e.code === SHARED_INBOX_CONFLICT_CODE
      );
      if (conflict) {
        const conflictError: EmailInitError = {
          tag: 'SharedInboxConflict',
          ...parseSharedInboxConflict(conflict.message),
        };
        return err<string, EmailInitError>(conflictError);
      }
      if (initResult.error.some((e) => e.code === NO_GMAIL_GRANT_CODE)) {
        return err<string, EmailInitError>({ tag: 'NoGmailGrant' });
      }
      if (initResult.error.some((e) => e.code === INBOX_BEING_REMOVED_CODE)) {
        return err<string, EmailInitError>({ tag: 'InboxBeingRemoved' });
      }
      if (
        initResult.error.some((e) => e.code === INBOX_IDENTITY_CONFLICT_CODE)
      ) {
        return err<string, EmailInitError>({ tag: 'IdentityConflict' });
      }
      if (initResult.error.some((e) => e.code === INBOX_CHANGED_CODE)) {
        return err<string, EmailInitError>({ tag: 'Changed' });
      }
      const error: EmailInitError = initResult.error.some(
        (e) => e.code === ALREADY_INITIALIZED_CODE
      )
        ? { tag: 'AlreadyInitialized' }
        : { tag: 'FailedToInitialize', message: 'Failed to initialize' };
      return err<string, EmailInitError>(error);
    }
    return okAsync<string, EmailInitError>(initResult.value.link_id);
  });
}

/**
 * The time in ms between making a polling fetch for
 * new emails during the sync process.
 */
const EMAIL_POLLING_INTERVAL = 1_000;

/**
 * How long in ms we should poll for emails during the sync process.
 */
const EMAIL_POLLING_TIMEOUT = 20_000;

/**
 * Starts a polling fetch for new emails during the sync process.
 */
function startEmailPolling() {
  if (emailRefetchInterval()) return;
  setEmailRefetchInterval(EMAIL_POLLING_INTERVAL);
  setTimeout(() => {
    stopEmailPolling();
  }, EMAIL_POLLING_TIMEOUT);
}

/**
 * Stops the polling fetch for new emails during the sync process.
 */
function stopEmailPolling() {
  setEmailRefetchInterval(undefined);
}

/**
 * Disconnects the email service and invalidates the email links query.
 *
 * NOTE: only to be used in development
 *
 * @returns ok if the email service was disconnected, err if it failed to disconnect
 */
function disconnectEmail(): ResultAsync<void, 'failed-to-disconnect'> {
  return ResultAsync.fromSafePromise(emailClient.stopSync()).andThen(
    (response) =>
      response.isErr() ? err('failed-to-disconnect') : okAsync(void 0)
  );
}

/**
 * Enqueues a fresh backfill for a linked inbox. Idempotent on the backend: a
 * no-op when a backfill is already in progress.
 *
 * @returns ok with the resync response, err if it failed
 */
function resyncInbox(
  linkId: string
): ResultAsync<ResyncResponse, 'failed-to-resync'> {
  return ResultAsync.fromSafePromise(
    emailClient.resyncLink({ linkId })
  ).andThen((response) =>
    response.isErr() ? err('failed-to-resync') : okAsync(response.value)
  );
}

/**
 * Initializes email syncing, starts polling, and invalidates relevant queries.
 * Unlike useEmailLinks().initEmailLink, this does not require SolidJS context.
 */
export function initAndStartEmailSync() {
  const invalidations = async () => {
    invalidateEmailLinks();
    await updateUserAuth();
    await invalidateUserInfo();
  };

  return initEmailLink().map(startEmailPolling).map(invalidations);
}

/**
 * The backend gates additional inboxes behind a paid subscription and answers
 * `POST /link/gmail` with 402 when the user isn't entitled. The auth client maps
 * that to a `PAYMENT_REQUIRED` error code; the add-inbox flow surfaces the
 * paywall instead of a generic failure so the backend stays the source of truth
 * on entitlement.
 */
function isPaymentRequired(errors: ReadonlyArray<{ code: string }>): boolean {
  return errors.some((error) => error.code === 'PAYMENT_REQUIRED');
}

/**
 * The backend answers `POST /link/gmail` and `/link/outlook` with 429 when the
 * user already has as many connect attempts pending as they may. Starting a
 * connect releases that provider's attempts that never came back, so the
 * limit is filled by attempts that came back or by other providers'; the
 * refusal says when a new connect can start.
 */
function announceTooManyPendingLinks(retryAt: Date | undefined) {
  const subtext = retryAt && tryAgainAt(retryAt);
  toast.failure('Too many inbox connections in progress', { subtext });
}

/**
 * When a refused connect can start: normally later today or tomorrow, but the
 * time can already have passed when the response arrives.
 */
function tryAgainAt(retryAt: Date): string {
  if (retryAt.getTime() <= Date.now()) return 'Try again now';
  const time = formatTime(retryAt);
  if (isToday(retryAt)) return `Try again at ${time}`;
  if (isTomorrow(retryAt)) return `Try again tomorrow at ${time}`;
  return `Try again ${formatDate(retryAt, { showTime: true })}`;
}

type AddInboxOptions = {
  scopes?: ConsentScopes;
  provider?: UserProvider;
  reconnectLinkId?: string;
  emailAddress?: string;
  /** Run IMAP discovery immediately for `emailAddress` on open. */
  autoDiscover?: boolean;
  /** Calendar entry points pass `calendar` so the account chooser says so. */
  purpose?: ConnectPurpose;
};

/**
 * Starts the add-inbox flow: fetches the selected provider's authorization URL and
 * navigates the browser to the OAuth consent page. The callback returns to
 * `/inbox-link-callback`, which provisions the new link.
 *
 * `scopes` selects which permissions the consent screen asks for. Calendar
 * entry points and reconnects of previously enabled calendars request calendar
 * access. A healthy mailbox upgrade passes `calendar`; a revoked account needs
 * `gmail_and_calendar` to restore both capabilities.
 *
 * On native mobile OAuth runs in a platform authentication browser via
 * the Tauri auth plugin (the app never navigates away), and the link is
 * provisioned here directly with the `link_id` from the init response. A
 * shared-inbox conflict is surfaced through `requestShareInboxConfirmation`,
 * rendered by the globally mounted dialog.
 *
 * Desktop opens consent in the system browser, which ends on a Macro page that
 * hands a macro:/// deep link to the app; web navigates the page. Both stash the current layout against the
 * new link id so the callback restores it. Native mobile needs no stash: its
 * layout never unmounts.
 *
 * A plain add (mailbox consent, no account named) also records the inboxes
 * already connected, so a chooser that returns one of them is reported as
 * already connected instead of as a new account.
 */
export function useAddInboxFlow() {
  const owner = getOwner();
  // Every caller can open the provider chooser.
  prefetchEmailConnectionProviders();
  const initGmailLink = useInitGmailLink();
  const initOutlookLink = useInitOutlookLink();
  const { query, initEmailLink } = useEmailLinks();
  const { showPaywall } = usePaywallState();

  const completeNativeLink = async (
    linkId: string,
    completionToken: string | undefined,
    forceShare: boolean,
    addition: InboxAddition | undefined
  ) => {
    await initEmailLink({ linkId, completionToken, forceShare }).match(
      async (connectedLinkId) => {
        await query.refetch();
        announceLinkedInbox(connectedLinkId, addition);
      },
      async (error) => {
        if (error.tag === 'PaymentRequired') {
          showPaywall(PaywallKey.MULTI_INBOX);
          return;
        }
        if (error.tag === 'AlreadyInitialized') {
          await query.refetch();
          announceAlreadyConnected(addition?.provider);
          return;
        }
        if (error.tag === 'SharedInboxConflict' && !forceShare) {
          requestShareInboxConfirmation({
            emailAddress: error.emailAddress,
            ownerEmail: error.ownerEmail,
            onShare: () =>
              fireAndForget(
                completeNativeLink(linkId, completionToken, true, addition),
                'add-inbox'
              ),
          });
          return;
        }
        if (error.tag === 'IdentityConflict') {
          toast.failure(INBOX_IDENTITY_CONFLICT_MESSAGE);
          return;
        }
        if (error.tag === 'Changed') {
          toast.failure(INBOX_CHANGED_MESSAGE);
          return;
        }
        toast.failure('Failed to add inbox');
      }
    );
  };

  const initialize = (
    originalUrl: string,
    scopes: ConsentScopes,
    provider: 'GMAIL' | 'OUTLOOK',
    reconnectLinkId?: string
  ) =>
    provider === 'OUTLOOK'
      ? initOutlookLink.mutateAsync({
          originalUrl,
          calendar: scopes !== 'gmail',
          reconnectLinkId,
        })
      : initGmailLink.mutateAsync({ originalUrl, scopes, reconnectLinkId });

  const startNativeFlow = async (
    scopes: ConsentScopes,
    provider: 'GMAIL' | 'OUTLOOK',
    addition: InboxAddition | undefined,
    reconnectLinkId?: string,
    emailAddress?: string
  ) => {
    const session = createNativeAuthSession('inbox-link-callback');
    const result = await initialize(
      session.callbackUrl,
      scopes,
      provider,
      reconnectLinkId
    );
    if (result.isErr()) {
      if (isPaymentRequired(result.error)) {
        showPaywall(PaywallKey.MULTI_INBOX);
        return;
      }
      const pending = findTooManyPendingLinks(result.error);
      if (pending) {
        announceTooManyPendingLinks(pending.retryAt);
        return;
      }
      toast.failure('Failed to start inbox connection');
      return;
    }

    const auth = await session.authenticate(
      inboxAuthorizationUrl(result.value.authorization_url, emailAddress)
    );
    if (!auth.success) {
      if (auth.error === 'User canceled login') announceConsentCancelled();
      else toast.failure('Failed to add inbox');
      return;
    }

    // The sheet hands back the callback's `token`: what proves this device
    // consented.
    await completeNativeLink(result.value.link_id, auth.token, false, addition);
  };

  // Reconnects, account hints, and calendar consent may target an existing
  // inbox on purpose, so only a plain add compares against connected ones.
  const plainAddition = async (
    provider: 'GMAIL' | 'OUTLOOK',
    scopes: ConsentScopes,
    options: AddInboxOptions | undefined
  ): Promise<InboxAddition | undefined> => {
    if (scopes !== 'gmail' || options?.reconnectLinkId || options?.emailAddress)
      return undefined;
    // Without the current list, an existing inbox would read as a new one.
    const links = queryReadyGate(query)
      ? query.data.links
      : (await query.refetch()).data?.links;
    if (!links) return undefined;
    return {
      provider,
      connectedInboxes: links.map((link) => ({
        id: link.id,
        emailAddress: link.email_address,
      })),
    };
  };

  const reconnectingImap = new Set<string>();
  const connectImap = async (
    viewer: QueryAccount | undefined,
    options?: AddInboxOptions,
    chooser?: DialogHandle
  ): Promise<void> => {
    const linkId = options?.reconnectLinkId;
    if (linkId && reconnectingImap.has(linkId)) {
      chooser?.close();
      return;
    }
    if (linkId) reconnectingImap.add(linkId);
    try {
      const [{ openImapConnection }, { profileSenderName }] = await Promise.all(
        [import('./ImapConnectDialog'), import('./sender-name')]
      );
      if (!isCurrentQueryAccount(viewer) || (chooser && !chooser.isOpen()))
        return;
      // Keep the chooser's scrim until the lazy form is ready, then change both
      // entries in one commit so the background never becomes undimmed.
      const connection = batch(() => {
        const pending = openImapConnection(
          owner,
          options?.emailAddress,
          linkId,
          viewer ? profileSenderName(viewer.userId) : undefined,
          options?.autoDiscover
        );
        chooser?.close();
        return pending;
      });
      const result = await connection;
      if (!isCurrentQueryAccount(viewer) || !result) return;
      await match(result)
        .with({ type: 'payment_required' }, () => {
          showPaywall(PaywallKey.MULTI_INBOX);
        })
        .with({ type: 'connected' }, async () => {
          invalidateEmailLinks();
          await invalidateUserInfo();
          toast.success(
            t(linkId ? 'imap.inboxReconnected' : 'imap.inboxConnected')
          );
        })
        .with({ type: 'oauth' }, ({ provider, emailAddress }) =>
          connectInbox(
            { provider, emailAddress: options?.emailAddress },
            emailAddress
          )
        )
        .exhaustive();
    } finally {
      if (linkId) reconnectingImap.delete(linkId);
      chooser?.close();
    }
  };

  const connectInbox = async (
    options?: AddInboxOptions,
    setupLoginHint?: string
  ): Promise<void> => {
    const viewer = currentQueryAccount();
    const scopes = options?.scopes ?? 'gmail';
    let connectingImap: Promise<void> | undefined;
    const provider =
      options?.provider ??
      (await selectEmailProvider(
        owner,
        scopes === 'gmail',
        (provider, chooser) => {
          if (provider === 'IMAP') {
            connectingImap = connectImap(viewer, options, chooser);
          } else {
            chooser.close();
          }
        },
        options?.purpose
      ));
    if (!provider) return;
    if (provider === 'IMAP')
      return connectingImap ?? connectImap(viewer, options);
    const addition = await plainAddition(provider, scopes, options);
    // The form can suggest a sign-in address without targeting an existing inbox.
    const loginHint = setupLoginHint ?? options?.emailAddress;
    if (isNativeMobilePlatform()) {
      await startNativeFlow(
        scopes,
        provider,
        addition,
        options?.reconnectLinkId,
        loginHint
      );
      return;
    }

    const desktop = isPlatform('desktop');
    const callbackUrl = desktop
      ? new URL(DESKTOP_INBOX_LINK_RETURN_PATH, getWebOrigin()).href
      : `${window.location.origin}${ROUTER_BASE_CONCAT}inbox-link-callback`;
    const result = await initialize(
      callbackUrl,
      scopes,
      provider,
      options?.reconnectLinkId
    );
    if (result.isOk()) {
      // Web consent unloads the app; the desktop deep link replaces its route.
      // Preserve the layout so either callback can put it back.
      rememberInboxLinkReturn(result.value.link_id, {
        url: `${toBaseRelative(window.location.pathname)}${window.location.search}${window.location.hash}`,
        scopes,
        addition,
      });
      const authorizationUrl = inboxAuthorizationUrl(
        result.value.authorization_url,
        loginHint
      );
      if (desktop) {
        await Telemetry.span('email.link.open_browser', async (span) => {
          span.setAttr('email.link.id', result.value.link_id);
          const opened = await openDesktopAuthSession(authorizationUrl);
          if (!opened.success) {
            span.error('Unable to open account connection browser');
            toast.failure(
              'Failed to open the browser to connect your account. Please try again.'
            );
          }
        });
        return;
      }
      window.location.href = authorizationUrl;
      return;
    }
    if (isPaymentRequired(result.error)) {
      showPaywall(PaywallKey.MULTI_INBOX);
      return;
    }
    const pending = findTooManyPendingLinks(result.error);
    if (pending) {
      announceTooManyPendingLinks(pending.retryAt);
      return;
    }
    toast.failure('Failed to start inbox connection');
  };
  return (options?: AddInboxOptions) => connectInbox(options);
}

/**
 * Hooks for interacting with email links.
 */
export function useEmailLinks() {
  const invalidations = async () => {
    invalidateEmailLinks();
    await updateUserAuth();
    await invalidateUserInfo();
  };

  const query = useEmailLinksQuery();

  return {
    query: query,
    isConnected: () => hasEmailLinks(query),
    initEmailLink: (args?: InitEmailLinkArgs) =>
      initEmailLink(args).map(async (linkId) => {
        startEmailPolling();
        await invalidations();
        return linkId;
      }),
    disconnect: () => disconnectEmail().andTee(invalidations),
    resyncInbox: (linkId: string) =>
      resyncInbox(linkId).andTee(() => invalidateEmailLinks()),
    invalidate: () => invalidateEmailLinks(),
    refetchInterval: emailRefetchInterval,
  };
}
