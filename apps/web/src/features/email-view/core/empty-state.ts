import type { Link } from '@service-email/generated/schemas/link';
import type { MailboxIssue } from '@service-email/generated/schemas/mailboxIssue';
import { SyncStatus } from '@service-email/generated/schemas/syncStatus';

export type EmptyStateLink = Pick<
  Link,
  'id' | 'is_sync_active' | 'needs_reauth' | 'sync_status' | 'mailbox_issue'
>;

/** An inbox in view whose mailbox needs attention, so the list can't say it is caught up. */
export function blockedInbox<Inbox extends EmptyStateLink>(
  links: readonly Inbox[],
  inView: (linkId: string) => boolean
): { link: Inbox; issue: MailboxIssue } | undefined {
  for (const link of links) {
    const issue = link.mailbox_issue;
    if (
      issue &&
      link.is_sync_active &&
      (!link.needs_reauth || issue === 'credentials_unreadable') &&
      inView(link.id)
    )
      return { link, issue };
  }
}

/** Whether an inbox in view is still on its first sync. */
export function syncingInbox(
  links: readonly EmptyStateLink[],
  inView: (linkId: string) => boolean
): boolean {
  return links.some(
    (link) =>
      link.is_sync_active &&
      !link.needs_reauth &&
      link.sync_status === SyncStatus.SYNCING &&
      inView(link.id)
  );
}

export type EmptyStateKind =
  | 'connect'
  | 'no-inboxes'
  | 'unsearched'
  | 'search'
  | 'filters'
  | 'blocked'
  | 'syncing'
  | 'tab';

/**
 * Which empty state the list shows. What the reader asked for (a search or
 * filters) comes before mailbox health, which comes before the tab's own copy.
 */
export function emptyStateKind(state: {
  emailActive: boolean;
  noInboxesSelected: boolean;
  unsearchedFolder: boolean;
  search: boolean;
  filtersChanged: boolean;
  blocked: boolean;
  syncing: boolean;
}): EmptyStateKind {
  if (!state.emailActive) return 'connect';
  if (state.noInboxesSelected) return 'no-inboxes';
  if (state.unsearchedFolder) return 'unsearched';
  if (state.search) return 'search';
  if (state.filtersChanged) return 'filters';
  if (state.blocked) return 'blocked';
  if (state.syncing) return 'syncing';
  return 'tab';
}
