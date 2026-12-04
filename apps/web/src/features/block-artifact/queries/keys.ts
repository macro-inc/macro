import { createQueryKeys } from '@lukemorales/query-key-factory';

export const artifactKeys = createQueryKeys('artifact', {
  artifact: (documentId: string) => [documentId],
  versions: (documentId: string) => [documentId],
  pins: null,
  consent: (documentId: string) => [documentId],
  sharedReads: (documentId: string) => [documentId],
  sharedReadPreview: (documentId: string, name: string) => [documentId, name],
  exposing: (databaseId: string) => [databaseId],
});
