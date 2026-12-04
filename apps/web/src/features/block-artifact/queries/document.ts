import { storageServiceClient } from '@service-storage/client';

/**
 * The artifact document's metadata and the caller's access, for the block
 * loader. Kept apart from the artifact queries: block definitions load at
 * startup, and this needs only the storage client they already use.
 */
export async function fetchArtifactDocument(documentId: string) {
  return await storageServiceClient.getDocumentMetadata({ documentId });
}
