import type { ColumnLayout } from '@app/components/list/columns/column-layout';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionDomain } from '@property/types';
import {
  type Accessor,
  createRenderEffect,
  createRoot,
  createSignal,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, expect, it } from 'vitest';
import {
  TASK_BUILTIN_COLUMNS,
  type TaskBuiltinColumn,
  type TaskColumnHostHides,
} from '../core/task-columns';
import type { TasksViewState } from '../types';
import { createTaskColumns, type TaskColumns } from './create-task-columns';

function definition(
  id: string,
  displayName: string,
  valueType: PropertyDefinitionDomain['valueType'] = 'STRING'
): PropertyDefinitionDomain {
  return {
    id,
    displayName,
    valueType,
    isMultiSelect: false,
    isMetadata: false,
    isSystem: false,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
  };
}

const SPRINT = definition('sprint', 'Sprint');
const EFFORT = definition('effort', 'Effort', 'NUMBER');
const DEFINITIONS = [
  SPRINT,
  EFFORT,
  definition('labels', 'Labels', 'TAG'),
  definition(SYSTEM_PROPERTY_IDS.STATUS, 'Status', 'SELECT_STRING'),
  definition(SYSTEM_PROPERTY_IDS.PRIORITY, 'Priority', 'SELECT_STRING'),
  definition(SYSTEM_PROPERTY_IDS.DUE_DATE, 'Due Date', 'DATE'),
  definition(SYSTEM_PROPERTY_IDS.ASSIGNEES, 'Assignees', 'ENTITY'),
  definition(SYSTEM_PROPERTY_IDS.PROJECT, 'Project', 'ENTITY'),
  definition(SYSTEM_PROPERTY_IDS.PARENT_TASK, 'Parent Task', 'ENTITY'),
  definition(SYSTEM_PROPERTY_IDS.START_DATE, 'Start Date', 'DATE'),
  definition(SYSTEM_PROPERTY_IDS.TIME_LOGGED, 'Time logged', 'NUMBER'),
];

const DEFAULT_ORDER = [
  'dueDate',
  'initiative',
  'assignees',
  'tags',
  'timestamp',
  'createdBy',
];

/** Every built-in column, shown or not: Parent task is off until chosen. */
const OFFERED_ORDER = [
  ...DEFAULT_ORDER.slice(0, DEFAULT_ORDER.indexOf('tags') + 1),
  'parentTask',
  ...DEFAULT_ORDER.slice(DEFAULT_ORDER.indexOf('tags') + 1),
];

const disposers: (() => void)[] = [];

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

/** A controller over a store and a fake definitions read that records whether it started. */
function setup(
  options: {
    flag?: boolean;
    layout?: TasksViewState['layout'];
    columns?: ColumnLayout;
    host?: TaskColumnHostHides;
    builtins?: readonly TaskBuiltinColumn[];
  } = {}
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const [flag, setFlag] = createSignal(options.flag ?? true);
    const [state, setState] = createStore<
      Pick<TasksViewState, 'layout' | 'columns'>
    >({ layout: options.layout ?? 'list', columns: options.columns });
    let definitionsRead: Accessor<boolean> = () => false;
    let columnWrites = 0;

    const columns = createTaskColumns({
      layout: () => state.layout,
      columns: () => state.columns,
      setColumns: (next) => {
        columnWrites += 1;
        setState('columns', next);
      },
      host: options.host ?? {},
      flag,
      builtins: options.builtins,
      useDefinitions: (enabled) => {
        definitionsRead = enabled;
        return () => (enabled() ? DEFINITIONS : []);
      },
    });

    return {
      columns,
      state,
      setFlag,
      /** How many times the controller stored a layout. */
      columnWrites: () => columnWrites,
      definitionsStarted: () => definitionsRead(),
    };
  });
}

const shownIds = (columns: TaskColumns) =>
  columns.shown().map((column) => column.spec.id);
const availableIds = (columns: TaskColumns) =>
  columns.available().map((column) => column.id);

it('shows the default order, unmodified, while there is no layout', () => {
  const { columns } = setup();

  expect(shownIds(columns)).toEqual(DEFAULT_ORDER);
  expect(columns.shown().every((column) => !column.sized)).toBe(true);
  expect(columns.modified()).toBe(false);
  expect(columns.enabled()).toBe(true);
});

