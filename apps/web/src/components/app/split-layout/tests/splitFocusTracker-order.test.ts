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
  focus.set(null);
  focus.changedAt = 0;
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/**
 * A primary press, which the browser sends before it focuses what was
 * pressed. jsdom has no PointerEvent; the tracker reads only the button.
 */
function press(target: Element) {
  target.dispatchEvent(
    new MouseEvent('pointerdown', { bubbles: true, button: 0 })
  );
}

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

/** Splits for `url` (two by default), a row in the first, and the first active. */
function mountSplits(url = '/home/~/channels') {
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
      url
    );
    const panelRefs = new Map<SplitId, HTMLDivElement>(
      manager.splits().map((split) => [split.id, createPanel()])
    );
    createSplitFocusTracker({
      splitManager: manager,
      panelRefs,
      splits: manager.splits,
    });
    const [first, second, third] = manager.splits();
    const row = document.createElement('div');
    row.tabIndex = -1;
    panelRefs.get(first.id)?.append(row);
    return {
      manager,
      row,
      firstId: first.id,
      secondId: second.id,
      thirdId: third?.id,
      secondPanel: panelRefs.get(second.id)!,
    };
  });
  view.manager.activateSplit(view.firstId);
  vi.advanceTimersByTime(SETTLE_MS);
  return view;
}

it('keeps a new split active when the press that opened it is seen late', () => {
  const view = mountSplits();

  // The press focuses the row; then the open activates the other split.
  focus.changedAt = performance.now() - 1;
  view.manager.activateSplit(view.secondId);
  // The tracker hears of the row's focus long after.
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('still activates the split the person moves focus into after an activation', () => {
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  // A moment later the person tabs into the first split.
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }));
  focus.changedAt = performance.now() + 1;
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});

it('keeps the new split active when its own focus is seen late too', () => {
  const view = mountSplits();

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
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);

  // A menu that asked for the open returns focus to its trigger in the
  // first split as it closes.
  focus.changedAt = view.manager.lastActivatedAt() + 10;
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('keeps the activated split when focus and activation share a timestamp', () => {
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);

  focus.changedAt = view.manager.lastActivatedAt();
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('activates the split a press lands in when the open replaces the pressed row', () => {
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  // The press focuses the row; the open replaces it before that focus is
  // acted on, and focus falls to the page.
  press(view.row);
  view.row.focus();
  focus.changedAt = performance.now() + 30;
  focus.set(view.row);
  view.row.remove();
  focus.set(document.body);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});

it('activates the pressed split when only the lost focus is seen', () => {
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  press(view.row);
  view.row.focus();
  focus.changedAt = performance.now() + 30;
  view.row.remove();
  focus.set(document.body);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});

it('leaves the active split alone when focus is lost in it after a press elsewhere', () => {
  const view = mountSplits();
  const field = document.createElement('div');
  field.tabIndex = -1;
  view.secondPanel.append(field);
  view.manager.activateSplit(view.secondId);
  field.focus();
  vi.advanceTimersByTime(LATE_MS);

  // A press on a control that keeps focus where it is, such as a header's
  // next item; then a key removes what was focused in the active split.
  press(view.row);
  focus.changedAt = performance.now() + 30;
  field.remove();
  focus.set(document.body);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('leaves the active split alone when focus is lost long after a press', () => {
  const view = mountSplits();
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  press(view.row);
  view.row.focus();
  focus.changedAt = performance.now() + 2000;
  view.row.remove();
  focus.set(document.body);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('keeps the split an open activated after the press', () => {
  const view = mountSplits('/home/~/channels/~/tasks');
  const thirdId = view.thirdId;
  if (!thirdId) throw new Error('expected a third split');
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  // A Shift-click on the row opens its item in another split, then the row's
  // focus is lost.
  press(view.row);
  view.row.focus();
  vi.advanceTimersByTime(5);
  view.manager.activateSplit(thirdId);
  focus.changedAt = performance.now() + 30;
  view.row.remove();
  focus.set(document.body);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(thirdId);
});

it('keeps the new split active when the old list puts focus back on its row', () => {
  const view = mountSplits();
  // The press opens the row's item in the second split.
  press(view.row);
  vi.advanceTimersByTime(5);
  view.manager.activateSplit(view.secondId);

  // The list re-renders and puts focus back on its row, well past the settle
  // window, with no press or key since the activation.
  focus.changedAt = view.manager.lastActivatedAt() + 150;
  vi.advanceTimersByTime(LATE_MS);
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.secondId);
});

it('activates the split whose iframe takes focus, whose press it never hears', () => {
  const view = mountSplits();
  const frame = document.createElement('iframe');
  view.row.parentElement?.append(frame);
  view.manager.activateSplit(view.secondId);
  vi.advanceTimersByTime(LATE_MS);

  focus.changedAt = performance.now() + 1;
  focus.set(frame);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});

it('activates the split focus moves to once the active split has closed', () => {
  const view = mountSplits('/home/~/channels/~/tasks');
  const thirdId = view.thirdId;
  if (!thirdId) throw new Error('expected a third split');
  view.manager.activateSplit(thirdId);
  vi.advanceTimersByTime(LATE_MS);

  // Closed by the app, with no press or key from the person.
  view.manager.removeSplit(thirdId);
  vi.advanceTimersByTime(LATE_MS);
  focus.changedAt = performance.now() + 1;
  focus.set(view.row);
  vi.advanceTimersByTime(SETTLE_MS);

  expect(view.manager.activeSplitId()).toBe(view.firstId);
});
