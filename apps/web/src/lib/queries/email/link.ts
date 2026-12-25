import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { fetchEmailConnectionProviders } from '@queries/auth/outlook-link';
import { invalidateUserInfo } from '@queries/auth/user-info';
import { invalidateCalendarViews } from '@queries/calendar/sync';
import { queryClient } from '@queries/client';
import { revalidateMailFolderLists } from '@queries/soup/graphql/mail-list-revalidation';
import { invalidateAllSoup } from '@queries/soup/normalized-cache';
import { emailClient } from '@service-email/client';
import type { ListLinksResponse } from '@service-email/generated/schemas';
import { SyncStatus } from '@service-email/generated/schemas/syncStatus';
import { type Query, useMutation, useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import {
  assertQueryAccount,
  currentQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
  type QueryAccount,
} from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { queryReadyGate } from '../gate';
import { type MutationCallbacks, withCallbacks } from '../utils';
import { emailKeys } from './keys';
import {
  beginInboxRemoval,
  finishedRemovals,
  rememberInboxRemoval,
  rollbackInboxRemoval,
  usableLinks,
  withInboxRemovals,
  withInboxRemoved,
} from './link-removal';
import { refreshMailAccounts } from './mail-accounts';

const LINK_STALE_TIME = 5 * 60 * 1000;
const LINK_RECOVERY_INTERVAL = 30 * 1000;

const HEALTH_PROBE_STALE_TIME = 15 * 60 * 1000;

const queryEnabled = () => true;

/**
 * Asks the server to probe each linked inbox's grant against Google and record its
 * health, so a grant that died while the user was away surfaces soon after they return
 * rather than waiting on the daily refresh. Runs on mount and on window focus, throttled
 * to once per stale-time window (the server also throttles per inbox). Fire-and-forget:
 * the refreshed `needs_reauth` is read by `useEmailLinksQuery`, which drives the reconnect
 * prompt — nothing renders from this query.
 */
function inboxHealthQueryOptions(account: QueryAccount | undefined) {
  return {
    queryKey: emailKeys.linksHealthProbe(account?.userId).queryKey,
    queryFn: async () => {
      assertQueryAccount(account);
      await emailClient.healthCheckLinks();
      assertQueryAccount(account);
      return null;
    },
    enabled: !!account,
    staleTime: HEALTH_PROBE_STALE_TIME,
    refetchOnWindowFocus: true,
    retry: false,
  };
}
export function useInboxHealthProbeQuery() {
  const account = useQueryAccount();
  return useQuery(() => inboxHealthQueryOptions(account()));
}

function copyLinksForReconcile(links: ListLinksResponse): ListLinksResponse {
  return structuredClone(links);
}

function copyUsableLinksForReconcile(
  links: ListLinksResponse
): ListLinksResponse {
  const copy = copyLinksForReconcile(links);
  copy.links = usableLinks(copy.links);
  return copy;
}

/**
 * Announces successful removals initiated in this tab once deletion finishes.
 * Other tabs and devices only refresh their lists.
 */
function announceFinishedRemovals(
  account: QueryAccount,
  next: ListLinksResponse
): void {
  for (const link of finishedRemovals(queryClient, account, next)) {
    toast.success(t('emailAccounts.removed', { address: link.email_address }));
  }
}

export function emailLinksQueryOptions(
  account: QueryAccount | undefined,
  enabled: boolean
) {
  const queryKey = emailKeys.links(account?.userId).queryKey;
  return {
    queryKey,
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      assertQueryAccount(account);
      signal.throwIfAborted();
      const links = await throwOnErr(() => emailClient.getLinks());
      signal.throwIfAborted();
      assertQueryAccount(account);
      announceFinishedRemovals(account, links);
      const listed = new Set(links.links.map((link) => link.id));
      const removalFinished = queryClient
        .getQueryData<ListLinksResponse>(queryKey)
        ?.links.some(
          (link) =>
            link.removing &&
            link.macro_id === account.userId &&
            !listed.has(link.id)
        );
      // A recovery read also settles Mail's separate account list. Refresh
      // only on completion, not on every interval while deletion continues.
      if (removalFinished)
        fireAndForget(
          refreshSenderCatalog({ afterPending: true }),
          'email-link-removal-complete'
        );
      return withInboxRemovals(queryClient, account, links);
    },
    enabled: !!account && enabled,
    staleTime: LINK_STALE_TIME,
    refetchOnWindowFocus: 'always' as const,
    // Outlook and IMAP imports have no progress events. Recover a missed
    // completion even when the tab stays focused for the whole import.
    // Use the raw list: most observers select out removing inboxes.
    refetchInterval: (query: Query<ListLinksResponse>) =>
      account &&
      isCurrentQueryAccount(account) &&
      query.state.data?.links.some(
        (link) =>
          link.macro_id === account.userId &&
          (link.removing ||
            ((link.provider === 'OUTLOOK' || link.provider === 'IMAP') &&
              link.sync_status === SyncStatus.SYNCING))
      )
        ? LINK_RECOVERY_INTERVAL
        : false,
  };
}
/**
 * The viewer's inboxes. An inbox being removed is left out, so nothing can
 * send from it, pick it or open it while its data is deleted; Email settings
 * passes `includeRemoving` to show it with its removal state.
 */
