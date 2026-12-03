// The teammate's tasks from memory: the real list renders them; nothing is fetched.
import { createStaticListDataSource } from '@app/components/list/list-data-source';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@app/features/property/identifiers';
import type {
  TasksDataSource,
  TasksDataSourceItem,
} from '../../../tasks-view/queries/use-tasks-query';
import {
  boardEntity,
  boardProperty,
} from '../../../tasks-view/tests/task-board-fixture';
import { AGENT, EMPTY } from './data';

export * from '../../../tasks-view/queries/use-tasks-query';

const STATUS = PROPERTY_OPTION_IDS.STATUS;

function task(id: string, name: string, status: string, due?: string) {
  const entity = boardEntity(id, [
    boardProperty(
      SYSTEM_PROPERTY_IDS.STATUS,
      { type: 'SelectOption', value: [status] },
      'SELECT_STRING'
    ),
    boardProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
      type: 'EntityReference',
      value: [{ entity_id: AGENT, entity_type: 'USER' }],
    }),
    ...(due
      ? [
          boardProperty(
            SYSTEM_PROPERTY_IDS.DUE_DATE,
            { type: 'Date', value: due },
            'DATE'
          ),
        ]
      : []),
  ]);
  entity.name = name;
  return entity;
}

const GROUPS = [
  {
    id: STATUS.IN_PROGRESS,
    label: 'In progress',
    tasks: [
      task(
        'ops-142',
        'Find why the AWS bill jumped 18%',
        STATUS.IN_PROGRESS,
        '2026-12-03T17:00:00Z'
      ),
      task('ops-147', 'Tag the RDS snapshots with owners', STATUS.IN_PROGRESS),
    ],
  },
  {
    id: STATUS.NOT_STARTED,
    label: 'Not started',
    tasks: [
      task(
        'ops-151',
        'Weekly cost report for #finance',
        STATUS.NOT_STARTED,
        '2026-12-05T17:00:00Z'
      ),
    ],
  },
  {
    id: STATUS.COMPLETED,
    label: 'Completed',
    tasks: [task('ops-139', 'Rotate the staging deploy key', STATUS.COMPLETED)],
  },
];

const ROWS: TasksDataSourceItem[] = EMPTY
  ? []
  : GROUPS.flatMap((group) => [
      {
        kind: 'group-header' as const,
        id: `group-${group.id}`,
        groupId: group.id,
        label: group.label,
        count: group.tasks.length,
      },
      ...group.tasks.map((entity) => ({
        kind: 'entity' as const,
        id: entity.id,
        entity,
        groupId: group.id,
      })),
    ]);

/** How often the pane read its list again, for the tests. */
let refreshes = 0;
Object.assign(window, { taskRefreshes: () => refreshes });

export function useTasksDataSource(): TasksDataSource {
  return {
    ...createStaticListDataSource(() => ROWS),
    refresh: async () => {
      refreshes += 1;
    },
    loadMoreGroup: async () => {},
    sortsSearchResults: true,
  };
}
