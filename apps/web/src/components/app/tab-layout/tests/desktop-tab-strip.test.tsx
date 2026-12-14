import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type PaneId,
} from '@app/lib/split-router';
import {
  appRoutes,
  createTestPolicy,
} from '@app/lib/split-router/tests/fixtures';
import { setGlobalTabManager } from '@app/signal/tabLayout';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DesktopTabStrip } from '../DesktopTabStrip';
import { createTabManager, type TabManager } from '../tab-manager';

let dispose: (() => void) | undefined;
const scrollIntoView = Element.prototype.scrollIntoView;

beforeEach(() => {
  // jsdom has no layout; the strip scrolls its active tab into view.
  Element.prototype.scrollIntoView = () => {};
});

afterEach(() => {
  Element.prototype.scrollIntoView = scrollIntoView;
  cleanup();
  setGlobalTabManager(undefined);
  dispose?.();
  dispose = undefined;
});

/** Three tabs, the first active, rendered in the strip. */
function setup() {
  let created = 0;
  const tabManager = createRoot((disposeRoot) => {
    const router = createSplitRouter({
      routes: appRoutes,
      history: createMemoryHistory('/app/home'),
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createTestPolicy().policy,
      createPaneId: () => `pane-${++created}` as PaneId,
    });
    const tabManager = createTabManager({
      router,
      manager: {
        tabTitle: () => undefined,
        activeSplitId: () => undefined,
        getSplit: () => undefined,
        splits: () => [],
        activateSplit: () => {},
      },
      userId: `user-${Math.random()}`,
    });
    dispose = () => {
      router.dispose();
      disposeRoot();
    };
    return tabManager;
  });
  tabManager.newTab({ activate: false });
  tabManager.newTab({ activate: false });
  setGlobalTabManager(tabManager);
  render(() => <DesktopTabStrip />);
  return { tabManager, tabs: () => screen.getAllByRole('tab') };
}

function activeIndex(tabManager: TabManager) {
  return tabManager
    .tabs()
    .findIndex((tab) => tab.id === tabManager.activeTabId());
}

describe('DesktopTabStrip keyboard', () => {
  it('makes only the active tab a Tab stop', () => {
    const { tabs } = setup();

    expect(tabs().map((tab) => tab.tabIndex)).toEqual([0, -1, -1]);
  });

  it('moves focus with the arrows, Home and End without switching tabs', () => {
    const { tabManager, tabs } = setup();
    tabs()[0]!.focus();

    fireEvent.keyDown(tabs()[0]!, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tabs()[1]);

    fireEvent.keyDown(tabs()[1]!, { key: 'End' });
    expect(document.activeElement).toBe(tabs()[2]);

    fireEvent.keyDown(tabs()[2]!, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tabs()[0]);

    fireEvent.keyDown(tabs()[0]!, { key: 'ArrowLeft' });
    expect(document.activeElement).toBe(tabs()[2]);

    fireEvent.keyDown(tabs()[2]!, { key: 'Home' });
    expect(document.activeElement).toBe(tabs()[0]);

    expect(activeIndex(tabManager)).toBe(0);
  });

  it('switches to the focused tab on Enter', async () => {
    const { tabManager, tabs } = setup();
    tabs()[0]!.focus();
    fireEvent.keyDown(tabs()[0]!, { key: 'ArrowRight' });

    fireEvent.keyDown(tabs()[1]!, { key: 'Enter' });

    await vi.waitFor(() => expect(activeIndex(tabManager)).toBe(1));
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([-1, 0, -1]);
  });

  it('starts renaming the focused tab on F2', () => {
    const { tabs } = setup();
    tabs()[0]!.focus();

    fireEvent.keyDown(tabs()[0]!, { key: 'F2' });

    const field = screen.getByRole('textbox');
    expect(tabs()[0]!.contains(field)).toBe(true);
    expect(document.activeElement).toBe(field);
  });

  it('leaves keys typed in the name field to the field', () => {
    const { tabs } = setup();
    tabs()[0]!.focus();
    fireEvent.keyDown(tabs()[0]!, { key: 'F2' });
    const field = screen.getByRole('textbox');

    fireEvent.keyDown(field, { key: 'ArrowRight' });

    expect(document.activeElement).toBe(field);
  });
});

describe('DesktopTabStrip drag reorder', () => {
  beforeEach(() => {
    // jsdom has no layout: lay the tabs out 100px apart in strip order.
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
      function (this: Element) {
        const index = screen.queryAllByRole('tab').indexOf(this as HTMLElement);
        return new DOMRect(Math.max(index, 0) * 100, 0, 96, 32);
      }
    );
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  function drag(from: HTMLElement, toX: number) {
    fireEvent.mouseDown(from, { button: 0, clientX: 20, clientY: 16 });
    fireEvent.mouseMove(document, { clientX: toX, clientY: 16 });
    fireEvent.mouseUp(document, { button: 0, clientX: toX, clientY: 16 });
  }

  it('moves a dragged tab to where it is dropped', () => {
    const { tabManager, tabs } = setup();
    const ids = tabManager.tabs().map((tab) => tab.id);

    drag(tabs()[0]!, 230);

    expect(tabManager.tabs().map((tab) => tab.id)).toEqual([
      ids[1],
      ids[2],
      ids[0],
    ]);
    expect(activeIndex(tabManager)).toBe(2);
  });

  it('does not drag the tab from inside its name field', () => {
    const { tabManager, tabs } = setup();
    const ids = tabManager.tabs().map((tab) => tab.id);
    tabs()[0]!.focus();
    fireEvent.keyDown(tabs()[0]!, { key: 'F2' });

    drag(screen.getByRole('textbox'), 230);

    expect(tabManager.tabs().map((tab) => tab.id)).toEqual(ids);
  });
});
