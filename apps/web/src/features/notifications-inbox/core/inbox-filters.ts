import { match } from 'ts-pattern';
import type { InboxRow, InboxRowType } from './inbox-row';

/** Every row type this build knows. */
export const ALL_INBOX_ROW_TYPES: readonly InboxRowType[] = [
  'agent',
  'email',
  'channel_mention',
  'channel_messages',
  'channel_thread',
  'discussion_mention',
  'discussion_messages',
  'discussion_thread',
  'task',
  'pull_request',
  'calendar_event',
  'calendar_join_request',
  'access_requested',
  'access_granted',
  'access_removed',
  'email_sharing_changed',
  'team_member_joined',
  'account_manager_notice',
];

/** The kinds of notification a reader filters by. */
export type InboxCategory =
  | 'agents'
  | 'mentions'
  | 'replies'
  | 'messages'
  | 'comments'
  | 'email'
  | 'tasks'
  | 'pull_requests'
  | 'calendar'
  | 'access'
  | 'team';

/** Categories in menu order. */
export const INBOX_CATEGORIES: readonly InboxCategory[] = [
  'mentions',
  'replies',
  'messages',
  'comments',
  'email',
  'tasks',
  'pull_requests',
  'calendar',
  'access',
  'agents',
  'team',
];

/** The category a row type is filtered under. */
export const rowCategory = (type: InboxRowType): InboxCategory =>
  match(type)
    .with('agent', () => 'agents' as const)
    .with('channel_mention', 'discussion_mention', () => 'mentions' as const)
    .with('channel_thread', 'discussion_thread', () => 'replies' as const)
    .with('channel_messages', () => 'messages' as const)
    .with('discussion_messages', () => 'comments' as const)
    .with('email', 'email_sharing_changed', () => 'email' as const)
    .with('team_member_joined', () => 'team' as const)
    .with('task', () => 'tasks' as const)
    .with('pull_request', () => 'pull_requests' as const)
    .with('calendar_event', 'calendar_join_request', () => 'calendar' as const)
    // An agent getting access to the viewer's account is access news.
    .with(
      'access_requested',
      'access_granted',
      'access_removed',
      'account_manager_notice',
      () => 'access' as const
    )
    .exhaustive();

/** Which rows a reader wants: by read state, and the categories they select. */
export type InboxStatus = 'all' | 'unread';

export type InboxFilters = {
  status: InboxStatus;
  /** All includes future kinds; an empty list explicitly shows nothing. */
  categories: 'all' | readonly InboxCategory[];
};

export const DEFAULT_INBOX_FILTERS: InboxFilters = {
  status: 'all',
  categories: 'all',
};

/** Read all kinds or the explicit selection, including an empty selection. */
export function rowTypesFor(filters: InboxFilters): InboxRowType[] {
  return ALL_INBOX_ROW_TYPES.filter(
    (type) =>
      filters.categories === 'all' ||
      filters.categories.includes(rowCategory(type))
  );
}

/**
 * Which rows a clear takes: those of these types, only unread ones when
 * `unreadOnly`, and only those whose newest notification arrived at or after
 * `since` (epoch milliseconds) when it is set.
 */
export type InboxClear = {
  rowTypes: readonly InboxRowType[];
  unreadOnly: boolean;
  since?: number;
};

/** What a reader asked to clear: today, everything, or one kind. */
export type InboxClearChoice =
  | { kind: 'today' }
  | { kind: 'all' }
  | { kind: 'category'; category: InboxCategory };

/**
 * The clear a choice makes under the reader's filters: only included kinds,
 * only unread rows under Unread, and today from local
 * midnight, as the list's today sections are.
 */
export function clearFor(
  choice: InboxClearChoice,
  filters: InboxFilters,
  now: Date
): InboxClear {
  const shown = rowTypesFor(filters);
  const unreadOnly = filters.status === 'unread';
  return match(choice)
    .returnType<InboxClear>()
    .with({ kind: 'today' }, () => ({
      rowTypes: shown,
      unreadOnly,
      since: new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate()
      ).getTime(),
    }))
    .with({ kind: 'all' }, () => ({ rowTypes: shown, unreadOnly }))
    .with({ kind: 'category' }, ({ category }) => ({
      rowTypes: shown.filter((type) => rowCategory(type) === category),
      unreadOnly,
    }))
    .exhaustive();
}

/** What a clear reads of a row. */
export type ClearableRow = Pick<
  InboxRow<unknown>,
  'type' | 'alsoListedAs' | 'unseen' | 'latestAt'
>;

/**
 * Whether a clear takes a row: one of its kinds, its own or another it is
 * listed under, is cleared, as the server decides.
 */
export function clearIncludes(clear: InboxClear, row: ClearableRow): boolean {
  const kinds =
    row.type === 'other' ? row.alsoListedAs : [row.type, ...row.alsoListedAs];
  return (
    kinds.some((kind) => clear.rowTypes.includes(kind)) &&
    (!clear.unreadOnly || row.unseen) &&
    (clear.since === undefined || row.latestAt >= clear.since)
  );
}

/**
 * How many kinds are excluded, for the filter trigger's badge.
 * The All and Unread toggle shows its own state.
 */
export function activeFilterCount(filters: InboxFilters): number {
  return filters.categories === 'all'
    ? 0
    : INBOX_CATEGORIES.length - filters.categories.length;
}

const isStatus = (value: unknown): value is InboxStatus =>
  value === 'all' || value === 'unread';

/** Read saved filters, keeping only what this build understands. */
export function parseInboxFilters(raw: string | null): InboxFilters {
  if (!raw) return DEFAULT_INBOX_FILTERS;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return DEFAULT_INBOX_FILTERS;
  }
  if (typeof value !== 'object' || value === null) return DEFAULT_INBOX_FILTERS;
  const status = 'status' in value ? value.status : undefined;
  const categories = 'categories' in value ? value.categories : undefined;
  if (categories === 'all' || Array.isArray(categories)) {
    return {
      status: isStatus(status) ? status : 'all',
      categories:
        categories === 'all'
          ? 'all'
          : INBOX_CATEGORIES.filter((category) =>
              categories.includes(category)
            ),
    };
  }

  // Older selectedCategories used an empty array to mean all. Keep that
  // meaning only at the storage boundary so None survives the next visit.
  const selected =
    'selectedCategories' in value ? value.selectedCategories : undefined;
  let migrated: InboxFilters['categories'] = 'all';
  if (Array.isArray(selected)) {
    const known = INBOX_CATEGORIES.filter((category) =>
      selected.includes(category)
    );
    if (known.length > 0) migrated = known;
  } else {
    const hidden =
      'hiddenCategories' in value ? value.hiddenCategories : undefined;
    const known = Array.isArray(hidden)
      ? INBOX_CATEGORIES.filter((category) => hidden.includes(category))
      : [];
    if (known.length > 0 && known.length < INBOX_CATEGORIES.length)
      migrated = INBOX_CATEGORIES.filter(
        (category) => !known.includes(category)
      );
  }
  return {
    status: isStatus(status) ? status : 'all',
    categories: migrated,
  };
}
