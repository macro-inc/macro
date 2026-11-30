import { createQueryKeys } from '@lukemorales/query-key-factory';

export const contractsKeys = createQueryKeys('contracts', {
  /** One account's databases and packets. */
  workspace: (userId: string) => [userId],
  /**
   * What one opened signing link shows. `pageId` names the page that opened
   * it; a link's secret is never part of a key.
   */
  signingSession: (pageId: string) => [pageId],
});
