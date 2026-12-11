import { expect, it } from 'vitest';
import {
  type ColumnLayout,
  type ColumnSpec,
  columnLayoutSchema,
  resolveColumnLayout,
  withColumnHidden,
  withColumnMoved,
  withColumnShown,
  withColumnWidth,
} from './column-layout';

const NAME: ColumnSpec = {
  id: 'name',
  label: 'Name',
  defaultWidth: 200,
  minWidth: 80,
};
const OWNER: ColumnSpec = {
  id: 'owner',
  label: 'Owner',
  defaultWidth: 120,
  minWidth: 64,
};
const DUE: ColumnSpec = {
  id: 'due',
  label: 'Due',
  defaultWidth: 100,
  minWidth: 64,
};
const AVAILABLE = [NAME, OWNER, DUE];
const DEFAULT_IDS = ['name', 'owner'];

it('draws the default columns at their default widths while there is no layout', () => {
  expect(resolveColumnLayout(undefined, AVAILABLE, DEFAULT_IDS)).toEqual([
    { spec: NAME, width: 200, sized: false },
    { spec: OWNER, width: 120, sized: false },
  ]);
});

it('draws a layout in its own order and widths, and skips an id the host lacks', () => {
  const layout: ColumnLayout = [
    { id: 'due', width: 150 },
    { id: 'removed', width: 300 },
    { id: 'name' },
  ];

  expect(resolveColumnLayout(layout, AVAILABLE, DEFAULT_IDS)).toEqual([
    { spec: DUE, width: 150, sized: true },
    { spec: NAME, width: 200, sized: false },
  ]);
  expect(resolveColumnLayout(undefined, AVAILABLE, ['removed', 'due'])).toEqual(
    [{ spec: DUE, width: 100, sized: false }]
  );
});

it('shows a column last, and writes out the defaults on the first edit', () => {
  expect(withColumnShown(undefined, AVAILABLE, DEFAULT_IDS, 'due')).toEqual([
    { id: 'name' },
    { id: 'owner' },
    { id: 'due' },
  ]);
  expect(
    withColumnShown([{ id: 'due', width: 150 }], AVAILABLE, DEFAULT_IDS, 'name')
  ).toEqual([{ id: 'due', width: 150 }, { id: 'name' }]);
});

it('leaves the layout as it is when the column is shown already or not offered', () => {
  const layout: ColumnLayout = [{ id: 'name' }];

  expect(withColumnShown(layout, AVAILABLE, DEFAULT_IDS, 'name')).toEqual(
    layout
  );
  expect(withColumnShown(layout, AVAILABLE, DEFAULT_IDS, 'removed')).toEqual(
    layout
  );
});

it('hides a column and returns every column still shown', () => {
  expect(withColumnHidden(undefined, AVAILABLE, DEFAULT_IDS, 'name')).toEqual([
    { id: 'owner' },
  ]);
  expect(
    withColumnHidden(
      [{ id: 'due', width: 150 }, { id: 'name' }],
      AVAILABLE,
      DEFAULT_IDS,
      'due'
    )
  ).toEqual([{ id: 'name' }]);
});

it('clamps a width to the minimum of the column and to 960, in whole pixels', () => {
  expect(
    withColumnWidth(undefined, AVAILABLE, DEFAULT_IDS, 'owner', 10)
  ).toEqual([{ id: 'name' }, { id: 'owner', width: 64 }]);
  expect(
    withColumnWidth(undefined, AVAILABLE, DEFAULT_IDS, 'name', 5000)
  ).toEqual([{ id: 'name', width: 960 }, { id: 'owner' }]);
  expect(
    withColumnWidth([{ id: 'due' }], AVAILABLE, DEFAULT_IDS, 'due', 130.6)
  ).toEqual([{ id: 'due', width: 131 }]);
});

it('does not size a hidden column', () => {
  expect(
    withColumnWidth([{ id: 'name' }], AVAILABLE, DEFAULT_IDS, 'due', 130)
  ).toEqual([{ id: 'name' }]);
});

it('moves a column beside another and keeps each width', () => {
  expect(
    withColumnMoved(
      undefined,
      AVAILABLE,
      DEFAULT_IDS,
      'owner',
      'name',
      'before'
    )
  ).toEqual([{ id: 'owner' }, { id: 'name' }]);
  expect(
    withColumnMoved(
      [{ id: 'name', width: 240 }, { id: 'owner' }, { id: 'due' }],
      AVAILABLE,
      DEFAULT_IDS,
      'name',
      'due',
      'after'
    )
  ).toEqual([{ id: 'owner' }, { id: 'due' }, { id: 'name', width: 240 }]);
});

it('keeps a column the host lacks through every edit, so a late column is not lost', () => {
  const layout: ColumnLayout = [{ id: 'late', width: 300 }, { id: 'name' }];

  expect(withColumnShown(layout, AVAILABLE, DEFAULT_IDS, 'due')).toEqual([
    { id: 'late', width: 300 },
    { id: 'name' },
    { id: 'due' },
  ]);
  expect(withColumnWidth(layout, AVAILABLE, DEFAULT_IDS, 'name', 90)).toEqual([
    { id: 'late', width: 300 },
    { id: 'name', width: 90 },
  ]);
  expect(withColumnHidden(layout, AVAILABLE, DEFAULT_IDS, 'name')).toEqual([
    { id: 'late', width: 300 },
  ]);
});

it('drops the columns no longer offered when a full layout shows one more', () => {
  const stale: ColumnLayout = Array.from({ length: 40 }, (_, index) => ({
    id: `stale-${index}`,
  }));

  expect(withColumnShown(stale, AVAILABLE, DEFAULT_IDS, 'due')).toEqual([
    { id: 'due' },
  ]);
});

it('accepts a stored layout only within its limits', () => {
  const accepts = (layout: unknown) =>
    columnLayoutSchema.safeParse(layout).success;

  expect(accepts([{ id: 'name' }, { id: 'due', width: 32 }])).toBe(true);
  expect(accepts([{ id: 'name' }, { id: 'name' }])).toBe(false);
  expect(accepts([{ id: 'a'.repeat(129) }])).toBe(false);
  expect(accepts([{ id: 'name', width: 31 }])).toBe(false);
  expect(accepts([{ id: 'name', width: 961 }])).toBe(false);
  expect(accepts([{ id: 'name', width: 100.5 }])).toBe(false);
  expect(accepts([{ id: 'name', pinned: true }])).toBe(false);
  expect(
    accepts(Array.from({ length: 41 }, (_, index) => ({ id: `c${index}` })))
  ).toBe(false);
});
