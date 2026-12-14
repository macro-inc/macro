import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type PaneId,
  type SplitRouter,
} from '@app/lib/split-router';
import {
  appRoutes,
  createTestPolicy,
} from '@app/lib/split-router/tests/fixtures';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { NO_SPLITS_TAB_HOST } from '../DesktopTabsController';
import { createTabManager } from '../tab-manager';

function setup(url: string) {
  let created = 0;
  return createRoot((dispose) => {
    const router = createSplitRouter({
      routes: appRoutes,
      history: createMemoryHistory(url),
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createTestPolicy().policy,
      createPaneId: () => `pane-${++created}` as PaneId,
    });
    const tabManager = createTabManager({
      router,
      manager: NO_SPLITS_TAB_HOST,
      userId: `user-${crypto.randomUUID()}`,
    });
    return {
      router,
      tabManager,
      dispose: () => {
        router.dispose();
        dispose();
      },
    };
  });
}

async function flush(router: SplitRouter) {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await router.settled();
  await new Promise((resolve) => setTimeout(resolve, 0));
}

const routeIds = (router: SplitRouter) =>
  router.panes().map((pane) =>
    router
      .entry(pane)
      ?.location.route.matches.map((match) => match.id)
      .filter((id) => id !== 'app')
  );

let cleanup: (() => void) | undefined;
afterEach(() => {
  cleanup?.();
  cleanup = undefined;
});

describe('reopening closed tabs', () => {
  it('reopens a closed active tab at its old position with its layout', async () => {
    const context = setup('/mail/t1');
    cleanup = context.dispose;
    const { router, tabManager } = context;
    tabManager.newTab();
    await flush(router);
    await router.navigatePane(router.panes()[0]!, '/drive');
    await flush(router);
    tabManager.newTab();
    await flush(router);

    // Close the middle (drive) tab while it is active.
    tabManager.activateTab(tabManager.tabs()[1]!.id);
    await flush(router);
    tabManager.closeTab(tabManager.activeTabId());
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(2);

    tabManager.reopenClosedTab();
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(3);
    expect(tabManager.activeTabId()).toBe(tabManager.tabs()[1]!.id);
    expect(routeIds(router)).toEqual([['drive']]);
  });

  it('walks back through closes, background tabs included, then stops', async () => {
    const context = setup('/mail/t1');
    cleanup = context.dispose;
    const { router, tabManager } = context;
    const [first] = tabManager.tabs();
    tabManager.newTab();
    await flush(router);
    tabManager.newTab();
    await flush(router);

    // Close the first tab in the background, then the active one.
    tabManager.closeTab(first!.id);
    tabManager.closeTab(tabManager.activeTabId());
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(1);

    tabManager.reopenClosedTab();
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(2);
    expect(routeIds(router)).toEqual([['home']]);

    tabManager.reopenClosedTab();
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(3);
    expect(tabManager.activeTabId()).toBe(tabManager.tabs()[0]!.id);
    expect(routeIds(router)).toEqual([['mail', 'mail-thread']]);

    tabManager.reopenClosedTab();
    await flush(router);
    expect(tabManager.tabs()).toHaveLength(3);
  });
});
