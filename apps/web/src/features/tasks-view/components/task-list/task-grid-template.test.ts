import { afterEach, expect, it, vi } from 'vitest';
import {
  isTaskListColumn,
  TASK_BUILTIN_COLUMNS,
  taskBuiltinColumns,
} from '../../core/task-columns';
import { taskColumnMovingSide, taskTitleSlack } from './task-grid-template';

afterEach(() => vi.restoreAllMocks());

// Two columns after the checkbox and the title.
const COLUMNS = taskBuiltinColumns(TASK_BUILTIN_COLUMNS, {})
  .filter(isTaskListColumn)
  .slice(0, 2);

/** A header row whose grid the browser laid out as `tracks`, at 16px a rem. */
function headerRow(tracks: string) {
  const row = document.createElement('div');
  vi.spyOn(window, 'getComputedStyle').mockImplementation(
    (element) =>
      ({
        gridTemplateColumns: element === row ? tracks : '',
        fontSize: '16px',
      }) as CSSStyleDeclaration
  );
  return row;
}

it.each([
  [
    'the title is wider than its 16rem minimum',
    '16px 400px 144px 136px',
    'left',
  ],
  ['the title is at its minimum', '16px 256px 144px 136px', 'right'],
  ['the title is under a pixel wider', '16px 256.5px 144px 136px', 'right'],
  ['an unmodified list is narrower still', '16px 120px 144px 136px', 'right'],
  ['the row is not laid out', 'minmax(16rem, 1fr) 144px', 'left'],
])("moves a column's %s side: %s", (_when, tracks, side) => {
  expect(taskColumnMovingSide(headerRow(tracks), COLUMNS)).toBe(side);
});

it.each([
  ['144px over its minimum', '16px 400.7px 144px 136px', 144],
  ['at its minimum', '16px 256px 144px 136px', 0],
  ['under its minimum, in an unmodified list', '16px 120px 144px 136px', 0],
  ['not laid out', 'minmax(16rem, 1fr) 144px', undefined],
])(
  'gives a column the whole pixels of room a title has when it is %s',
  (_when, tracks, slack) => {
    expect(taskTitleSlack(headerRow(tracks), COLUMNS)).toBe(slack);
  }
);
