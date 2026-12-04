import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

const ARTIFACT = 'artifact-1';
const [artifactLoaded, setArtifactLoaded] = createSignal(true);

vi.mock('@app/features/agent-cards/components/item-card', () => ({
  ItemCard: (props: { item: { type: string; id: string } }) => (
    <p>{[props.item.type, props.item.id].join(' ')}</p>
  ),
}));
vi.mock('@queries/preview', () => ({
  isAccessiblePreviewItem: (item: { loading?: boolean }) => !item.loading,
  useItemPreview: (entity: () => { id: string }) => [
    () =>
      artifactLoaded()
        ? {
            id: entity().id,
            type: 'document',
            access: 'access',
            fileType: entity().id === ARTIFACT ? 'artifact' : 'md',
          }
        : { loading: true, id: entity().id, type: 'document' },
  ],
}));
vi.mock('@app/features/block-artifact/queries/artifact', () => ({
  useArtifact: () => ({
    isPending: false,
    isSuccess: true,
    data: { databaseId: 'db-1' },
  }),
}));
vi.mock('@app/features/block-artifact/queries/refresh', () => ({
  useRefreshes: () => ({ isPending: false, isSuccess: true, data: {} }),
  refreshRoutineIds: () => ['refresh-routine'],
}));
vi.mock('@app/features/routines/queries/routines', () => ({
  useRoutineQuery: (id: () => string) => ({
    isPending: false,
    isSuccess: true,
    data: {
      task: {
        steps: [
          {
            type: 'code',
            title: 'Sync',
            source:
              id() === 'feeding-routine'
                ? `macro.artifacts.byId('${ARTIFACT}').database()`
                : 'return 1',
          },
        ],
      },
    },
  }),
}));

import { Cards } from './Cards';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  setArtifactLoaded(true);
});

const shown = (view: ReturnType<typeof render>) =>
  view.queryAllByRole('paragraph').map((card) => card.textContent);

it('shows one card per item, in order', () => {
  const view = render(() => (
    <Cards
      items={[
        { type: 'document', id: 'doc-1' },
        { type: 'routine', id: 'routine-1' },
      ]}
    />
  ));
  expect(shown(view)).toEqual(['document doc-1', 'routine routine-1']);
});

it('leaves items past six to a list', () => {
  const items = Array.from({ length: 8 }, (_, index) => ({
    type: 'document' as const,
    id: `doc-${index}`,
  }));
  const view = render(() => <Cards title="Docs" items={items} />);
  expect(view.getAllByRole('paragraph')).toHaveLength(6);
  expect(view.getByRole('region', { name: 'Docs' })).toBeTruthy();
});

it('shows an artifact alone, without its database and the routines that feed it', () => {
  const view = render(() => (
    <Cards
      items={[
        { type: 'document', id: ARTIFACT },
        { type: 'database', id: 'db-1' },
        { type: 'routine', id: 'refresh-routine' },
        { type: 'routine', id: 'feeding-routine' },
        { type: 'routine', id: 'unrelated' },
      ]}
    />
  ));
  expect(shown(view)).toEqual([`document ${ARTIFACT}`, 'routine unrelated']);
});

it('never shows a database card it would take back once the artifact loads', () => {
  setArtifactLoaded(false);
  const view = render(() => (
    <Cards
      items={[
        { type: 'document', id: ARTIFACT },
        { type: 'database', id: 'db-1' },
      ]}
    />
  ));
  expect(shown(view)).toEqual([`document ${ARTIFACT}`]);

  setArtifactLoaded(true);
  expect(shown(view)).toEqual([`document ${ARTIFACT}`]);
});

it('shows the cards it held back once a document never loads', () => {
  vi.useFakeTimers();
  setArtifactLoaded(false);
  const view = render(() => (
    <Cards
      items={[
        { type: 'document', id: 'doc-1' },
        { type: 'routine', id: 'unrelated' },
      ]}
    />
  ));
  expect(shown(view)).toEqual(['document doc-1']);

  vi.advanceTimersByTime(3500);
  expect(shown(view)).toEqual(['document doc-1', 'routine unrelated']);
});