it('ignores a stored layout and every edit while the flag is off', () => {
  const { columns, state, setFlag } = setup({
    flag: false,
    columns: [{ id: 'timestamp', width: 200 }],
  });

  columns.toggle('dueDate');
  columns.setWidth('timestamp', 300);
  columns.previewWidth('timestamp', 300);
  columns.move('timestamp', 'dueDate', 'before');
  columns.reset();

  expect(columns.enabled()).toBe(false);
  expect(columns.modified()).toBe(false);
  expect(shownIds(columns)).toEqual(DEFAULT_ORDER);
  expect(state.columns).toEqual([{ id: 'timestamp', width: 200 }]);

  setFlag(true);

  expect(columns.modified()).toBe(true);
  // Updated is at most 144px wide (`TASK_COLUMN_WIDTHS.timestamp`).
  expect(columns.shown()).toMatchObject([
    { spec: { id: 'timestamp' }, width: 144, sized: true },
  ]);
});

it('edits only the list and tree layouts', () => {
  const { columns, state } = setup({ layout: 'board' });

  columns.toggle('dueDate');

  expect(columns.enabled()).toBe(false);
  expect(state.columns).toBeUndefined();
  expect(setup({ layout: 'tree' }).columns.enabled()).toBe(true);
});

it('stores a full layout at the first toggle, and reset removes it', () => {
  const { columns, state } = setup();

  columns.toggle('initiative');

  expect(columns.modified()).toBe(true);
  expect(state.columns).toEqual([
    { id: 'dueDate' },
    { id: 'assignees' },
    { id: 'tags' },
    { id: 'timestamp' },
    { id: 'createdBy' },
  ]);

  columns.toggle('initiative');

  expect(shownIds(columns)).toEqual([
    'dueDate',
    'assignees',
    'tags',
    'timestamp',
    'createdBy',
    'initiative',
  ]);

  columns.reset();

  expect(state.columns).toBeUndefined();
  expect(columns.modified()).toBe(false);
  expect(shownIds(columns)).toEqual(DEFAULT_ORDER);
});

it('stays unmodified after an edit that changes nothing', () => {
  const { columns, state } = setup();

  columns.move('dueDate', 'dueDate', 'after');
  columns.toggle('no-such-column');
  columns.setWidth('no-such-column', 200);

  expect(state.columns).toBeUndefined();
  expect(columns.modified()).toBe(false);
});

it('stores a clamped width, and draws a previewed width without storing it', () => {
  const { columns, state } = setup();

  columns.previewWidth('dueDate', 200);

  expect(columns.shown()[0]).toMatchObject({ width: 200, sized: true });
  expect(state.columns).toBeUndefined();
  expect(columns.modified()).toBe(false);

  columns.previewWidth('dueDate', undefined);

  expect(columns.shown()[0]).toMatchObject({ width: 144, sized: false });

  columns.setWidth('dueDate', 5000);
  columns.previewWidth('dueDate', 20);

  // Due date is 128px to 240px wide (`TASK_COLUMN_WIDTHS.dateRange`).
  expect(state.columns?.[0]).toEqual({ id: 'dueDate', width: 240 });
  expect(columns.shown()[0]).toMatchObject({ width: 128, sized: true });

  columns.setWidth('dueDate', 20);

  expect(state.columns?.[0]).toEqual({ id: 'dueDate', width: 128 });
  expect(columns.shown()[0]).toMatchObject({ width: 128, sized: true });
});

it('gives the other columns their widths on screen in the first resize of an unmodified list, and stores them once', () => {
  const { columns, state, columnWrites } = setup();
  const drawn = { dueDate: 40, initiative: 34.4, assignees: 52, timestamp: 0 };

  columns.previewWidth('dueDate', 200, drawn);

  // A width on screen is clamped like any other; Created by had none.
  expect(columns.shown().map((column) => column.width)).toEqual([
    200, 120, 64, 176, 64, 136,
  ]);
  expect(state.columns).toBeUndefined();

  columns.previewWidth('dueDate', undefined);

  expect(columns.shown().every((column) => !column.sized)).toBe(true);

  columns.previewWidth('dueDate', 200, drawn);
  columns.setWidth('dueDate', 210, drawn);

  expect(state.columns).toEqual([
    { id: 'dueDate', width: 210 },
    { id: 'initiative', width: 120 },
    { id: 'assignees', width: 64 },
    { id: 'tags' },
    { id: 'timestamp', width: 64 },
    { id: 'createdBy' },
  ]);
  expect(columnWrites()).toBe(1);
});

