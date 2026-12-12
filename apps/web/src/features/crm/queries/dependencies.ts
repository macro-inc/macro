import type { storageServiceClient } from '@service-storage/client';
import type { QueryClient } from '@tanstack/solid-query';
/** Concrete dependencies stay at the query adapter boundary. */
export type CrmQueryDependencies = {
  storage: typeof storageServiceClient;
  client: QueryClient;
  feedback: { success(message: string): void; failure(message: string): void };
};

export type CrmRecordDependencies = Pick<
  CrmQueryDependencies,
  'storage' | 'client'
> & {
  /**
   * Told when the server refuses a record read with 401 or 403. The read fails
   * once this settles, so a revoke shows no access rather than a failed load.
   */
  onReadRefused?: () => Promise<void>;
};

export type CrmCreateDependencies = CrmRecordDependencies & {
  hasLiveCache: () => boolean;
};
