import { createSyncServiceSource } from '@service-sync/source';
import type { DocumentSyncAuthorization } from '@service-sync/source/authorization';
import type { DocxConnection } from './docx-session';

export function connectDocxSync(
  documentId: string,
  token: string | undefined,
  authorization?: DocumentSyncAuthorization
): DocxConnection {
  return createSyncServiceSource(documentId, token, authorization);
}