export function useEmailLinksQuery(
  enabled: Accessor<boolean> = queryEnabled,
  options: { includeRemoving?: boolean } = {}
) {
  const account = useQueryAccount();
  return useQuery(() => ({
    ...emailLinksQueryOptions(account(), enabled()),
    // Startup recovery and focus refreshes must preserve the open inbox editor.
    // Reconciling mutates the observed data in place, and an observer keeps
    // that data across an account switch, so it works on a private copy and
    // never on another account's cached entry. Other readers of these options
    // do not reconcile.
    select: options.includeRemoving
      ? copyLinksForReconcile
      : copyUsableLinksForReconcile,
    reconcile: 'id' as const,
  }));
}

export function inboxSuggestionQueryOptions(
  viewer: QueryAccount | undefined,
  enabled: boolean
) {
  return {
    queryKey: emailKeys.inboxSuggestion(viewer?.userId, viewer?.session)
      .queryKey,
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      assertQueryAccount(viewer);
      const suggestion = await throwOnErr(() =>
        emailClient.imapSuggestion(signal)
      );
      assertQueryAccount(viewer);
      // An MX hint identifies hosting, not permission to enroll with OAuth.
      // Use the same capability policy as the generic provider chooser.
      if (suggestion.offer === 'gmail' || suggestion.offer === 'outlook') {
        const providers = await fetchEmailConnectionProviders();
        assertQueryAccount(viewer);
        const available =
          suggestion.offer === 'gmail'
            ? providers.gmail !== false
            : providers.outlook;
        if (!available) return { ...suggestion, offer: 'none' as const };
      }
      return suggestion;
    },
    enabled: !!viewer && enabled,
    staleTime: LINK_STALE_TIME,
  };
}

/** Offer the signed-in address only after the caller has established that it needs an inbox. */
export function useInboxSuggestion(enabled: Accessor<boolean>) {
  const account = useQueryAccount();
  return useQuery(() => inboxSuggestionQueryOptions(account(), enabled()));
}

/**
 * The link id of the user's primary inbox — their own `is_primary` link.
 * Delegated inboxes are primary for their own account, hence the macro_id
 * guard. `undefined` until links load or if none match.
 */
export function findPrimaryEmailLinkId(
  links: readonly { id: string; is_primary: boolean; macro_id: string }[],
  userId: string | undefined
): string | undefined {
  if (!userId) return undefined;
  return links.find((link) => link.is_primary && link.macro_id === userId)?.id;
}

export function usePrimaryEmailLinkId() {
  const linksQuery = useEmailLinksQuery();
  const userId = useUserId();
  return createMemo(() => {
    // Offline GraphQL mail can render before this REST lookup completes.
    // Reading its pending resource would suspend the surrounding email view.
    if (!queryReadyGate(linksQuery)) return undefined;
    return findPrimaryEmailLinkId(linksQuery.data.links ?? [], userId());
  });
}

async function fetchMessageLinkId(messageId: string) {
  const message = await throwOnErr(() =>
    emailClient.getMessage({ message_id: messageId })
  );
  return message.link_id;
}

function messageInboxQueryOptions(messageId: string | undefined) {
  return {
    queryKey: emailKeys.messageInbox(messageId).queryKey,
    queryFn: () => (messageId ? fetchMessageLinkId(messageId) : null),
    enabled: messageId !== undefined,
    staleTime: LINK_STALE_TIME,
    retry: false,
  };
}

