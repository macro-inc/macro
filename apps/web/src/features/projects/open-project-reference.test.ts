import { databaseDetailSearchCodec } from '@app/features/block-database/database-route';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectReference } from './core/project-reference';
import { createProjectReferenceNavigation } from './open-project-reference';

const fixtures = vi.hoisted(() => ({ openWithSplit: vi.fn() }));

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: fixtures.openWithSplit }),
}));

afterEach(() => fixtures.openWithSplit.mockReset());

const shotList: ProjectReference = {
  kind: 'database_row',
  rowId: 'row-shot-list',
  databaseId: 'database-production',
  tableId: 'table-shots',
  containerName: 'Production tracker',
  title: 'Shot list',
};

it.each([
  ['in place', false],
  ['in a new split', true],
])(
  'opens a database row %s at the row, through the database route',
  async (_, newSplit) => {
    createRoot(() => createProjectReferenceNavigation())(shotList, newSplit);

    await vi.waitFor(() =>
      expect(fixtures.openWithSplit).toHaveBeenCalledOnce()
    );
    const [content, options] = fixtures.openWithSplit.mock.calls[0]!;
    expect(content).toEqual({ type: 'database', id: 'database-production' });
    expect(options.preferNewSplit).toBe(newSplit);
    expect(
      databaseDetailSearchCodec.parse(options.search['database-detail']).value
    ).toEqual({ tableId: 'table-shots', viewId: '', rowId: 'row-shot-list' });
  }
);
