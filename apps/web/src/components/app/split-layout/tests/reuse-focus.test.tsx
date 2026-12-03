import { mountGlobalFocusListener } from '@app/signal/focus';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import type { SplitId, SplitManager } from '../layoutManager';
import { createSplitFocusTracker } from '../splitFocusTracker';
import { createRoutedSplitLayout } from './fixtures';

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
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: vi.fn(() => false),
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
  vi.mocked(isTouchDevice).mockReturnValue(false);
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
const DOCUMENT = { type: 'md', id: 'doc' } as const;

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

/**
 * A list in the first split with keyboard focus on one of its rows, and the
 * document open in the second split.
 */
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
    manager.registerOpenViews(() => [
      {
        owner: 'holder-preview',
        content: DOCUMENT,
        activate: () => manager.activateSplit(holder.id),
        split: holder.id,
      },
    ]);
    const row = document.createElement('div');
    row.tabIndex = -1;
    panelRefs.get(list.id)?.append(row);
    return {
      manager: manager as SplitManager,
      row,
      listId: list.id,
      holderId: holder.id,
      holderPanel: panelRefs.get(holder.id)!,
    };
  });
  // The second split opened last, so it starts active; the press on the row
  // then gives the list focus and activation.
  vi.advanceTimersByTime(IDLE_MS);
  pressAndFocus(view.row);
  vi.advanceTimersByTime(IDLE_MS);
  expect(view.manager.activeSplitId()).toBe(view.listId);
  return view;
}

type View = ReturnType<typeof mountListBesideDocument>;

const reusePaths = [
  [
    'a shift-click on its row',
    (view: View) =>
      expect(
        view.manager.openWithSplit(DOCUMENT, {
          activate: true,
          preferNewSplit: true,
        }).status
      ).toBe('reused'),
  ],
  [
    'a plain open',
    (view: View) =>
      expect(view.manager.openWithSplit(DOCUMENT).status).toBe('reused'),
  ],
  [
    'a row that opens on mousedown',
    (view: View) => {
      view.manager.openWithSplit(DOCUMENT, { activate: true });
      // The browser focuses the pressed row once the mousedown handler returns.
      view.row.focus();
    },
  ],
  [
    'a new split asked for it',
    (view: View) =>
      view.manager.createNewSplit({
        content: DOCUMENT,
        activate: true,
        referredFrom: null,
      }),
  ],
] as const;

it.each(reusePaths)(
  'gives the split already showing an item the keyboard, for %s',
  (_path, open) => {
    const view = mountListBesideDocument();

    open(view);
    vi.advanceTimersByTime(SETTLE_MS);

    expect(view.manager.activeSplitId()).toBe(view.holderId);
    expect(view.holderPanel.contains(document.activeElement)).toBe(true);
  }
);

it('leaves the list active and focused for an open that asks not to activate', () => {
  const view = mountListBesideDocument();

  view.manager.openWithSplit(DOCUMENT, {
    activate: false,
    preferNewSplit: true,
  });
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.listId);
  expect(document.activeElement).toBe(view.row);
});

it('brings the split up without moving focus on a touch device', () => {
  const view = mountListBesideDocument();
  vi.mocked(isTouchDevice).mockReturnValue(true);

  view.manager.openWithSplit(DOCUMENT, {
    activate: true,
    preferNewSplit: true,
  });
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.holderId);
  expect(document.activeElement).toBe(view.row);
});
