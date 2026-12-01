import { createQueryKeys } from '@lukemorales/query-key-factory';

export const artifactKeys = createQueryKeys('artifact', {
  artifact: (documentId: string) => [documentId],
  versions: (documentId: string) => [documentId],
  pins: null,
});
