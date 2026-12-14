import type { SoupSearchMatchType } from '@app/features/soup';
import { buildTaskSearchRequest } from '@app/features/tasks-view/queries/task-search';
import type { SearchSoupQueryArgs } from '@queries/soup/search';

const SIDEBAR_TASK_SEARCH_PAGE_SIZE = 20;

/**
 * The search the sidebar's task picker runs for typed text: open tasks the
 * viewer can see by name, whoever they are assigned to and dated or not, as
 * its suggestions list them. Closed statuses stay out of the page.
 */
export function sidebarTaskSearchRequest(options: {
  query: string;
  matchType: SoupSearchMatchType;
  userId: string | undefined;
}): SearchSoupQueryArgs {
  const request = buildTaskSearchRequest({
    ...options,
    tab: 'team-tasks',
    facets: {
      status: ['backlog', 'not-started', 'in-progress', 'in-review'],
    },
  });
  return {
    ...request,
    params: { ...request.params, page_size: SIDEBAR_TASK_SEARCH_PAGE_SIZE },
    body: { ...request.body, search_on: 'name' },
  };
}
