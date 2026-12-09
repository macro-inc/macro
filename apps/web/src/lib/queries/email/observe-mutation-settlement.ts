import type { CacheHost } from '@graphql-cache/host/types';
import type { MutationSettlement } from '@graphql-cache/protocol';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { createComputed, createRoot } from 'solid-js';
import { queryAccountSession } from '../auth/account-scope';

/** Subscribe before submitting the write. Replay can settle before the caller
 * receives its queued disposition. */
export function observeEmailMutationSettlement(host: CacheHost, uuid: string) {
  const session = queryAccountSession();
  let resolve!: (result: MutationSettlement | undefined) => void;
  const settlement = new Promise<MutationSettlement | undefined>((done) => {
    resolve = done;
  });
  return createRoot((dispose) => {
    const finish = (result?: MutationSettlement) => {
      unsubscribe();
      unsubscribeGeneration();
      dispose();
      resolve(queryAccountSession() === session ? result : undefined);
    };
    const unsubscribe = host.onMutationSettled((result) => {
      if (result.mutationUuid === uuid) finish(result);
    });
    const unsubscribeGeneration = host.onCacheGenerationChanged((change) => {
      if (change.queue === 'reset') finish();
    });
    createComputed(() => {
      const currentHost = getGraphqlCacheHost();
      if (
        queryAccountSession() !== session ||
        (currentHost !== host && !host.paused)
      )
        finish();
    });
    return { settlement, stop: () => finish() };
  });
}
