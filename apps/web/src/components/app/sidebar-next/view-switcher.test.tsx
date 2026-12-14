import 'fake-indexeddb/auto';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitContent,
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { queryClient } from '@queries/client';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { SidebarPrefsProvider } from './use-sidebar-prefs';
import { ViewSwitcher } from './view-switcher';

// The menu's scroll lock restores the page's scroll on close.
vi.stubGlobal('scrollTo', () => {});

afterEach(() => {
  cleanup();
  setGlobalSplitManager(undefined);
  document.body.removeAttribute('data-hotkey-scope');
  setActiveScope('global');
});

it("keeps the split's keys working after its view is switched in place", async () => {
  const [view, setView] = createSignal('tasks');
  const pressed: string[] = [];
  let split!: HTMLDivElement;

  function Split() {
    const [attachSplit, scopeId] = useHotkeyDOMScope('split');
    const handle: Partial<SplitHandle> = {
      isPopover: () => false,
      content: () => ({ type: 'component', id: view() }) as SplitContent,
    };
    const panel: Partial<SplitPanelContextType> = {
      handle: handle as SplitHandle,
      splitHotkeyScope: scopeId,
      panelRef: () => split,
    };
    // A list key the split's new view registers on the split's scope.
    registerHotkey({
      hotkey: 'j',
      scopeId,
      description: 'Move down',
      keyDownHandler: () => {
        pressed.push(view());
        return true;
      },
    });
    return (
      <div
        ref={(element) => {
          split = element;
          attachSplit(element);
        }}
        tabIndex={-1}
      >
        <SplitPanelContext.Provider value={panel as SplitPanelContextType}>
          {/* The switcher lives in the view's header, so it goes with it. */}
          <Show when={view() === 'tasks'} fallback={<p>Notifications</p>}>
            <ViewSwitcher caret>Tasks</ViewSwitcher>
          </Show>
        </SplitPanelContext.Provider>
      </div>
    );
  }

  // The part of the split manager the switcher reaches: opening replaces
  // this split's view, header and all, before the menu has closed.
  const manager: Partial<SplitManager> = {
    preloadContent: () => {},
    openWithSplit: (content) => {
      setView(content.type === 'component' ? content.id : content.type);
      return { status: 'opened', split: {} as SplitHandle };
    },
  };
  setGlobalSplitManager(manager as SplitManager);

  render(() => {
    useHotKeyRoot();
    attachGlobalDOMScope(document.body);
    return (
      <QueryClientProvider client={queryClient}>
        <AnalyticsContextProvider>
          <PosthogProvider>
            <UserContextProvider>
              <SidebarPrefsProvider>
                <Split />
              </SidebarPrefsProvider>
            </UserContextProvider>
          </PosthogProvider>
        </AnalyticsContextProvider>
      </QueryClientProvider>
    );
  });

  const trigger = screen.getByRole('button', { name: 'Tasks' });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  fireEvent.keyUp(trigger, { key: 'Enter' });
  const notifications = screen.getByRole('menuitem', {
    name: 'Notifications',
  });
  notifications.focus();
  fireEvent.keyDown(notifications, { key: 'Enter' });
  fireEvent.keyUp(document.body, { key: 'Enter' });
  expect(screen.getByText('Notifications')).toBeTruthy();

  // The menu hands the keyboard back after it has closed.
  await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
  await waitFor(() => expect(document.activeElement).not.toBe(document.body));
  fireEvent.keyDown(document.activeElement ?? document.body, { key: 'j' });
  fireEvent.keyUp(document.activeElement ?? document.body, { key: 'j' });
  expect(pressed).toEqual(['notifications']);
});
