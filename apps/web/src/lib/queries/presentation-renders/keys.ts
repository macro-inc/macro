import { createQueryKeys } from '@lukemorales/query-key-factory';

export const presentationRenderKeys = createQueryKeys('presentationRenders', {
  /** One render as one sign-in sees it: a new login never reuses the bytes. */
  image: (
    session: number,
    userId: string | undefined,
    documentId: string,
    fileId: string
  ) => [session, userId, documentId, fileId],
});
