import { afterEach, expect, it, vi } from 'vitest';
import {
  isTaskListColumn,
  TASK_BUILTIN_COLUMNS,
  type TaskColumn,
  taskBuiltinColumns,
} from '../../core/task-columns';
import {
  taskColumnTrackWidths,
  taskColumnWidthVariables,
  taskListGridTemplate,
} from './task-grid-template';

afterEach(() => vi.restoreAllMocks());

// Two columns after the checkbox and the title: Due date and Project.
const COLUMNS = taskBuiltinColumns(TASK_BUILTIN_COLUMNS, {})
  .filter(isTaskListColumn)
  .slice(0, 2);

const CUSTOM: TaskColumn = {
  kind: 'property',
  id: 'property:stage',
  label: 'Stage',
  defaultWidth: 144,
  minWidth: 64,
  definition: {} as Extract<TaskColumn, { kind: 'property' }>['definition'],
};

it("gives a table the root's title, each column, then a last track", () => {
  expect(taskListGridTemplate(COLUMNS, { table: true })).toEqual({
    'grid-template-columns':
      '1rem var(--task-table-title) var(--task-column-dueDate) var(--task-column-initiative) var(--task-table-end)',
    'grid-template-areas': '"indicator content dueDate initiative ."',
  });
});

it('sizes an unmodified list from CSS, with no room after the last column', () => {
  expect(taskListGridTemplate(COLUMNS)['grid-template-areas']).toBe(
    '"indicator content dueDate initiative"'
  );
});

it("draws each column of a table at its layout width, and measures the room and overflow against its resized columns' widths on an unmodified list", () => {
  const variables = taskColumnWidthVariables([
    { spec: COLUMNS[0], width: 200, sized: true },
    { spec: CUSTOM, width: 100, sized: true },
    { spec: COLUMNS[1], width: 136, sized: false },
  ]);

  const sizedReference = '(0px + var(--task-col-due-date, 8.5rem) + 144px)';
  expect(variables).toEqual({
    '--task-column-dueDate': '200px',
    '--task-column-property-stage': '100px',
    // A column a person did not resize has its default width.
    '--task-column-initiative': '136px',
    // The title fills the rest, and the last track the room narrower columns leave.
    '--task-table-title': 'minmax(16rem, 1fr)',
    '--task-table-end': 'minmax(0px, var(--task-table-filler))',
    '--task-table-filler': `max(0px, ${sizedReference} - 300px)`,
    '--task-table-overflow': `max(0px, 300px - ${sizedReference})`,
    '--task-table-tracks-width':
      'calc(1rem + 16rem + (0px + 200px + 100px + 136px))',
  });
});

it('gives a sized title its width, the room after the last column to the last track, and the row no overflow', () => {
  const variables = taskColumnWidthVariables(
    [
      { spec: COLUMNS[0], width: 200, sized: true },
      { spec: COLUMNS[1], width: 136, sized: false },
    ],
    320
  );

  expect(variables).toEqual({
    '--task-column-dueDate': '200px',
    '--task-column-initiative': '136px',
    '--task-table-title': '320px',
    '--task-table-end': 'minmax(0.5rem, 1fr)',
    '--task-table-filler': '0px',
    '--task-table-overflow': '0px',
    '--task-table-tracks-width':
      'calc(1rem + 320px + (0px + 200px + 136px) + 0.5rem)',
  });
});

/** A header row whose grid the browser laid out as `tracks`. */
function headerRow(tracks: string) {
  const row = document.createElement('div');
  vi.spyOn(window, 'getComputedStyle').mockImplementation(
    (element) =>
      ({
        gridTemplateColumns: element === row ? tracks : '',
      }) as CSSStyleDeclaration
  );
  return row;
}

it.each([
  ['an unmodified list', '16px 400px 144px 136px'],
  ['a table, past its last column', '16px 400px 144px 136px 52px'],
])(
  "reads the title's and each column's width on screen in %s",
  (_list, tracks) => {
    expect(taskColumnTrackWidths(headerRow(tracks), COLUMNS)).toEqual({
      content: 400,
      dueDate: 144,
      initiative: 136,
    });
  }
);

it('reads no widths from a row that is not laid out', () => {
  expect(
    taskColumnTrackWidths(headerRow('minmax(16rem, 1fr) 144px'), COLUMNS)
  ).toEqual({});
});
