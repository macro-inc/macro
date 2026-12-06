import { fireAndForget } from '@core/util/fireAndForget';
import type { DocumentBlockReactionsChanged } from '@service-storage/generated/schemas/documentBlockReactionsChanged';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '../auth/account-scope';
import { queryClient } from '../client';
import { blockReactionKeys } from './keys';

export const BLOCK_REACTIONS_CHANGED_EVENT = 'document_block_reactions_changed';

export async function invalidateBlockReactions(documentId: string) {
  const account = currentQueryAccount();
  if (!account) return;
  const filters = {
    queryKey: blockReactionKeys.document(documentId).queryKey,
    exact: true,
  };
  // An initial fetch without cached data can also predate the write.
  await queryClient.cancelQueries(filters);
  if (isCurrentQueryAccount(account)) {
    await queryClient.invalidateQueries(filters);
  }
}

export function handleBlockReactionsChanged(
  event: DocumentBlockReactionsChanged
) {
  fireAndForget(
    invalidateBlockReactions(event.document_id),
    'block-reactions-invalidation'
  );
}
