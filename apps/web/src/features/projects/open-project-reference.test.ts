import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectReference } from './core/project-reference';
import { createProjectReferenceNavigation } from './open-project-reference';

const fixtures = vi.hoisted(() => ({
  openWithSplit: vi.fn(),
  goToLocationFromParams: vi.fn(async () => {}),
  getBlockHandle: vi.fn(),
}));

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: fixtures.openWithSplit }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalBlockOrchestrator: () => ({
    getBlockHandle: fixtures.getBlockHandle,
  }),
}));

afterEach(() => {
  fixtures.openWithSplit.mockReset();
  fixtures.goToLocationFromParams.mockClear();
  fixtures.getBlockHandle.mockReset();
});

const shotList: ProjectReference = {
  kind: 'database_row',
  rowId: 'row-shot-list',
  databaseId: 'database-production',
  tableId: 'table-shots',
  containerName: 'Production tracker',
  title: 'Shot list',
};

function navigation() {
  return createRoot(() => createProjectReferenceNavigation());
}

it.each([
  ['in place', false],
  ['in a new split', true],
])(
  'opens a database row %s at the row, once its database has mounted',
  async (_, newSplit) => {
    fixtures.getBlockHandle.mockResolvedValue({
      goToLocationFromParams: fixtures.goToLocationFromParams,
    });
    navigation()(shotList, newSplit);

    expect(fixtures.openWithSplit).toHaveBeenCalledExactlyOnceWith(
      { type: 'database', id: 'database-production' },
      { preferNewSplit: newSplit }
    );
    await vi.waitFor(() =>
      expect(fixtures.goToLocationFromParams).toHaveBeenCalledExactlyOnceWith({
        tableId: 'table-shots',
        rowId: 'row-shot-list',
      })
    );
    expect(fixtures.getBlockHandle).toHaveBeenCalledWith(
      'database-production',
      'database'
    );
  }
);

it('still opens the database when it never mounts to take the row', async () => {
  fixtures.getBlockHandle.mockResolvedValue(undefined);
  navigation()(shotList, false);

  expect(fixtures.openWithSplit).toHaveBeenCalledOnce();
  await vi.waitFor(() => expect(fixtures.getBlockHandle).toHaveBeenCalled());
  expect(fixtures.goToLocationFromParams).not.toHaveBeenCalled();
});