/**
 * The inbox a message belongs to. For a surface that holds a message id but
 * not the account that received it — an AI-drafted reply, whose tool
 * arguments name the message it answers — this is how it can show the sender
 * the reply will actually go out as. Exposes loading, failure and retry so
 * composers can require a known sender before sending.
 */
export function useMessageInboxQuery(messageId: Accessor<string | undefined>) {
  return useQuery(() => messageInboxQueryOptions(messageId()));
}

/** The `X-Email-Link-Id` value for a target inbox; see useNonPrimaryEmailLinkIdHeader. */
export function nonPrimaryEmailLinkIdHeader(
  linkId: string | undefined | null,
  primaryLinkId: string | undefined
): string | undefined {
  return !linkId || linkId === primaryLinkId ? undefined : linkId;
}

/**
 * The HTML signature configured for a given inbox, read straight from the links
 * query (`GET /email/links` → `link.settings.signature`) — no extra request.
 * `undefined` until links load, when no link matches, or when the inbox has no
 * signature set (the backend's `null` is normalized to `undefined`).
 */
export function useEmailSignature(
  linkId: Accessor<string | undefined>
): Accessor<string | undefined> {
  const linksQuery = useEmailLinksQuery();
  return createMemo(() => {
    const id = linkId();
    if (!id || !queryReadyGate(linksQuery)) return undefined;
    return (
      linksQuery.data.links.find((link) => link.id === id)?.settings
        .signature ?? undefined
    );
  });
}

/**
 * Returns a mapper from a target inbox link id to the `X-Email-Link-Id` value a
 * mutation should send: the link id when it targets a non-primary inbox, or
 * `undefined` for the primary inbox (the backend defaults to primary when the
 * header is absent). Use at mutation call sites to scope writes to the inbox the
 * user is acting in.
 */
export function useNonPrimaryEmailLinkIdHeader() {
  const primaryLinkId = usePrimaryEmailLinkId();
  return (linkId: string | undefined | null) =>
    nonPrimaryEmailLinkIdHeader(linkId, primaryLinkId());
}

async function refreshSenderCatalog(options?: {
  afterPending?: boolean;
}): Promise<void> {
  try {
    await refreshMailAccounts(undefined, options);
  } catch (error) {
    Telemetry.error(error);
  }
}

export function invalidateEmailLinks(account = currentQueryAccount()) {
  if (!isCurrentQueryAccount(account)) return;
  // Connection, reauthorization and link-removal events must refresh the
  // GraphQL catalog consumed by both From and the sidebar, not only legacy reads.
  fireAndForget(refreshSenderCatalog(), 'email-links');
  queryClient.cancelQueries({
    queryKey: emailKeys.links(account.userId).queryKey,
  });
  queryClient.invalidateQueries({
    queryKey: emailKeys.links(account.userId).queryKey,
  });
}

type DisableCalendarCallbacks = MutationCallbacks<void, Error, string>;

/**
 * Turns calendar off for one inbox: the backend deletes its calendar data and
 * drops the calendar scopes from its Google grant. Publish the disabled state
 * only after deletion finishes: offering Enable while deletion holds the
 * inbox's grant lock makes the consent callback wait behind that deletion.
 */
export function useDisableCalendarMutation(
  callbacks?: DisableCalendarCallbacks
) {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (linkId: string, context) => {
      assertQueryAccount(mutationQueryAccount(context));
      await throwOnErr(() => emailClient.disableLinkCalendar({ linkId }));
    },

    ...withCallbacks<void, Error, string>(
      {
        onSuccess: async (_data, linkId, _result, context) => {
          const owner = mutationQueryAccount(context);
          if (!isCurrentQueryAccount(owner)) return;
          const key = emailKeys.links(owner.userId).queryKey;
          await queryClient.cancelQueries({ queryKey: key });
          if (!isCurrentQueryAccount(owner)) return;
          queryClient.setQueryData<ListLinksResponse>(
            key,
            (old) =>
              old && {
                ...old,
                links: old.links.map((link) =>
                  link.id === linkId
                    ? {
                        ...link,
                        calendar_disabled: true,
                        needs_calendar_permission: true,
                        has_calendar_data: false,
                      }
                    : link
                ),
              }
          );

          invalidateEmailLinks(owner);
          invalidateCalendarViews();
        },
      },
      callbacks
    ),
  }));
}

