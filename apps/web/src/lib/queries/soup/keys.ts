import { createQueryKeys } from '@lukemorales/query-key-factory';
import type { SoupAstItemsQueryArgs } from './items';
import type { SearchSoupQueryArgs } from './search';

export const soupKeys = createQueryKeys('soup', {
  crmPeople: (teamId: string) => [teamId],
  /** Recently viewed, the one TanStack Soup list; mutations refresh it. */
  items: (args: Pick<SoupAstItemsQueryArgs, 'params' | 'body'>) => ({
    queryKey: [args.params, args.body],
  }),
  search: (args: SearchSoupQueryArgs) => ({
    queryKey: [args.params, args.body],
  }),
});
