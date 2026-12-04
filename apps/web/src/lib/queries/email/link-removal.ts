import type {
  Link as EmailLink,
  ListLinksResponse,
} from '@service-email/generated/schemas';

// A server that predates `removing` omits it, which reads as not removing.
export function usableLinks(links: readonly EmailLink[]): EmailLink[] {
  return links.filter((link) => !link.removing);
}

/**
 * The inboxes `previous` listed as removing that `next` no longer lists:
 * their background deletion finished.
 */
export function finishedRemovals(
  previous: ListLinksResponse | undefined,
  next: ListLinksResponse
): EmailLink[] {
  const listed = new Set(next.links.map((link) => link.id));
  return (previous?.links ?? []).filter(
    (link) => link.removing && !listed.has(link.id)
  );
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
