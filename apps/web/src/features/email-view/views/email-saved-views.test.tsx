/**
 * @vitest-environment jsdom
 */

import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { EmailSavedViewsSection } from './email-saved-views';

const mocks = vi.hoisted(() => ({
  split: undefined as HTMLElement | undefined,
  focusAtStart: undefined as Element | null | undefined,
  listError: undefined as unknown,
}));

vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@components/app/split-layout/layoutUtils', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@components/app/split-layout/layoutUtils')
  >()),
  useSplitPanel: () => ({ panelRef: () => mocks.split }),
}));
vi.mock('@app/components/view-shell', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/components/view-shell')>()),
  useViewShell: () => ({ aside: { isSheet: () => false } }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));
vi.mock(
  '../../saved-views/queries/saved-view-actions',
  async (importOriginal) => {
    const actual =
      await importOriginal<
        typeof import('../../saved-views/queries/saved-view-actions')
      >();
    return {
      ...actual,
      useReorderSavedViews: () => ({ mutate: () => {}, isPending: false }),
    };
  }
);
// A viewer with no saved views yet: the section's header has its "+" and
// the empty list its Create view. Starting a view records where focus is as
// the Save view dialog opens, which is where it hands focus back on closing.
vi.mock('../email-view-context', () => ({
  useEmailView: () => ({
    savedViews: { revision: () => 0 },
    inboxOptions: () => [],
    startSavedView: () => {
      mocks.focusAtStart = document.activeElement;
    },
    savedViewsEnabled: () => true,
    savedViewsList: {
      items: () => [],
      loading: () => false,
      error: () => mocks.listError,
      refresh: async () => {},
      hasMore: () => false,
      loadingMore: () => false,
      loadMore: async () => {},
    },
    savedViewScope: () => undefined,
    isSidebarSectionOpen: () => true,
    setSidebarSectionOpen: () => {},
  }),
}));

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  setActiveScope('global');
  mocks.focusAtStart = undefined;
  mocks.listError = undefined;
  vi.unstubAllGlobals();
});

// The hotkey engine tracks held keys, so every press is released.
function press(key: string) {
  const target = document.activeElement ?? document.body;
  fireEvent.keyDown(target, { key });
  fireEvent.keyUp(target, { key });
}

/** Mail's split, with a list key on its scope and the section in its sidebar. */
function Harness(props: { onMove: () => void }) {
  useHotKeyRoot();
  attachGlobalDOMScope(document.body);
  const [attachSplit, splitScope] = useHotkeyDOMScope('split');
  registerHotkey({
    scopeId: splitScope,
    hotkey: 'j',
    description: 'Move down',
    keyDownHandler: () => {
      props.onMove();
      return true;
    },
  });
  return (
    <div
      ref={(element) => {
        mocks.split = element;
        attachSplit(element);
      }}
      tabIndex={-1}
    >
      <EmailSavedViewsSection />
    </div>
  );
}

// A click leaves focus on the button, and the Save view dialog it opens hands
// focus back to it when it closes.
it.each(['New saved view', 'Create view'])(
  "keeps Mail's keys while %s has focus",
  (name) => {
    const onMove = vi.fn();
    render(() => <Harness onMove={onMove} />);

    screen.getByRole('button', { name }).focus();
    press('j');

    expect(onMove).toHaveBeenCalledTimes(1);
  }
);

// The empty list's Create view goes as the draft it starts appears, so the
// focus the Save view dialog hands back must not be on it.
it('opens the Save view dialog from the split when Create view goes away', () => {
  const onMove = vi.fn();
  render(() => <Harness onMove={onMove} />);
  const createView = screen.getByRole('button', { name: 'Create view' });

  createView.focus();
  fireEvent.click(createView);

  expect(mocks.focusAtStart).toBe(mocks.split);
  press('j');
  expect(onMove).toHaveBeenCalledTimes(1);
});

// Offline, the list fails to load: that is not a claim there are no views,
// so only Retry shows, not the empty card.
it('shows only Retry, not the empty card, when the views fail to load', () => {
  mocks.listError = new Error('offline');
  render(() => <Harness onMove={() => {}} />);

  expect(
    screen.getByRole('button', { name: 'Retry loading views' })
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Create view' })).toBeNull();
  expect(screen.queryByText('Your go-to views')).toBeNull();
});
