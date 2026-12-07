import { createQueryKeys } from '@lukemorales/query-key-factory';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { SearchSoupQueryArgs } from './search';

export const soupKeys = createQueryKeys('soup', {
  crmPeople: (teamId: string) => [teamId],
  /** Recently viewed, the one TanStack Soup list; mutations refresh it. */
  recentlyViewed: (input: SoupInitialInput) => ({ queryKey: [input] }),
  search: (args: SearchSoupQueryArgs) => ({
    queryKey: [args.params, args.body],
  }),
});
