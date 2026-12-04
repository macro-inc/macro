import {
  buildFlatSoupRows,
  createSoupRowStore,
  createTagFacetContext,
  tagFacetReady,
  testFacets,
} from '@app/features/soup';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import type { DateValue } from '@core/util/date';
import {
  type EmailEntity,
  type EntityData,
  isEmailEntity,
  type WithNotification,
} from '@entity';
import { useEmailFocusQuery } from '@queries/email/focus';
import { createEmailRestoreInboxProjection } from '@queries/email/trash-visibility';
import { createGraphqlSoupDoneProjection } from '@queries/soup/graphql/done-projection';
import { usePendingGraphqlSoupDone } from '@queries/soup/graphql/optimistic-done';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import type { EmailFocusSort } from '../constants';
import { EMAIL_FACETS, type EmailFacetContext } from '../filters/email-facets';
import { useEmailTabAvailability } from '../tab-availability';
import { buildFocusDateRows } from './email-results';
import type {
  EmailDataSource,
  EmailDataSourceInput,
  EmailDataSourceItem,
  UseEmailDataSourceOptions,
} from './use-email-query';

const timestamp = (value: DateValue | null | undefined) =>
  value instanceof Date ? value.getTime() : Date.parse(value ?? '') || 0;

// The latest message in either direction, as `mapEmailFocus` dates each row.
const recency = (email: EmailEntity) =>
  timestamp(email.sortTs ?? email.updatedAt ?? email.createdAt);

const byRecency = (left: EmailEntity, right: EmailEntity) =>
  recency(right) - recency(left);

const byImportance = (left: EmailEntity, right: EmailEntity) =>
  (right.focus?.importance ?? 0) - (left.focus?.importance ?? 0) ||
  byRecency(left, right);

/**
 * Applies the view's inbox scope and filters to the Focus list, then orders
 * it. The server already sends it newest first, but sorting here keeps rows
 * under their day headers, which go by each row's own date. Done threads
 * leave at once, as on Signal: the server drops archived threads only on the
 * next read. Focus has no Read status or Done filters, and a search lists
 * what the search service finds instead.
 */
export function selectFocusEmails(
  emails: readonly EmailEntity[],
  input: EmailDataSourceInput,
  facetContext: EmailFacetContext
): EmailEntity[] {
  const inboxes =
    input.inboxIds === undefined ? undefined : new Set(input.inboxIds);
  const selected = emails.filter(
    (email) =>
      email.done !== true &&
      (inboxes === undefined ||
        (email.linkId !== undefined && inboxes.has(email.linkId))) &&
      testFacets(
        { ...input.facets, read: [], done: [] },
        EMAIL_FACETS,
        email,
        facetContext
      )
  );
  return (
    match(input.focusSort)
      .with('importance', () => selected.sort(byImportance))
      .with('recent', () => selected.sort(byRecency))
      // An order this build doesn't know reads as the default, most recent.
      .exhaustive(() => selected.sort(byRecency))
  );
}

/** Day headers only mean something on a chronological list. */
export function buildFocusRows(
  emails: WithNotification<EntityData>[],
  focusSort: EmailFocusSort,
  now = new Date()
): EmailDataSourceItem[] {
  return focusSort === 'recent'
    ? buildFocusDateRows(emails, now)
    : buildFlatSoupRows(emails);
}

/**
 * The Focus tab: inbox threads the email focus worker found worth the owner's
 * attention. The whole list arrives in one read, so filtering and the chosen
 * order are applied here. Its thread ids also hold an `in:focus` search.
 */
export function useFocusEmailSource(
  state: EmailDataSourceInput,
  options: UseEmailDataSourceOptions
): EmailDataSource & {
  /** The threads Focus lists, undefined until its list has loaded. */
  threadIds: Accessor<readonly string[] | undefined>;
} {
  const notificationSource = useGlobalNotificationSource();
  const tabAvailability = useEmailTabAvailability();
  const analytics = useAnalytics();
  // Never read Focus while its flags are off or still loading.
  const focus = useEmailFocusQuery(
    () =>
      (state.tab === 'focus' || state.searchScope === 'focus') &&
      tabAvailability('focus') === 'on',
    (threads) => {
      if (state.tab === 'focus')
        analytics.track('email_focus_tab_opened', { threads });
    }
  );
  const pendingDone = usePendingGraphqlSoupDone();
  const projectDone = createGraphqlSoupDoneProjection();
  const keepRestoredInInbox = createEmailRestoreInboxProjection();
  const facetContext = createMemo(
    (): EmailFacetContext => createTagFacetContext(options.tagSets())
  );
  const ready = () => tagFacetReady(state.facets, options.tagSetsReady());

  // Done and Undo show at once, with or without the normalized cache: Soup's
  // pending done intents are projected onto the server's list.
  const emails = createMemo((): EmailEntity[] => {
    const data = focus.data
      ? { entities: focus.data, groups: undefined }
      : undefined;
    const projected = projectDone(
      'email:focus',
      data,
      pendingDone(),
      true,
      new Set()
    );
    return (
      projected?.entities.filter(isEmailEntity).map(keepRestoredInInbox) ?? []
    );
  });

  const built = createMemo((): EmailDataSourceItem[] => {
    if (!ready()) return [];
    return buildFocusRows(
      selectFocusEmails(emails(), state, facetContext()).map((email) =>
        withEntityNotifications(email, notificationSource)
      ),
      state.focusSort
    );
  });
  const items = createSoupRowStore(built);

  // Without Focus, or when its first read fails, an `in:focus` search matches
  // nothing rather than waiting on a list that will not come; a failed
  // refresh keeps the threads the last read listed.
  const threadIds = createMemo((): string[] | undefined => {
    if (tabAvailability('focus') === 'off') return [];
    if (!focus.data) return focus.error ? [] : undefined;

    return emails()
      .filter((email) => email.done !== true)
      .map((email) => email.id)
      .sort();
  });

  return {
    threadIds,
    items,
    isLoading: () =>
      tabAvailability('focus') === 'loading' || focus.isLoading || !ready(),
    isFetching: () => focus.isFetching,
    error: () => focus.error ?? undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {
      await focus.refetch({ requestPolicy: 'network-only' });
    },
  };
}