it('sizes the title in a preview and stores it first, with the widths on screen of an unmodified list', () => {
  const { columns, state, columnWrites } = setup();
  const drawn = {
    content: 500,
    dueDate: 144,
    initiative: 136,
    assignees: 152,
    tags: 176,
    timestamp: 80,
    createdBy: 32,
  };

  expect(columns.titleWidth()).toBeUndefined();

  columns.previewWidth('content', 420, drawn);

  expect(columns.titleWidth()).toBe(420);
  expect(shownIds(columns)).toEqual(DEFAULT_ORDER);
  expect(columns.shown().map((column) => column.width)).toEqual([
    144, 136, 152, 176, 80, 32,
  ]);
  expect(state.columns).toBeUndefined();

  columns.setWidth('content', 430, drawn);

  expect(state.columns).toEqual([
    { id: 'content', width: 430 },
    { id: 'dueDate', width: 144 },
    { id: 'initiative', width: 136 },
    { id: 'assignees', width: 152 },
    { id: 'tags', width: 176 },
    { id: 'timestamp', width: 80 },
    { id: 'createdBy', width: 32 },
  ]);
  expect(columns.titleWidth()).toBe(430);
  expect(columnWrites()).toBe(1);
});

it('clamps the title to its least width, keeps it through column edits, and lets it fill the room again', () => {
  const { columns, state } = setup({ columns: [{ id: 'dueDate' }] });

  columns.setWidth('content', 40);

  expect(columns.titleWidth()).toBe(192);

  columns.toggle('timestamp');
  columns.move('timestamp', 'dueDate', 'before');
  columns.setWidth('timestamp', 100);

  expect(state.columns).toEqual([
    { id: 'content', width: 192 },
    { id: 'timestamp', width: 100 },
    { id: 'dueDate' },
  ]);
  expect(shownIds(columns)).toEqual(['timestamp', 'dueDate']);
  expect(availableIds(columns)).not.toContain('content');

  columns.resetTitleWidth();

  expect(columns.titleWidth()).toBeUndefined();
  expect(state.columns).toEqual([
    { id: 'timestamp', width: 100 },
    { id: 'dueDate' },
  ]);
});

it("leaves the title filling the room in a column's first resize", () => {
  const { columns, state } = setup();

  columns.setWidth('dueDate', 200, { content: 500, initiative: 136 });

  expect(columns.titleWidth()).toBeUndefined();
  expect(state.columns?.slice(0, 2)).toEqual([
    { id: 'dueDate', width: 200 },
    { id: 'initiative', width: 136 },
  ]);
});

it('draws Created by as an avatar and Assignees with names while the list is unmodified', () => {
  const { columns } = setup();

  expect(columns.personVariant('createdBy')).toBe('avatar');
  expect(columns.personVariant('assignees')).toBe('name');
  expect(columns.personVariant('dueDate')).toBe('avatar');
});

it('shows names in a column of people once it is as wide as its breakpoint', () => {
  const { columns } = setup({
    columns: [
      { id: 'createdBy', width: 72 },
      { id: 'assignees', width: 119 },
    ],
  });

  expect(columns.personVariant('createdBy')).toBe('name');
  expect(columns.personVariant('assignees')).toBe('avatar');

  columns.setWidth('createdBy', 71);
  columns.setWidth('assignees', 120);

  expect(columns.personVariant('createdBy')).toBe('avatar');
  expect(columns.personVariant('assignees')).toBe('name');
});

it('gives a column of people with no stored width the variant of its default width', () => {
  const { columns } = setup({ columns: [{ id: 'createdBy' }] });

  expect(columns.personVariant('createdBy')).toBe('name');
});

it('follows a previewed width, and changes only as it crosses the breakpoint', () => {
  const { columns } = setup();
  const variants: string[] = [];
  createRoot((dispose) => {
    disposers.push(dispose);
    createRenderEffect(() => variants.push(columns.personVariant('createdBy')));
  });
  const drawn = {
    dueDate: 144,
    initiative: 136,
    assignees: 152,
    tags: 176,
    timestamp: 80,
    createdBy: 32,
  };

  // The first resize of an unmodified list keeps Created by at its 32px.
  columns.previewWidth('dueDate', 200, drawn);
  columns.previewWidth('createdBy', 60, drawn);
  columns.previewWidth('createdBy', 90, drawn);
  columns.previewWidth('createdBy', 120, drawn);
  columns.previewWidth('createdBy', 40, drawn);

  expect(variants).toEqual(['avatar', 'name', 'avatar']);
});

it('ignores the widths on screen once the list is modified, and for a column it does not show', () => {
  const { columns, state } = setup();
  const drawn = { dueDate: 100, initiative: 100 };

  columns.setWidth('no-such-column', 200, drawn);

  expect(state.columns).toBeUndefined();

  columns.toggle('createdBy');
  columns.previewWidth('dueDate', 200, drawn);

  expect(columns.shown().map((column) => column.width)).toEqual([
    200, 136, 152, 176, 96,
  ]);

  columns.setWidth('dueDate', 200, drawn);

  expect(state.columns).toEqual([
    { id: 'dueDate', width: 200 },
    { id: 'initiative' },
    { id: 'assignees' },
    { id: 'tags' },
    { id: 'timestamp' },
  ]);
});

