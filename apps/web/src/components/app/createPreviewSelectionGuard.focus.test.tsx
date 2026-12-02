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

let dispose: (() => void) | undefined;

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(toast.alert).mockClear();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** Past the split focus tracker's 40ms debounce. */
const SETTLE_MS = 50;
/** Long enough that no earlier activation still holds the tracker back. */
const IDLE_MS = 1000;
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
/**
 * The person presses the row: the browser sends the press, then focuses
 * what was pressed. Only focus that follows a press or key takes activation.
 */
function pressAndFocus(row: HTMLElement) {
  row.dispatchEvent(
    new MouseEvent('pointerdown', { bubbles: true, button: 0 })
  );
  row.focus();
}

function mountListBesideDocument() {
  const view = createRoot((disposeRoot) => {
    dispose = disposeRoot;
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

    const row = document.createElement('div');
    row.tabIndex = -1;
    panelRefs.get(list.id)?.append(row);
    return {
      manager,
      guard,
      row,
      listId: list.id,
      holderPanel: panelRefs.get(holder.id)!,
      holderId: holder.id,
    };
  });
  // The second split opened last, so it starts active and focused.
  vi.advanceTimersByTime(IDLE_MS);
  return view;
}

type View = ReturnType<typeof mountListBesideDocument>;

const yieldPaths = [
  [
    'a view the guard finds',
    (view: View) =>
      expect(view.guard.canSelect(DOCUMENT, 'navigate', { focus: true })).toBe(
        false
      ),
  ],
  [
    'a holder the host found',
    (view: View) =>
      view.guard.bringForward(() => view.manager.activateSplit(view.holderId), {
        focus: true,
      }),
  ],
] as const;

it.each(yieldPaths)(
  'keeps the split already showing an item active and focused after a click, for %s',
  (_path, open) => {
    const view = mountListBesideDocument();
    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(document.activeElement).toBe(view.holderPanel);

    // The press focuses the list before its click asks for the item.
    pressAndFocus(view.row);
    open(view);
    vi.advanceTimersByTime(SETTLE_MS);

    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(view.holderPanel.contains(document.activeElement)).toBe(true);
  }
);

it.each(yieldPaths)(
  'moves activation and focus from the list to the split showing an item, for %s',
  (_path, open) => {
    const view = mountListBesideDocument();
    pressAndFocus(view.row);
    vi.advanceTimersByTime(IDLE_MS);
    expect(view.manager.activeSplitId()).toBe(view.listId);

    open(view);
    vi.advanceTimersByTime(SETTLE_MS);

    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(view.holderPanel.contains(document.activeElement)).toBe(true);
  }
);

it('leaves focus in the list when a preview following the keyboard yields', () => {
  const view = mountListBesideDocument();
  pressAndFocus(view.row);
  vi.advanceTimersByTime(IDLE_MS);

  expect(view.guard.canSelect(DOCUMENT)).toBe(false);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.holderId);
  expect(document.activeElement).toBe(view.row);
});

const keepActivePaths = [
  [
    'a view the guard finds',
    (view: View) =>
      expect(
        view.guard.canSelect(DOCUMENT, 'navigate', { keepActive: true })
      ).toBe(false),
  ],
  [
    'a holder the host found',
    (view: View) =>
      view.guard.bringForward(() => view.manager.activateSplit(view.holderId), {
        keepActive: true,
      }),
  ],
] as const;

it.each(keepActivePaths)(
  'keeps the list active and focused when a yield asks to keep it, for %s',
  (_path, open) => {
    const view = mountListBesideDocument();
    pressAndFocus(view.row);
    vi.advanceTimersByTime(IDLE_MS);
    expect(view.manager.activeSplitId()).toBe(view.listId);

    open(view);
    vi.advanceTimersByTime(SETTLE_MS);

    expect(view.manager.activeSplitId()).toBe(view.listId);
    expect(document.activeElement).toBe(view.row);
  }
);

it('still says the item is open elsewhere when a yield keeps the list active', () => {
  const view = mountListBesideDocument();
  pressAndFocus(view.row);
  vi.advanceTimersByTime(IDLE_MS);

  view.guard.canSelect(DOCUMENT, 'navigate', { keepActive: true });

  expect(toast.alert).toHaveBeenCalledWith('Content already open');
});
