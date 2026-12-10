import { PROPERTY_OPTION_IDS } from '@property/constants';
import { expect, it } from 'vitest';
import {
  captureTaskSavedView,
  decodeTaskSavedView,
  materializeTaskSavedView,
  readTaskSavedView,
  taskSavedViewsEqual,
} from './task-saved-view';

it('writes a column layout only when one is set, and reads it back as saved', () => {
  const unmodified = captureTaskSavedView({
    tab: 'team-tasks',
    facets: { priority: ['high'] },
    context: { tagPropertyDefinitionByOptionId: new Map() },
  });
  const modified = captureTaskSavedView({
    tab: 'team-tasks',
    facets: { priority: ['high'] },
    // The viewer may have no column for a stored property id: it stays stored.
    columns: [
      { id: 'assignees', width: 160 },
      { id: 'property:01a0cf92-3101-7e21-9a20-6e21058d20e0' },
      { id: 'dueDate' },
    ],
    context: { tagPropertyDefinitionByOptionId: new Map() },
  });
  if (unmodified.isErr()) throw new Error(unmodified.error);
  if (modified.isErr()) throw new Error(modified.error);

  // Today's bytes: no field without a layout, and the same fields around it with one.
  expect(unmodified.value).not.toHaveProperty('columns');
  const { columns, ...otherSettings } = modified.value;
  expect(JSON.stringify(otherSettings)).toBe(JSON.stringify(unmodified.value));
  expect(columns).toEqual([
    { id: 'assignees', width: 160 },
    { id: 'property:01a0cf92-3101-7e21-9a20-6e21058d20e0' },
    { id: 'dueDate' },
  ]);

  const stored: unknown = JSON.parse(JSON.stringify(modified.value));
  const read = readTaskSavedView(stored);
  expect(read.issues).toEqual([]);
  expect(materializeTaskSavedView(read.config).columns).toEqual(columns);
  expect(taskSavedViewsEqual(read.config, modified.value)).toBe(true);
  expect(taskSavedViewsEqual(read.config, unmodified.value)).toBe(false);

  // Showing no columns at all is a set layout too.
  const empty = captureTaskSavedView({
    tab: 'team-tasks',
    facets: {},
    columns: [],
    context: { tagPropertyDefinitionByOptionId: new Map() },
  });
  if (empty.isErr()) throw new Error(empty.error);
  expect(readTaskSavedView(empty.value).config.columns).toEqual([]);
});

it.each([
  ['a column listed twice', [{ id: 'dueDate' }, { id: 'dueDate' }]],
  ['a width that is not a number', [{ id: 'dueDate', width: 'wide' }]],
  ['a value that is not a list', { dueDate: true }],
  ['a field this client does not know', [{ id: 'dueDate', pinned: true }]],
])(
  'skips %s in the saved columns with an issue and keeps the filters',
  (_case, columns) => {
    const { config, issues } = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      layout: 'tree',
      columns,
      filters: {
        statusOptionIds: [],
        priorityOptionIds: [PROPERTY_OPTION_IDS.PRIORITY.HIGH],
        assignees: [{ type: 'viewer' }],
        creators: [],
        tags: [],
      },
    });

    expect(issues.map(({ path }) => path[0])).toContain('columns');
    expect(materializeTaskSavedView(config)).toMatchObject({
      layout: 'tree',
      columns: undefined,
      facets: { priority: ['high'], assignees: ['@viewer'] },
    });
    expect(decodeTaskSavedView(config).isOk()).toBe(true);
  }
);
