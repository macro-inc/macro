import { mountGlobalFocusListener } from '@app/signal/focus';
import { toast } from '@core/component/Toast/Toast';
import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import {
  createPreviewSelectionGuard,
  type PreviewSelectionGuard,
} from './createPreviewSelectionGuard';
import type { PreviewBlockTarget } from './previewTarget';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from './split-layout/context';
import type { SplitId, SplitManager } from './split-layout/layoutManager';
import { createSplitFocusTracker } from './split-layout/splitFocusTracker';
import { createRoutedSplitLayout } from './split-layout/tests/fixtures';

vi.mock('@core/component/Toast/Toast', () => ({ toast: { alert: vi.fn() } }));
vi.mock('./split-layout/componentRegistry', () => ({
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

beforeAll(() => {
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => true,
    }),
  });
});

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(toast.alert).mockClear();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** Past the split focus tracker's 40ms debounce. */
const SETTLE_MS = 50;
const DOCUMENT: PreviewBlockTarget = {
  blockType: 'md',
  blockId: 'doc',
  aliasContext: undefined,
};

function createMockOrchestrator(): BlockOrchestrator {
  return {
    isBlockMounted: vi.fn(() => false),
    createBlockInstance: vi.fn((_type, id) => ({
      node: { type: 'mock-node', id },
      detach: vi.fn(),
      dispose: vi.fn(),
    })),
  } as unknown as BlockOrchestrator;
}

function createPanel(): HTMLDivElement {
  const panel = document.createElement('div');
  panel.tabIndex = -1;
  document.body.appendChild(panel);
  return panel;
}

/** A list in the first split, with the document open in the second. */
function mountListBesideDocument() {
  const view = createRoot((dispose) => {
    mountGlobalFocusListener();
    const manager = createRoutedSplitLayout(
      createMockOrchestrator(),
      '/home/~/channels'
    );
    const panelRefs = new Map<SplitId, HTMLDivElement>(
      manager.splits().map((split) => [split.id, createPanel()])
    );
    createSplitFocusTracker({
      splitManager: manager,
      panelRefs,
      splits: manager.splits,
    });
    const [list, holder] = manager.splits();
    // The second split shows the document in its own inline preview.
    manager.registerOpenViews(() => [
      {
        owner: 'holder-preview',
        content: { type: DOCUMENT.blockType, id: DOCUMENT.blockId },
        activate: () => manager.activateSplit(holder.id),
        split: holder.id,
      },
    ]);

    let guard!: PreviewSelectionGuard;
    function ListPreview() {
      guard = createPreviewSelectionGuard();
      return null;
    }
    <SplitLayoutContext.Provider value={{ manager: manager as SplitManager }}>
      <SplitPanelContext.Provider
        value={{ handle: manager.getSplit(list.id) } as SplitPanelContextType}
      >
        <ListPreview />
      </SplitPanelContext.Provider>
    </SplitLayoutContext.Provider>;

    return {
      dispose,
      manager,
      guard,
      listPanel: panelRefs.get(list.id)!,
      holderPanel: panelRefs.get(holder.id)!,
      holderId: holder.id,
    };
  });
  // The second split was opened last, so it starts active and focused.
  vi.advanceTimersByTime(SETTLE_MS);
  return view;
}

it.each([
  [
    'a view the guard finds',
    (view: ReturnType<typeof mountListBesideDocument>) =>
      expect(view.guard.canSelect(DOCUMENT)).toBe(false),
  ],
  [
    'a holder the host found',
    (view: ReturnType<typeof mountListBesideDocument>) =>
      view.guard.bringForward(() => view.manager.activateSplit(view.holderId)),
  ],
])(
  'leaves the split already showing an item active and focused, for %s',
  (_case, yieldToHolder) => {
    const view = mountListBesideDocument();
    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(document.activeElement).toBe(view.holderPanel);

    // Pressing a row focuses the list before its click asks for the item.
    const row = document.createElement('div');
    row.tabIndex = -1;
    view.listPanel.append(row);
    row.focus();
    yieldToHolder(view);
    vi.advanceTimersByTime(SETTLE_MS);

    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(view.holderPanel.contains(document.activeElement)).toBe(true);
    view.dispose();
  }
);
