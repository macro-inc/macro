import { layoutShape } from '@app/lib/split-router/panes/layout-tree';
import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createRoutedSplitLayoutWithRouter } from './fixtures';

vi.mock('../componentRegistry', () => ({
  resolveComponent: vi.fn((id: string, params: Record<string, string>) => ({
    type: 'mock-component',
    id,
    params,
  })),
}));

vi.mock('@core/constant/allBlocks', () => ({
  isBlockAlias: vi.fn(() => false),
  resolveBlockAlias: vi.fn((type: string) => type),
}));

function createMockOrchestrator(): BlockOrchestrator {
  return {
    isBlockMounted: vi.fn(() => false),
    createBlockInstance: vi.fn((_type, id, _splitId) => ({
      node: { type: 'mock-node', id },
      detach: vi.fn(),
      dispose: vi.fn(),
    })),
  } as unknown as BlockOrchestrator;
}

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
});

function setup(url: string, consumeSplitBelowIntent?: () => boolean) {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;

    return createRoutedSplitLayoutWithRouter(
      createMockOrchestrator(),
      url,
      false,
      consumeSplitBelowIntent
    );
  });
}

describe('opening a split beside another', () => {
  it('splits only the active stacked split, leaving the split above full width', async () => {
    // Home over Channels, with Channels active.
    const { manager, router } = setup('/home/~/channels?layout=c2pp');
    const [above, active] = manager.splits();
    manager.activateSplit(active!.id);

    manager.openWithSplit(
      { type: 'component', id: 'home' },
      {
        preferNewSplit: true,
        allowDuplicate: true,
        beside: { split: active!.id, side: 'right' },
      }
    );
    await router.settled();

    expect(layoutShape(router.layout()!)).toEqual({
      axis: 'column',
      children: ['pane', { axis: 'row', children: ['pane', 'pane'] }],
    });
    expect(manager.splits().map((split) => split.id)).toEqual([
      above!.id,
      active!.id,
      expect.any(String),
    ]);
  });
});

describe('opening a second shell view where it fits', () => {
  // Room for a split below Search, not for a column beside it.
  const area = { width: 600, height: 800, gutter: 6 };
  const search = { type: 'component', id: 'search' } as const;

  it('opens it below on an Option+Shift click when only a split below fits', async () => {
    const { manager, router } = setup('/home', () => true);
    manager.openWithSplit(search);
    await router.settled();
    manager.setTileArea(area);
    expect(manager.splits().map((split) => split.content.id)).toEqual([
      'search',
    ]);

    const result = manager.openWithSplit(search, {
      preferNewSplit: true,
      duplicateWhenRoom: true,
    });
    await router.settled();

    expect(result.status).toBe('opened');
    expect(layoutShape(router.layout()!)).toEqual({
      axis: 'column',
      children: ['pane', 'pane'],
    });
  });

  it('brings up the open one when no new column fits', async () => {
    const { manager, router } = setup('/home', () => false);
    manager.openWithSplit(search);
    await router.settled();
    manager.setTileArea(area);
    expect(manager.splits().map((split) => split.content.id)).toEqual([
      'search',
    ]);

    const result = manager.openWithSplit(search, {
      preferNewSplit: true,
      duplicateWhenRoom: true,
    });
    await router.settled();

    expect(result.status).toBe('reused');
    expect(manager.splits()).toHaveLength(1);
  });
});
