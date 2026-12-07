import { LIST_VIEW_ID, type ListView } from '@app/constants/list-views';
import type { MobileEmailThreadList } from './views/mobile/email-thread';

/**
 * Where a phone thread's title menu goes once an action takes the thread out
 * of the list behind it. Mark unread leaves only for Search, as it does on a
 * computer; from other lists the thread stays open.
 */
export function mobileListExits(
  list: ListView,
  goBack: () => void
): MobileEmailThreadList {
  return {
    onDeleted: goBack,
    onMarkedUnread: list === LIST_VIEW_ID.search ? goBack : undefined,
  };
}