it('moves a column beside another', () => {
  const { columns, state } = setup();

  columns.move('createdBy', 'dueDate', 'before');

  expect(state.columns?.map((entry) => entry.id)).toEqual([
    'createdBy',
    'dueDate',
    'initiative',
    'assignees',
    'tags',
    'timestamp',
  ]);
});

it('never gives a host that hides Project or assignees those columns', () => {
  const { columns } = setup({
    host: { hideTaskProject: true, hideTaskAssignees: true },
  });

  expect(availableIds(columns)).not.toContain('initiative');
  expect(availableIds(columns)).not.toContain('assignees');
  expect(shownIds(columns)).toEqual([
    'dueDate',
    'tags',
    'timestamp',
    'createdBy',
  ]);

  columns.toggle('initiative');

  expect(columns.modified()).toBe(false);

  const stored = setup({
    host: { hideTaskProject: true },
    columns: [{ id: 'initiative' }, { id: 'dueDate' }],
  });

  expect(shownIds(stored.columns)).toEqual(['dueDate']);
});

it('keeps a column its host hides in the layout the first edit stores', () => {
  const { columns, state } = setup({ host: { hideTaskProject: true } });

  columns.toggle('createdBy');

  // Another list shares this layout and still shows Project.
  expect(state.columns).toEqual([
    { id: 'dueDate' },
    { id: 'initiative' },
    { id: 'assignees' },
    { id: 'tags' },
    { id: 'timestamp' },
  ]);
  expect(shownIds(columns)).toEqual([
    'dueDate',
    'assignees',
    'tags',
    'timestamp',
  ]);
});

it('offers a column added to the registry, and shows it by default when the entry says so', () => {
  const estimate: TaskBuiltinColumn = {
    id: 'estimate',
    label: 'Estimate',
    defaultWidth: 100,
    minWidth: 64,
    defaultShown: true,
  };
  const reviewer: TaskBuiltinColumn = {
    id: 'reviewer',
    label: 'Reviewer',
    defaultWidth: 120,
    minWidth: 64,
    defaultShown: false,
  };
  const { columns } = setup({
    builtins: [...TASK_BUILTIN_COLUMNS, estimate, reviewer],
  });

  expect(availableIds(columns).slice(0, 9)).toEqual([
    ...OFFERED_ORDER,
    'estimate',
    'reviewer',
  ]);
  expect(shownIds(columns)).toEqual([...DEFAULT_ORDER, 'estimate']);
  expect(columns.modified()).toBe(false);
});

it('does not read the property definitions while the flag is off', () => {
  const { columns, definitionsStarted } = setup({
    flag: false,
    columns: [{ id: 'property:sprint' }],
  });

  columns.available();
  columns.shown();

  expect(definitionsStarted()).toBe(false);
});

it('reads the property definitions only once a caller asks for the columns', () => {
  const { columns, definitionsStarted } = setup();

  columns.shown();
  columns.toggle('dueDate');
  columns.setWidth('timestamp', 120);

  expect(definitionsStarted()).toBe(false);

  columns.available();

  expect(definitionsStarted()).toBe(true);
});

it('reads the property definitions when the layout names a custom column', () => {
  const { columns, definitionsStarted } = setup({
    columns: [{ id: 'property:sprint', width: 200 }, { id: 'property:gone' }],
  });

  expect(definitionsStarted()).toBe(true);
  expect(columns.shown()).toEqual([
    {
      spec: {
        kind: 'property',
        id: 'property:sprint',
        label: 'Sprint',
        // A text property (`TASK_COLUMN_WIDTHS.text`).
        defaultWidth: 176,
        minWidth: 96,
        maxWidth: 480,
        definition: SPRINT,
      },
      width: 200,
      sized: true,
    },
  ]);
});

it("clamps a custom column's width to the limits of its property's type", () => {
  const { columns, state } = setup({ columns: [{ id: 'property:effort' }] });

  // Effort is a number: 64px to 160px (`TASK_COLUMN_WIDTHS.number`).
  columns.setWidth('property:effort', 5000);
  expect(state.columns).toEqual([{ id: 'property:effort', width: 160 }]);

  columns.setWidth('property:effort', 20);
  expect(state.columns).toEqual([{ id: 'property:effort', width: 64 }]);
});

it('offers the built-in columns, then the custom properties a row does not draw, by name', () => {
  const { columns } = setup();

  expect(availableIds(columns)).toEqual([
    ...OFFERED_ORDER,
    'property:effort',
    'property:sprint',
  ]);

  columns.toggle('property:effort');

  expect(shownIds(columns)).toEqual([...DEFAULT_ORDER, 'property:effort']);
});
