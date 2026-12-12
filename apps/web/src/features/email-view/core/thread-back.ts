import { LIST_VIEW_ID } from '@app/constants/list-views';
import { routeParams, type SplitLocation } from '@app/lib/split-router';
import type {
  EntryState,
  SplitContent,
} from '@components/app/split-layout/layoutManager';

/** The entry-state slot naming the thread Mail's list opened in that entry. */
export const LIST_OPENED_THREAD_STATE = 'email.listOpenedThread';

/**
 * Whether leaving a thread steps back through its split's history, as the
 * split's own Back does, rather than opening the Mail list, judged from the
 * entry before it: true unless that is Mail or nothing came before it. A
 * thread Mail's list opened (`LIST_OPENED_THREAD_STATE`) opens the list anyway.
 */
export function threadBackStepsThroughHistory(
  previous: SplitContent | null
): boolean {
  if (!previous) return false;
  return previous.type !== 'component' || previous.id !== LIST_VIEW_ID.mail;
}

/**
 * The entry state Mail comes back with when the app enters it again. Entering
 * Mail is going to Mail, so the thread it was left on returns as one its list
 * opened, whatever opened it first.
 */
export function resumedMailEntryState(
  state: EntryState | undefined,
  location: SplitLocation
): EntryState | undefined {
  const { threadId } = routeParams(location.route);
  if (typeof threadId !== 'string') return state;
  return { ...state, [LIST_OPENED_THREAD_STATE]: threadId };
}
