import { createQueryKeys } from '@lukemorales/query-key-factory';

export const computerKeys = createQueryKeys('computers', {
  list: null,
  offer: null,
  rollout: null,
  usage: null,
  claudeMode: (harnessId: string) => [harnessId],
});
