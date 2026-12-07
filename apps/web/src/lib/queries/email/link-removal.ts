import type {
  Link as EmailLink,
  ListLinksResponse,
} from '@service-email/generated/schemas';
import type { QueryClient } from '@tanstack/solid-query';
import type { QueryAccount } from '../auth/account-scope';

// A server that predates `removing` omits it, which reads as not removing.
export function usableLinks(links: readonly EmailLink[]): EmailLink[] {
  return links.filter((link) => !link.removing);
}

// The query client owns this tab's successful removals. Nothing is persisted or
// broadcast: observing another tab's removal never opts this tab into its toast.
const pendingRemovals = new WeakMap<
  QueryClient,
  Map<string, { account: QueryAccount; link: EmailLink }>
>();

export function rememberInboxRemoval(
  client: QueryClient,
  account: QueryAccount,
  link: EmailLink
): void {
  if (link.macro_id !== account.userId) return;
  let pending = pendingRemovals.get(client);
  if (!pending) {
    pending = new Map();
    pendingRemovals.set(client, pending);
  }
  pending.set(link.id, { account, link });
}

export function forgetInboxRemovals(client: QueryClient): void {
  pendingRemovals.delete(client);
}

/** Consume only this tab's completed removals, once, in the initiating session. */
export function finishedRemovals(
  client: QueryClient,
  account: QueryAccount,
  next: ListLinksResponse
): EmailLink[] {
  const pending = pendingRemovals.get(client);
  if (!pending) return [];
  const listed = new Set(next.links.map((link) => link.id));
  const finished: EmailLink[] = [];
  for (const [id, removal] of pending) {
    if (
      removal.account.userId !== account.userId ||
      removal.account.session !== account.session
    ) {
      pending.delete(id);
    } else if (!listed.has(id)) {
      pending.delete(id);
      finished.push(removal.link);
    }
  }
  return finished;
}

/**
 * The list right after the viewer disconnects `linkId`: their own inbox stays,
 * marked removing until its deletion finishes, and an inbox shared with them
 * leaves at once.
 */
export function withInboxRemoved(
  links: readonly EmailLink[],
  linkId: string,
  viewerId: string
): EmailLink[] {
  return links.flatMap((link) => {
    if (link.id !== linkId) return [link];
    if (link.macro_id !== viewerId) return [];
    return [{ ...link, removing: true }];
  });
}
