import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { useEmailLinksQuery, usePrimaryEmailLinkId } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import { type Accessor, createMemo } from 'solid-js';
import type { BookingAccount } from '../core/booking-account';

/**
 * One account per connected inbox whose primary calendar the user can write,
 * in the order the event composer lists calendars: the primary inbox first.
 * The scheduling service books on the same set, and starts a personal booking
 * page only once it has one. Undefined until the calendars and inboxes load.
 */
export function useLoadedBookingAccounts(): Accessor<
  BookingAccount[] | undefined
> {
  const calendarsQuery = useVisibleCalendarsQuery();
  const linksQuery = useEmailLinksQuery();
  const primaryLinkId = usePrimaryEmailLinkId();
  return createMemo(() => {
    // Reading a pending query would suspend the editor around it, and until
    // the inbox links load no account is known to be the primary one.
    if (!queryReadyGate(calendarsQuery) || !queryReadyGate(linksQuery))
      return undefined;
    const links = linksQuery.data.links;
    const accounts: BookingAccount[] = [];
    for (const calendar of calendarsQuery.data) {
      if (
        !calendar.isPrimary ||
        !calendar.isWritable ||
        accounts.some((account) => account.emailLinkId === calendar.emailLinkId)
      )
        continue;
      accounts.push({
        emailLinkId: calendar.emailLinkId,
        emailAddress: calendar.emailAddress,
        primary: calendar.emailLinkId === primaryLinkId(),
        needsReconnect: links.some(
          (link) => link.id === calendar.emailLinkId && link.needs_reauth
        ),
        videoMeetings: !!calendar.capabilities.conferenceProvider,
      });
    }
    return accounts;
  });
}

/** {@link useLoadedBookingAccounts}, empty while they load. */
export function useBookingAccounts(): Accessor<BookingAccount[]> {
  const accounts = useLoadedBookingAccounts();
  return () => accounts() ?? [];
}
