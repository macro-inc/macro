import type { FacetSelection } from '@app/features/soup';
import {
  makeGraphqlGroupedSoupInput,
  makeGraphqlSoupInput,
} from '@queries/soup/graphql/ast';
import fc from 'fast-check';
import { describe, expect, it, vi } from 'vitest';
import { createDateBucketBoundaries } from '../core/task-due-date';
import { TASK_FACETS } from '../filters/task-facets';
import {
  type BuildTaskQueryOptions,
  buildTaskQuery,
  buildTaskSoupFilters,
} from './task-query';

vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

const calendar = createDateBucketBoundaries(
  new Date('2026-11-01T18:00:00Z'),
  'America/New_York'
);

describe('buildTaskSoupFilters', () => {
  const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
  const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);
  const uuid = (n: number) =>
    `00000000-0000-4000-8000-${n.toString(16).padStart(12, '0')}`;
  const VIEWER = 'macro|viewer@example.com';
  const TAG_IDS = [uuid(30), uuid(31)];
  const EXTRA_IDS: Record<string, string[]> = {
    status: ['in-progress', 'completed', uuid(3)],
    priority: ['urgent', 'low', uuid(4)],
    assignees: [VIEWER, uuid(5)],
    'created-by': [VIEWER, uuid(6)],
    project: [uuid(7), 'not-a-guid'],
    tags: TAG_IDS,
  };

  /** JSON, or that the build threw. */
  const outcome = (run: () => unknown): string => {
    try {
      return JSON.stringify(run());
    } catch {
      return 'throws';
    }
  };

  const facets = fc
    .record(
      Object.fromEntries(
        TASK_FACETS.map((facet) => [
          facet.id,
          fc.subarray([
            ...(Array.isArray(facet.options)
              ? facet.options.map((option) => option.id)
              : []),
            ...(EXTRA_IDS[facet.id] ?? []),
            'unknown-option',
          ]),
        ])
      ),
      { requiredKeys: [] }
    )
    .map((picked) => picked as FacetSelection);

  const datePredicate = fc.option(
    fc.oneof(
      fc.record({ hasDate: fc.boolean() }),
      fc.record(
        {
          dateRange: fc.record(
            {
              start: fc.constant('2026-11-01T04:00:00.000Z'),
              end: fc.constant('2026-11-08T05:00:00.000Z'),
            },
            { requiredKeys: [] }
          ),
        },
        { requiredKeys: ['dateRange'] }
      )
    ),
    { nil: undefined }
  );

  const taskOptions: fc.Arbitrary<BuildTaskQueryOptions> = fc.record(
    {
      tab: fc.constantFrom(
        'my-tasks' as const,
        'created-by-me' as const,
        'team-tasks' as const,
        'projects' as const,
        'my-projects' as const,
        'created-projects' as const
      ),
      userId: fc.constantFrom(undefined, VIEWER),
      facets,
      facetContext: fc.constant({
        tagPropertyDefinitionByOptionId: new Map([[TAG_IDS[0], uuid(32)]]),
        viewerId: VIEWER,
      }),
      groupBy: fc.constantFrom(
        'none' as const,
        'date' as const,
        'due_date' as const,
        'start_date' as const,
        'project' as const,
        'status' as const,
        'priority' as const,
        'assignee' as const
      ),
      sort: fc.array(
        fc.record({
          id: fc.constantFrom(
            'updated_at' as const,
            'title' as const,
            'status' as const,
            'due_date_earliest' as const
          ),
          reversed: fc.boolean(),
        }),
        { maxLength: 1 }
      ),
      dueDate: datePredicate,
      startDate: datePredicate,
      calendar: fc.constant(calendar),
      searching: fc.boolean(),
      reference: fc.option(
        fc.record({
          propertyDefinitionId: fc.constant(uuid(40)),
          entityId: fc.constant(uuid(41)),
        }),
        { nil: undefined }
      ),
      crm: fc.option(
        fc.oneof(
          fc.constant({ type: 'activity' as const }),
          fc.record({
            type: fc.constantFrom('company' as const, 'contact' as const),
            id: fc.constant(uuid(42)),
          })
        ),
        { nil: undefined }
      ),
      nameContains: fc.option(fc.constantFrom('plan', 'Q4 review'), {
        nil: undefined,
      }),
      board: fc.boolean(),
    },
    {
      requiredKeys: ['tab', 'userId', 'facets', 'groupBy', 'sort', 'calendar'],
    }
  );

  it('equals the filters of the flat and grouped REST translations', () => {
    fc.assert(
      fc.property(taskOptions, (taskQuery) => {
        const args = buildTaskQuery(taskQuery);
        const graphql = outcome(() => buildTaskSoupFilters(taskQuery));
        expect(graphql).toBe(
          outcome(() => makeGraphqlSoupInput(args).initial?.filters)
        );
        const { groupBy } = args;
        if (groupBy) {
          expect(graphql).toBe(
            outcome(
              () =>
                makeGraphqlGroupedSoupInput({ ...args, groupBy }).initial
                  ?.filters
            )
          );
        }
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });
});