type RemoveInboxContext = {
  removal: ReturnType<typeof beginInboxRemoval> | undefined;
};
type RemoveInboxCallbacks = MutationCallbacks<
  void,
  Error,
  string,
  RemoveInboxContext
>;

/**
 * Removes a linked inbox. The viewer's own inbox is deleted in the background,
 * which can take minutes or hours, so its row is marked as removing, as the
 * server will report it until it is gone; an inbox shared with the viewer goes
 * at once. Rolls the cache back on failure and reconciles with the server
 * after either outcome.
 */
export function useRemoveInboxMutation(callbacks?: RemoveInboxCallbacks) {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (linkId: string, context) => {
      assertQueryAccount(mutationQueryAccount(context));
      await Telemetry.span('email.link.remove', async (span) => {
        span.setAttr('email.link.id', linkId);
        await span.run(() =>
          throwOnErr(() => emailClient.deleteLink({ linkId }))
        );
      });
    },

    ...withCallbacks<void, Error, string, RemoveInboxContext>(
      {
        onMutate: async (linkId, context) => {
          const owner = mutationQueryAccount(context);
          assertQueryAccount(owner);
          const key = emailKeys.links(owner.userId).queryKey;
          await queryClient.cancelQueries({ queryKey: key });
          assertQueryAccount(owner);
          const link = queryClient
            .getQueryData<ListLinksResponse>(key)
            ?.links.find((entry) => entry.id === linkId);
          const removal = link
            ? beginInboxRemoval(queryClient, owner, link)
            : undefined;
          queryClient.setQueryData<ListLinksResponse>(key, (old) =>
            old
              ? {
                  ...old,
                  links: withInboxRemoved(old.links, linkId, owner.userId),
                }
              : undefined
          );

          return { removal };
        },

        onSuccess: async (_data, _linkId, result, context) => {
          const owner = mutationQueryAccount(context);
          if (!isCurrentQueryAccount(owner)) return;
          const removed = result?.removal?.link;
          if (removed) {
            if (removed.macro_id === owner.userId) {
              rememberInboxRemoval(queryClient, owner, removed);
            } else {
              toast.success('Inbox removed');
            }
          }
          // The server now reports an owned inbox as removing until its
          // teardown finishes, and a delegated one as gone. Reading it again
          // also moves the GraphQL account catalog (Mail's account list and
          // From) to that state.
          invalidateEmailLinks(owner);
          // Cancel any in-flight optimistic score fetch started during onMutate
          // before invalidating, so a pre-commit response cannot populate the
          // post-removal inbox scope key (FE-49).
          const scoresKey = emailKeys.recipientScores(owner.userId).queryKey;
          await queryClient.cancelQueries({ queryKey: scoresKey });
          if (!isCurrentQueryAccount(owner)) return;
          fireAndForget(
            queryClient.invalidateQueries({ queryKey: scoresKey }),
            'email-recipient-scores'
          );
          // Clears a delegated inbox's threads immediately (its removal is a
          // synchronous edge drop). An owned inbox is torn down asynchronously,
          // so its threads are dropped when the `refresh_email` `link_removed`
          // event arrives after teardown — refetching now would race that.
          invalidateAllSoup();
          // The same holds for the Spam and Trash server pages: read them now only
          // for an inbox that is not known to be the viewer's own.
          if (removed?.macro_id !== owner.userId) {
            fireAndForget(revalidateMailFolderLists(), 'email-link-remove');
          }
          await invalidateUserInfo();
        },

        onError: (_error, _linkId, result, context) => {
          result?.removal?.finish();
          const owner = mutationQueryAccount(context);
          const removed = result?.removal?.link;
          if (removed && isCurrentQueryAccount(owner)) {
            queryClient.setQueryData<ListLinksResponse>(
              emailKeys.links(owner.userId).queryKey,
              (current) =>
                current &&
                rollbackInboxRemoval(queryClient, owner, current, removed)
            );
            // Another tab may have disconnected this inbox since the snapshot.
            invalidateEmailLinks(owner);
          }
        },
        onSettled: (_data, _error, _linkId, result) => {
          result?.removal?.finish();
        },
      },
      callbacks
    ),
  }));
}
