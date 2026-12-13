/**
 * The live transport of a shared presentation on the sync service.
 */

import { createSyncServiceSource } from '@service-sync/source';
import type { DocumentSyncAuthorization } from '@service-sync/source/authorization';
import type { PresentationConnection } from './presentation-collab';

/**
 * Connects with the token and authorization the block loaded; without them
 * it fetches a fresh permission token on each connect.
 */
export function connectPresentationSync(
  documentId: string,
  token?: string,
  authorization?: DocumentSyncAuthorization
): PresentationConnection {
  return createSyncServiceSource(documentId, token, authorization);
}
