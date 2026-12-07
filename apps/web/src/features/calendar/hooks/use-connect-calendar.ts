import { useUserId } from '@core/context/user';
import { useAddInboxFlow } from '@core/email-link';
import { useEmailLinksQuery } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { Link as EmailLink } from '@service-email/generated/schemas';
import { toCalendarAccounts } from './use-calendar-accounts';

type StartAddInbox = ReturnType<typeof useAddInboxFlow>;
type ConnectCalendarOptions = NonNullable<Parameters<StartAddInbox>[0]>;

/** The viewer's inbox list as Connect calendar reads it. */
type EmailLinksSource = {
  readonly isPending: boolean;
  readonly data: { links: EmailLink[] } | undefined;
  refetch: () => Promise<{ data?: { links: EmailLink[] } }>;
};

/**
 * What Connect calendar asks for. An inbox the person already connected
 * without working calendar access gets the consent its own Grant access or
 * Reconnect runs, at its provider with its address preselected, rather than a
 * chooser for another account; the primary inbox goes first. A calendar the
 * person turned off is taken only when no other inbox needs calendar access,
 * as the Enable calendar prompt never offers one. With none, a new account
 * connects its mailbox and calendar together.
 */
export function connectCalendarOptions(
  links: readonly EmailLink[],
  userId: string | undefined
): ConnectCalendarOptions {
  const needing = toCalendarAccounts(links, userId).filter(
    (account) => account.action !== 'turnOff'
  );
  const turnedOff = (linkId: string) =>
    links.some((link) => link.id === linkId && link.calendar_disabled);
  const account =
    needing.find((candidate) => !turnedOff(candidate.linkId)) ?? needing[0];
  if (!account) return { scopes: 'gmail_and_calendar' };
  return {
    scopes: account.consentScopes,
    provider: account.provider,
    reconnectLinkId: account.linkId,
    emailAddress: account.emailAddress,
  };
}

/** Starts {@link connectCalendarOptions} for the viewer's inboxes. */
export async function connectCalendar(
  linksQuery: EmailLinksSource,
  userId: () => string | undefined,
  startAddInbox: StartAddInbox
) {
  // Without the current list, an inbox without calendar access would read
  // as none; a list that still can't be read connects another account.
  const links = queryReadyGate(linksQuery)
    ? linksQuery.data.links
    : (await linksQuery.refetch()).data?.links;
  // Read after the wait: a viewer who changed meanwhile owns none of the
  // previous viewer's inboxes, so nothing of theirs is reconnected.
  return startAddInbox({
    ...connectCalendarOptions(links ?? [], userId()),
    purpose: 'calendar',
  });
}

/** {@link connectCalendar} for the signed-in viewer. */
export function useConnectCalendar() {
  const linksQuery = useEmailLinksQuery();
  const userId = useUserId();
  const startAddInbox = useAddInboxFlow();
  return () => connectCalendar(linksQuery, userId, startAddInbox);
}
