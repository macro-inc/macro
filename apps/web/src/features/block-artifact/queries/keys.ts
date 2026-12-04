import { createQueryKeys } from '@lukemorales/query-key-factory';

export const artifactKeys = createQueryKeys('artifact', {
  artifact: (documentId: string) => [documentId],
  versions: (documentId: string) => [documentId],
  /** The caller's team's artifact settings (public links). */
  teamSettings: null,
  /** The team's open reports of public pages. */
  reports: null,
  pins: null,
  /** The caller's Home widgets, in order. */
  homeWidgets: null,
  /** The caller's team's gallery. */
  gallery: null,
  galleryListing: (documentId: string) => [documentId],
  consent: (documentId: string) => [documentId],
  sharedReads: (documentId: string) => [documentId],
  sharedReadPreview: (documentId: string, name: string) => [documentId, name],
  refreshes: (documentId: string) => [documentId],
  refreshPreview: (documentId: string, name: string) => [documentId, name],
  exposing: (databaseId: string) => [databaseId],
  /** The stored picture of an artifact's page, for its card. */
  preview: (documentId: string) => [documentId],
});
