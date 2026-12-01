import { createQueryKeys } from '@lukemorales/query-key-factory';

export const artifactKeys = createQueryKeys('artifact', {
  artifact: (documentId: string) => [documentId],
  versions: (documentId: string) => [documentId],
  /** The caller's team's artifact settings (public links). */
  teamSettings: null,
  /** The team's open reports of public pages. */
  reports: null,
  sharedReads: (documentId: string) => [documentId],
  sharedReadPreview: (documentId: string, name: string) => [documentId, name],
  exposing: (databaseId: string) => [databaseId],
});
