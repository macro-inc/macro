import { createQueryKeys } from '@lukemorales/query-key-factory';

export const blockReactionKeys = createQueryKeys('blockReactions', {
  document: (documentId: string) => ({ queryKey: [documentId] }),
  edit: (documentId: string) => ({ queryKey: [documentId] }),
});
