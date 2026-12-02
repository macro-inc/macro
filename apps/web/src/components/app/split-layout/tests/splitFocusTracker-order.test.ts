import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import type { SplitId } from '../layoutManager';
import { createSplitFocusTracker } from '../splitFocusTracker';
import { createRoutedSplitLayout } from './fixtures';

/**
 * The focus the tracker sees, set by hand: in the app its effects can run
 * long after focus moved while a new split renders, so a test sets when focus
 * moved and when the tracker hears of it separately.
 */
const focus = vi.hoisted(() => ({
  changedAt: 0,
  set: (_element: Element | null) => {},
}));
vi.mock('@app/signal/focus', async () => {
  const { createSignal } = await import('solid-js');
  const [element, setElement] = createSignal<Element | null>(null);
  focus.set = (next) => setElement(next);
  return {
    activeElement: element,
    lastFocusChangeAt: () => focus.changedAt,
  };
});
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
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** Past the tracker's 40ms activation debounce. */
const SETTLE_MS = 50;
/** How late the tracker's effects ran on dev while a new split rendered. */
const LATE_MS = 250;

function createPanel(): HTMLDivElement {
  const panel = document.createElement('div');
  panel.tabIndex = -1;
  document.body.appendChild(panel);
  return panel;
}

/** Two splits, a row in the first, and the first split active. */
function mountTwoSplits() {
  const view = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    const manager = createRoutedSplitLayout(
      {
        isBlockMounted: vi.fn(() => false),
        createBlockInstance: vi.fn((_type, id) => ({
          node: { type: 'mock-node', id },
          detach: vi.fn(),
          dispose: vi.fn(),
        })),
      } as unknown as BlockOrchestrator,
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
    const [first, second] = manager.splits();
    const row = document.createElement('div');
    row.tabIndex = -1;
    panelRefs.get(first.id)?.append(row);
    return {
      manager,
      row,
      firstId: first.id,
      secondId: second.id,
      secondPanel: panelRefs.get(second.id)!,
    };
  });
  view.manager.activateSplit(view.firstId);
  vi.advanceTimersByTime(SETTLE_MS);
  return view;
}

it('keeps a new split active when the press that opened it is seen late', () => {
  const view = mountTwoSplits();

  // The press focuses the row; then the open activates the other split.
  focus.changedAt = performance.now() - 1;
  view.manager.activateSplit(view.secondId);
  // The tracker hears of the row's focus long after.
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('still activates the split focus moves into well after an activation', () => {
  const view = mountTwoSplits();
  view.manager.activateSplit(view.secondId);

  // The person moves into the first split a moment later.
  focus.changedAt = view.manager.lastActivatedAt() + 200;
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});

it('keeps the new split active when its own focus is seen late too', () => {
  const view = mountTwoSplits();

  focus.changedAt = performance.now() - 1;
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  // The new split takes focus before the row's change is acted on.
  focus.changedAt = performance.now() + 1;
  focus.set(view.secondPanel);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('keeps the activated split when a menu hands focus back just after', () => {
  const view = mountTwoSplits();
  view.manager.activateSplit(view.secondId);

  // A menu that asked for the open returns focus to its trigger in the
  // first split as it closes.
  focus.changedAt = view.manager.lastActivatedAt() + 10;
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('keeps the activated split when focus and activation share a timestamp', () => {
  const view = mountTwoSplits();
  view.manager.activateSplit(view.secondId);

  focus.changedAt = view.manager.lastActivatedAt();
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});
