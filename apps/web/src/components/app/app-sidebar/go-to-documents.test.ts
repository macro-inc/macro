import { createRoutedSplitLayoutWithRouter } from '@components/app/split-layout/tests/fixtures';
import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { buildSidebarLinks, navigateToSidebarView } from './sidebar';

vi.mock('@components/app/split-layout/componentRegistry', () => ({
  resolveComponent: () => ({ element: () => null, initialMeta: {} }),
}));
vi.mock('@core/constant/allBlocks', () => ({
  isBlockAlias: () => false,
  resolveBlockAlias: (type: string) => type,
}));

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
});

function setup(url: string) {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;
    const orchestrator = {
      isBlockMounted: () => false,
      createBlockInstance: vi.fn(),
    } as unknown as BlockOrchestrator;
    return createRoutedSplitLayoutWithRouter(orchestrator, url);
  });
}

/** Runs the g then d link the way its hotkey does. */
function goToDocuments(manager: ReturnType<typeof setup>['manager']): void {
  const link = buildSidebarLinks(false, false, false, false, false, true).find(
    (item) => [item.hotkey].flat().includes('d')
  );
  if (!link) throw new Error('No go-to link on d');
  navigateToSidebarView({
    viewId: link.id,
    params: link.params,
    search: link.search,
    shiftKey: false,
    openWithSplit: manager.openWithSplit,
  });
}

describe('g then d', () => {
  // Drive's selection is URL-owned: the filter has to be in the route, where
  // it survives a view resume and a Drive that is already open.
  it.each(['/home', '/drive'])(
    'opens Drive filtered to markdown documents from %s',
    async (url) => {
      const { router, manager } = setup(url);
      goToDocuments(manager);
      await router.settled();

      const entry = router.entry(router.panes()[0]!);
      expect(entry?.location.route.matches.at(-1)?.id).toBe('drive');
      expect(entry?.location.search?.drive).toEqual({
        type: ['doc-markdown'],
      });
    }
  );
});
