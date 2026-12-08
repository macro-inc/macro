import type {
  Link as EmailLink,
  ListLinksResponse,
} from '@service-email/generated/schemas';
import type { QueryClient } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import type { QueryAccount } from '../auth/account-scope';

// A server that predates `removing` omits it, which reads as not removing.
export function usableLinks(links: readonly EmailLink[]): EmailLink[] {
  return links.filter((link) => !link.removing);
}

// The query client owns this tab's successful removals. Nothing is persisted or
// broadcast: observing another tab's removal never opts this tab into its toast.
const pendingRemovals = new WeakMap<
  QueryClient,
  Map<string, { account: QueryAccount; link: EmailLink; announced: boolean }>
>();
const [removalVersion, setRemovalVersion] = createSignal(0);
const inFlightRemovals = new WeakMap<
  QueryClient,
  Set<{ account: QueryAccount; link: EmailLink }>
>();

/** Keep concurrent disconnects optimistic until each request settles. */
export function beginInboxRemoval(
  client: QueryClient,
  account: QueryAccount,
  link: EmailLink
): { link: EmailLink; finish: () => void } {
  let inFlight = inFlightRemovals.get(client);
  if (!inFlight) {
    inFlight = new Set();
    inFlightRemovals.set(client, inFlight);
  }
  // A repeated request must roll back to the original link, never to another
  // request's optimistic `removing` snapshot.
  const original = [...inFlight].find(
    (removal) =>
      removal.link.id === link.id &&
      removal.account.userId === account.userId &&
      removal.account.session === account.session
  )?.link;
  const removal = { account, link: original ?? link };
  inFlight.add(removal);
  return {
    link: removal.link,
    finish: () => {
      inFlight.delete(removal);
    },
  };
}

export function confirmedInboxRemovalIds(
  client: QueryClient,
  account: QueryAccount | undefined
): ReadonlySet<string> {
  removalVersion();
  return new Set(
    [...(pendingRemovals.get(client)?.entries() ?? [])]
      .filter(
        ([, removal]) =>
          removal.account.userId === account?.userId &&
          removal.account.session === account?.session
      )
      .map(([id]) => id)
  );
}

/** Preserve pending disconnects across refetches and confirmations on older servers. */
export function withInboxRemovals(
  client: QueryClient,
  account: QueryAccount,
  response: ListLinksResponse
): ListLinksResponse {
  const removing = new Set(confirmedInboxRemovalIds(client, account));
  for (const removal of inFlightRemovals.get(client) ?? []) {
    if (
      removal.account.userId === account.userId &&
      removal.account.session === account.session
    )
      removing.add(removal.link.id);
  }
  return {
    ...response,
    links: response.links.flatMap((link) => {
      if (!removing.has(link.id)) return [link];
      return link.macro_id === account.userId
        ? [{ ...link, removing: true }]
        : [];
    }),
  };
}

/** Restore only this failed request, preserving other removals and fresh rows. */
export function rollbackInboxRemoval(
  client: QueryClient,
  account: QueryAccount,
  current: ListLinksResponse,
  link: EmailLink
): ListLinksResponse {
  const links = current.links.some((entry) => entry.id === link.id)
    ? current.links.map((entry) => (entry.id === link.id ? link : entry))
    : [...current.links, link];
  return withInboxRemovals(client, account, { ...current, links });
}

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
  pending.set(link.id, { account, link, announced: false });
  setRemovalVersion((version) => version + 1);
}

export function forgetInboxRemovals(client: QueryClient): void {
  inFlightRemovals.delete(client);
  if (pendingRemovals.delete(client))
    setRemovalVersion((version) => version + 1);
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
      setRemovalVersion((version) => version + 1);
    } else if (!listed.has(id) && !removal.announced) {
      // Keep the mark for this session: an older cached catalog must not offer
      // the inbox again after the authoritative list confirms it is gone.
      removal.announced = true;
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
