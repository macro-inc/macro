import { useAddInboxFlow } from '@core/email-link';
import {
  type CalendarAccount,
  useCalendarAccounts,
} from './use-calendar-accounts';

type ConnectCalendarOptions = NonNullable<
  Parameters<ReturnType<typeof useAddInboxFlow>>[0]
>;

/**
 * What Connect calendar asks for. An account the person already connected
 * without working calendar access gets the consent its own Grant access or
 * Reconnect runs, at its provider with its address preselected, rather than a
 * chooser for another account; the first such account wins, the primary inbox
 * first. With none, a new account connects its mailbox and calendar together.
 */
export function connectCalendarOptions(
  accounts: readonly CalendarAccount[]
): ConnectCalendarOptions {
  const account = accounts.find((candidate) => candidate.action !== 'turnOff');
  if (!account) return { scopes: 'gmail_and_calendar' };
  return {
    scopes: account.consentScopes,
    provider: account.provider,
    reconnectLinkId: account.linkId,
    emailAddress: account.emailAddress,
  };
}

/** Starts {@link connectCalendarOptions} for the viewer's own inboxes. */
export function useConnectCalendar() {
  const accounts = useCalendarAccounts();
  const startAddInbox = useAddInboxFlow();
  return () => startAddInbox(connectCalendarOptions(accounts()));
}
