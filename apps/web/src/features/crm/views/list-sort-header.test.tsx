import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createSortState } from '../../next-soup/create-sort-state';

const mocks = vi.hoisted(() => ({
  enter: undefined as ((event?: KeyboardEvent) => boolean) | undefined,
  open: vi.fn(),
  workspace: undefined as unknown,
}));

vi.mock('../context/workspace-context', () => ({
  useCrmWorkspace: () => mocks.workspace,
}));
vi.mock('@notifications/mark-row-seen', () => ({
  markRowNotificationsSeenOnOpen: vi.fn(),
}));
vi.mock('@app/constants/hotkeys', () => ({
  GO_TO_COMMAND_SCOPE: 'go-to',
  GO_TO_LEADER_KEY: 'g',
}));
vi.mock('@app/features/command/state', () => ({
  CommandState: { isOpen: () => false },
}));
vi.mock('@app/features/next-soup/utils', () => ({
  markChannelNotificationsSeenOnOpen: vi.fn(),
  markRowNotificationsSeenOnOpen: vi.fn(),
  openEntityInSplitFromUnifiedList: mocks.open,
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
vi.mock('@core/hotkey/hotkeys', () => ({
  createHotkeyGroup: () => ({ dispose: vi.fn() }),
  registerHotkey: (options: {
    hotkey: string | string[];
    keyDownHandler?: (event?: KeyboardEvent) => boolean;
  }) => {
    if (Array.isArray(options.hotkey) && options.hotkey[0] === 'enter')
      mocks.enter = options.keyDownHandler;
    return { withGroup: vi.fn() };
  },
}));
vi.mock('@core/hotkey/utils', () => ({ isScopeInActiveBranch: () => true }));
vi.mock('@entity', () => ({
  filterNotDoneNotifications: vi.fn(),
  filterValidNotifications: vi.fn(),
  isSearchEntity: () => false,
  isWithNotification: () => false,
}));
vi.mock('@notifications', () => ({ openSingleStackNotification: vi.fn() }));

import { useSoupViewHotkeys } from '../../next-soup/soup-view/use-soup-view-hotkeys';
import { CrmSortHeader } from './list-sort-header';

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  cleanup();
  mocks.open.mockClear();
});

/** The Companies header, sorted by name, over a list whose first row is focused. */
function setup() {
  const sort = createRoot((dispose) => {
    disposers.push(dispose);
    return createSortState(
      {
        name: { id: 'name', fn: () => 0 },
        updated_at: { id: 'updated_at', fn: () => 0 },
      },
      ['name']
    );
  });
  const focusList = vi.fn();
  mocks.workspace = { soup: { sort }, host: { focus: focusList } };
  createRoot((dispose) => {
    disposers.push(dispose);
    useSoupViewHotkeys({
      scopeId: 'crm-sort-header-test',
      soup: {
        navigate: { toFirst: () => undefined },
        focus: {
          row: () => ({
            getIsGrouped: () => false,
            getIsLoadMore: () => false,
          }),
          item: () => ({ type: 'crm_company', id: 'first-row' }),
        },
      },
      splitHandle: {},
      virtualizerHandle: () => undefined,
      currentView: () => 'companies',
    } as unknown as Parameters<typeof useSoupViewHotkeys>[0]);
  });
  render(() => (
    <div>
      <CrmSortHeader sortId="name" label="Customer" align="start" />
      <CrmSortHeader sortId="updated_at" label="Last Interaction" align="end" />
    </div>
  ));
  const arrow = (label: string) =>
    screen.getByRole('button', { name: label }).querySelector('svg');
  return { sort, arrow, focusList };
}

describe('CRM sort header', () => {
  it('leaves Enter to the focused header instead of opening the focused row', () => {
    setup();
    const header = screen.getByRole('button', { name: 'Last Interaction' });
    header.focus();
    let handled: boolean | undefined;
    header.addEventListener('keydown', (event) => {
      handled = mocks.enter?.(event);
    });
    const event = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
    });
    header.dispatchEvent(event);
    expect(handled).toBe(false);
    expect(mocks.open).not.toHaveBeenCalled();
  });

  it('hands Enter back to the list after a mouse click, not after a key press', () => {
    const { sort, focusList } = setup();
    const header = screen.getByRole('button', { name: 'Last Interaction' });
    fireEvent.click(header, { detail: 0 });
    expect(sort.active()[0]?.id).toBe('updated_at');
    expect(focusList).not.toHaveBeenCalled();

    fireEvent.click(header, { detail: 1 });
    expect(sort.active()[0]?.reversed).toBe(true);
    expect(focusList).toHaveBeenCalledOnce();
  });

  it('shows the direction arrow only on the column the list is sorted by', () => {
    const { sort, arrow } = setup();
    expect(arrow('Customer')?.classList.contains('opacity-0')).toBe(false);
    expect(arrow('Last Interaction')?.classList.contains('opacity-0')).toBe(
      true
    );
    for (const reveal of [
      'group-hover/sort:opacity-100',
      'group-focus-visible/sort:opacity-100',
    ])
      expect(arrow('Last Interaction')?.classList.contains(reveal)).toBe(true);

    fireEvent.click(screen.getByRole('button', { name: 'Last Interaction' }));
    expect(sort.active()[0]?.id).toBe('updated_at');
    expect(arrow('Customer')?.classList.contains('opacity-0')).toBe(true);
    expect(arrow('Last Interaction')?.classList.contains('opacity-0')).toBe(
      false
    );

    fireEvent.click(screen.getByRole('button', { name: 'Last Interaction' }));
    expect(arrow('Last Interaction')?.classList.contains('rotate-180')).toBe(
      true
    );
    expect(arrow('Customer')?.classList.contains('rotate-180')).toBe(false);
  });
});
