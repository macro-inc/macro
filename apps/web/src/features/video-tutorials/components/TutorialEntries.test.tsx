import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import type { JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ open: vi.fn() }));

vi.mock('@app/features/command/state', () => ({
  CommandState: { isOpen: () => false },
}));
vi.mock('@app/features/next-soup/utils', () => ({
  markChannelNotificationsSeenOnOpen: vi.fn(),
  markRowNotificationsSeenOnOpen: vi.fn(),
  openEntityInSplitFromUnifiedList: mocks.open,
}));
vi.mock('@notifications/mark-row-seen', () => ({
  markRowNotificationsSeenOnOpen: vi.fn(),
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn() }),
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => undefined,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));
vi.mock('@entity', () => ({
  filterNotDoneNotifications: vi.fn(),
  filterValidNotifications: vi.fn(),
  isEmailEntity: () => false,
  isSearchEntity: () => false,
  isWithNotification: () => false,
}));
vi.mock('@notifications', () => ({ openSingleStackNotification: vi.fn() }));

import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { useSoupViewHotkeys } from '../../next-soup/soup-view/use-soup-view-hotkeys';
import {
  TutorialPillView,
  TutorialRowView,
  TutorialSidebarItemView,
} from './TutorialEntries';

afterEach(() => {
  cleanup();
  setActiveScope('global');
  mocks.open.mockClear();
});

type EntryView = (props: {
  title: string;
  snippet: string;
  length: string;
  onOpen: () => void;
  onDismiss: () => void;
}) => JSX.Element;

const VIEWS: [string, EntryView][] = [
  ['row', TutorialRowView],
  ['pill', TutorialPillView],
  ['sidebar item', TutorialSidebarItemView],
];

describe.each(VIEWS)('a tutorial %s beside a Soup list', (_, View) => {
  /**
   * The entry in a pane whose list takes Enter from the Soup list keys (CRM
   * Companies, Calls), over the app's hotkey engine, with a selected item.
   */
  const mount = () => {
    const onOpen = vi.fn();
    const onDismiss = vi.fn();
    function Pane() {
      useHotKeyRoot();
      const [attachPane, paneScope] = useHotkeyDOMScope('pane');
      useSoupViewHotkeys({
        scopeId: paneScope,
        soup: {
          navigate: { toFirst: () => undefined },
          focus: {
            row: () => ({
              getIsGrouped: () => false,
              getIsLoadMore: () => false,
            }),
            item: () => ({ type: 'document', id: 'selected-file' }),
          },
        },
        splitHandle: {},
        virtualizerHandle: () => undefined,
        currentView: () => 'companies',
      } as unknown as Parameters<typeof useSoupViewHotkeys>[0]);
      return (
        <div ref={(element) => attachGlobalDOMScope(element)}>
          <div ref={attachPane}>
            <View
              title="Learn how to use Macro Docs"
              snippet="Write together"
              length="1:15"
              onOpen={onOpen}
              onDismiss={onDismiss}
            />
            <div role="grid" aria-label="Companies" tabIndex={0} />
          </div>
        </div>
      );
    }
    render(() => <Pane />);
    return { onOpen, onDismiss };
  };

  it('opens the selected item on Enter from the list', async () => {
    const user = userEvent.setup();
    const { onOpen } = mount();
    screen.getByRole('grid', { name: 'Companies' }).focus();

    await user.keyboard('{Enter}');
    expect(mocks.open).toHaveBeenCalledOnce();
    expect(mocks.open.mock.calls[0]?.[0]).toMatchObject({
      id: 'selected-file',
    });
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("plays on Enter instead of opening the list's selected item", async () => {
    const user = userEvent.setup();
    const { onOpen } = mount();
    screen.getByRole('button', { name: /Learn how to use Macro Docs/ }).focus();

    await user.keyboard('{Enter}');
    expect(onOpen).toHaveBeenCalledOnce();
    expect(mocks.open).not.toHaveBeenCalled();
  });

  it("is dismissed on Enter instead of opening the list's selected item", async () => {
    const user = userEvent.setup();
    const { onDismiss } = mount();
    screen.getByRole('button', { name: 'Dismiss' }).focus();

    await user.keyboard('{Enter}');
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(mocks.open).not.toHaveBeenCalled();
  });
});
