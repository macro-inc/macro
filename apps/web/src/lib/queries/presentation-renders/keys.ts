import { createQueryKeys } from '@lukemorales/query-key-factory';

export const presentationRenderKeys = createQueryKeys('presentationRenders', {
  image: (documentId: string, fileId: string) => [documentId, fileId],
});
