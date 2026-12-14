import { fireAndForget } from '@core/util/fireAndForget';
import { cachedUserId } from '@queries/auth/user-info';
import { recordHistoryView } from '@queries/history/history';
import { optimisticUpdateSoupItemViewedAt } from '@queries/soup/cache';
import {
  blockNameToItemType,
  type HistoryItemType,
  type ItemType,
  isCloudStorageItem,
} from '@service-storage/client';
import type { BlockName } from '../block';
import { recordItemVisit } from './visit-frecency';

// Item types we want recorded in UserHistory on open. CRM types aren't
// CloudStorageItemType (they're not stored in document_storage), but the
// /history endpoint takes any entity type it can check view access for, and
// the soup's `viewed_updated` sort joins UserHistory generically — so writing
// these rows is what surfaces recently-opened companies/contacts in
// Quick Access and the @ mention menu. Soup reads a Tasks project's viewed
// time from `initiative` rows the same way.
//
// Foreign entities (GitHub PRs) are intentionally omitted: they are not
// documents, and posting `/history/document/{id}` 401s because ACL looks
// up a document that does not exist.
function shouldTrackInUserHistory(
  itemType: ItemType
): itemType is HistoryItemType {
  return (
    isCloudStorageItem(itemType) ||
    itemType === 'agent_session' ||
    itemType === 'crm_company' ||
    itemType === 'crm_contact' ||
    itemType === 'initiative'
  );
}

/**
 * Tracks opening of a block and updates history and the open count Cmd+K
 * ranks by accordingly.
 * We have this in a separate file to prevent cyclic dependencies.
 */
export function track({
  itemId,
  blockName,
}: {
  itemId: string;
  blockName: BlockName;
}) {
  const itemType = blockNameToItemType(blockName);

  optimisticUpdateSoupItemViewedAt(itemId);
  // Counted on this device for Cmd+K's frecency ranking.
  const userId = cachedUserId();
  if (userId) recordItemVisit(userId, itemId);

  if (!shouldTrackInUserHistory(itemType)) return;

  fireAndForget(recordHistoryView({ itemId, itemType }), 'track-block-opened');
}
