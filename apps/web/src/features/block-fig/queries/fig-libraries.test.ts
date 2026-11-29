import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';

const soup = vi.hoisted(() => ({ options: [] as unknown[] }));
vi.mock('@queries/soup/items', () => ({
  QUICK_ACCESS_FEED_OPTIONS: { ignoresNotifications: true },
  useSoupItemsQuery: (_input: unknown, options?: () => unknown) => {
    soup.options.push(options?.());
    return { isPending: true };
  },
}));

const { FIG_LIBRARY_DESIGNS_INPUT, useFigLibrarySource } = await import(
  './fig-libraries'
);
const { firstPageRecord, recordedFirstPage } = await import(
  '@queries/soup/graphql/first-page-golden'
);

it('sends the first page and input key library designs sent before', () => {
  expect(firstPageRecord(FIG_LIBRARY_DESIGNS_INPUT, 'preview')).toEqual(
    recordedFirstPage('fig.library-designs')
  );
});

it('lists library designs without notifications, which it never shows', () => {
  createRoot((dispose) => {
    useFigLibrarySource('doc-1');
    dispose();
  });
  expect(soup.options).toEqual([
    { ignoresNotifications: true, staleTime: 60_000 },
  ]);
});
