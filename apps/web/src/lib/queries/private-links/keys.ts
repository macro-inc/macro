import { createQueryKeys } from '@lukemorales/query-key-factory';

export const privateLinkKeys = createQueryKeys('privateLinks', {
  resolve: (token: string) => ({ queryKey: [token] }),
});
