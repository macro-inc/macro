import {
  defineQueryFilters,
  soupContinuationInput,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { Telemetry } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { fetchGraphqlSoupPage } from '@queries/soup/graphql/fetch-page';
import type { GraphqlSoupRecordsPage } from '@service-storage/graphql-soup-fetch';
import { fromPromise, type Result } from 'neverthrow';

const PAGE_SIZE = 500;
/** Past this many the confirmation says "N" without reading further pages. */
const MAX_PAGES = 4;

function projectTasksInput(projectId: string) {
  return soupInputFromQuery(
    defineQueryFilters({
      include: {
        subType: ['task'],
        properties: [
          {
            propertyId: SYSTEM_PROPERTY_IDS.PROJECT,
            type: 'entity',
            value: projectId,
          },
        ],
      },
    }),
    { limit: PAGE_SIZE }
  );
}

/**
 * How many tasks the viewer can open in a project now, read from the server
 * as its Tasks list reads them: deleted tasks are left out, unlike the
 * project's own task count. Undefined when the read fails.
 */
export async function countLiveProjectTasks(
  projectId: string
): Promise<number | undefined> {
  return Telemetry.span('project.live_task_count', async (span) => {
    span.setAttr('project.id', projectId);
    const input = projectTasksInput(projectId);
    let count = 0;
    let cursor: string | null = null;
    for (let page = 0; page < MAX_PAGES; page++) {
      const result: Result<GraphqlSoupRecordsPage, unknown> = await fromPromise(
        fetchGraphqlSoupPage(
          cursor ? soupContinuationInput(input.initial, cursor) : input,
          { requestPolicy: 'network-only', allowOfflineFallback: false }
        ),
        (error) => error
      );
      if (result.isErr()) {
        span.setAttr('project.live_task_count.outcome', 'failed');
        console.error('Failed to count the project’s tasks', result.error);
        return undefined;
      }
      count += result.value.items.length;
      cursor = result.value.nextCursor;
      if (!cursor) break;
    }
    span.setAttr('project.task_count', count);
    span.setAttr('project.live_task_count.truncated', cursor !== null);
    return count;
  });
}
