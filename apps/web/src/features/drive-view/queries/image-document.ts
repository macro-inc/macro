import type { Span } from '@macro-inc/observability';
import { loadDocumentFile } from '@queries/storage/binary-document';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { DocumentMetadata } from '@service-storage/generated/schemas/documentMetadata';

export type ImageDocumentData = {
  documentMetadata: DocumentMetadata;
  userAccessLevel: AccessLevel;
  file: Blob;
};

export async function loadImageDocument(
  documentId: string,
  span?: Span
): Promise<ImageDocumentData> {
  const { documentMetadata, userAccessLevel, blob } = await loadDocumentFile(
    documentId,
    span
  );

  return { documentMetadata, userAccessLevel, file: blob };
}
