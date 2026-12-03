import { createDateBucketBoundaries } from '../core/task-due-date';
import type { TaskGroupBy, TaskSortId, TaskTab } from '../types';
import type { BuildTaskQueryOptions } from './task-query';

const uuid = (n: number) =>
  `00000000-0000-4000-8007-${n.toString(16).padStart(12, '0')}`;

const VIEWER = 'macro|viewer@example.com';
const TAG = uuid(30);
const TAG_DEFINITION = uuid(32);

const TABS: TaskTab[] = [
  'my-tasks',
  'created-by-me',
  'team-tasks',
  'projects',
  'my-projects',
  'created-projects',
];
const GROUP_BYS: TaskGroupBy[] = [
  'none',
  'status',
  'priority',
  'assignee',
  'project',
  'date',
  'due_date',
  'start_date',
];
const SORTS: TaskSortId[] = [
  'updated_at',
  'created_at',
  'viewed_at',
  'title',
  'status',
  'priority',
  'due_date_earliest',
  'due_date_latest',
  'start_date_earliest',
  'start_date_latest',
];

const calendar = createDateBucketBoundaries(
  new Date('2026-11-01T18:00:00Z'),
  'America/New_York'
);

const base: BuildTaskQueryOptions = {
  tab: 'team-tasks',
  userId: VIEWER,
  facets: {},
  facetContext: {
    tagPropertyDefinitionByOptionId: new Map([[TAG, TAG_DEFINITION]]),
    viewerId: VIEWER,
  },
  groupBy: 'none',
  sort: [],
  calendar,
};

/**
 * Task list inputs that cover every tab, grouping, sort, scope and filter
 * the Tasks view, board, Gantt and scoped lists build, by case name.
 */
export function taskInputCases(): Record<string, BuildTaskQueryOptions> {
  const cases: Record<string, BuildTaskQueryOptions> = {};
  for (const tab of TABS) {
    for (const groupBy of GROUP_BYS) {
      cases[`tasks.${tab}.${groupBy}`] = { ...base, tab, groupBy };
    }
    cases[`tasks.${tab}.no-user`] = { ...base, tab, userId: undefined };
  }
  for (const id of SORTS) {
    cases[`tasks.sort.${id}`] = { ...base, sort: [{ id }] };
    cases[`tasks.sort.${id}.reversed`] = {
      ...base,
      sort: [{ id, reversed: true }],
    };
    cases[`tasks.sort.${id}.searching`] = {
      ...base,
      sort: [{ id }],
      searching: true,
    };
    cases[`tasks.sort.${id}.grouped`] = {
      ...base,
      groupBy: 'status',
      sort: [{ id }],
    };
  }
  cases['tasks.board.project'] = { ...base, groupBy: 'project', board: true };
  cases['tasks.board.status'] = { ...base, groupBy: 'status', board: true };
  cases['tasks.facets'] = {
    ...base,
    facets: {
      status: ['in-progress', 'completed'],
      priority: ['urgent'],
      assignees: [VIEWER, uuid(5)],
      'created-by': [uuid(6)],
      project: [uuid(7)],
      tags: [TAG, 'unknown-tag'],
    },
  };
  cases['tasks.facets.grouped'] = {
    ...cases['tasks.facets'],
    groupBy: 'priority',
  };
  cases['tasks.dates.none'] = {
    ...base,
    dueDate: { hasDate: false },
    startDate: { hasDate: false },
  };
  cases['tasks.dates.range'] = {
    ...base,
    groupBy: 'due_date',
    dueDate: {
      dateRange: {
        start: '2026-11-01T04:00:00.000Z',
        end: '2026-11-08T05:00:00.000Z',
      },
    },
    startDate: { dateRange: { end: '2026-11-08T05:00:00.000Z' } },
  };
  const reference = { propertyDefinitionId: uuid(40), entityId: uuid(41) };
  cases['tasks.reference'] = { ...base, reference };
  cases['tasks.reference.grouped'] = { ...base, reference, groupBy: 'status' };
  cases['tasks.crm.activity'] = { ...base, crm: { type: 'activity' } };
  cases['tasks.crm.company'] = {
    ...base,
    crm: { type: 'company', id: uuid(42) },
    groupBy: 'status',
  };
  cases['tasks.crm.contact'] = {
    ...base,
    crm: { type: 'contact', id: uuid(43) },
  };
  cases['tasks.crm.company.search'] = {
    ...base,
    crm: { type: 'company', id: uuid(42) },
    nameContains: 'Q4 review',
    searching: true,
  };
  cases['tasks.reference.search'] = {
    ...base,
    reference,
    nameContains: 'plan',
    sort: [{ id: 'due_date_earliest' }],
  };
  return cases;
}
