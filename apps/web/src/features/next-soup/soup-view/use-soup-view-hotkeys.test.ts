vi.mock('@notifications/mark-row-seen', () => ({
  markRowNotificationsSeenOnOpen: vi.fn(),
}));

import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  enter: undefined as ((event?: KeyboardEvent) => boolean) | undefined,
  shiftEnter: undefined as ((event?: KeyboardEvent) => boolean) | undefined,
  goToFirst: undefined as (() => boolean) | undefined,
  open: vi.fn(),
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
    if (Array.isArray(options.hotkey) && options.hotkey[0] === 'enter') {
      mocks.enter = options.keyDownHandler;
    }
    if (Array.isArray(options.hotkey) && options.hotkey[0] === 'shift+enter') {
      mocks.shiftEnter = options.keyDownHandler;
    }
    if (Array.isArray(options.hotkey) && options.hotkey[0] === 'home') {
      mocks.goToFirst = options.keyDownHandler;
    }
    return { withGroup: vi.fn() };
  },
}));
vi.mock('@core/hotkey/utils', () => ({ isScopeInActiveBranch: () => true }));
vi.mock('@entity', () => ({
  filterNotDoneNotifications: vi.fn(),
  filterValidNotifications: vi.fn(),
  isEmailEntity: (entity: { type: string }) => entity.type === 'email',
  isSearchEntity: (entity: object) => 'search' in entity,
  isWithNotification: () => false,
}));
vi.mock('@notifications', () => ({ openSingleStackNotification: vi.fn() }));

// The Search field's editor menus need app providers; these tests open none.
vi.mock('@core/component/LexicalMarkdown/component/menu/ActionsMenu', () => ({
  ActionMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/EmojiMenu', () => ({
  EmojiMenu: () => null,
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingFormatMenu',
  () => ({ FloatingFormatMenu: () => null })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingGifMenu',
  () => ({ FloatingGifMenu: () => null })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingLinkMenu',
  () => ({ FloatingLinkMenu: () => null })
);
vi.mock('@core/component/LexicalMarkdown/component/menu/MentionsMenu', () => ({
  MentionsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/SkillsMenu', () => ({
  SkillsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/SnippetsMenu', () => ({
  SnippetsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/TagsMenu', () => ({
  TagsMenu: () => null,
}));

import { SearchFacetChip } from './filters-bar/search/search-facet-chip';
import type { SearchFacetVM } from './filters-bar/search/search-facets';
import { SearchbarInput } from './filters-bar/soup-view-search-bar';
import { SearchFurther } from './search-further';
import { useSoupViewHotkeys } from './use-soup-view-hotkeys';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  mocks.open.mockClear();
});

function mountHotkeys(
  firstRow?: { index: number },
  item: object = { type: 'email', id: 'thread' },
  more: Partial<Parameters<typeof useSoupViewHotkeys>[0]> = {}
) {
  createRoot((cleanup) => {
    dispose = cleanup;
    useSoupViewHotkeys({
      scopeId: 'reminder-native-action-test',
      soup: {
        navigate: { toFirst: () => firstRow },
        focus: {
          row: () => ({
            getIsGrouped: () => false,
            getIsLoadMore: () => false,
          }),
          item: () => item,
        },
      },
      splitHandle: {},
      virtualizerHandle: () => undefined,
      currentView: () => 'mail',
      rows: () => undefined,
      bringKeyboardIn: () => {},
      ...more,
    } as unknown as Parameters<typeof useSoupViewHotkeys>[0]);
  });
}

describe('native reminder Enter activation', () => {
  it('yields without preventing the native button default or opening its row', () => {
    mountHotkeys();
    const button = document.createElement('button');
    button.setAttribute('data-reminder-action', '');
    const icon = button.appendChild(document.createElement('span'));
    const event = new KeyboardEvent('keydown', {
      key: 'Enter',
      cancelable: true,
    });
    let handled: boolean | undefined;
    icon.addEventListener('keydown', (event) => {
      handled = mocks.enter?.(event as KeyboardEvent);
    });
    icon.dispatchEvent(event);
    expect(handled).toBe(false);
    expect(event.defaultPrevented).toBe(false);
    expect(mocks.open).not.toHaveBeenCalled();
  });

  it.each([
    ['Enter', () => mocks.enter],
    ['Shift+Enter', () => mocks.shiftEnter],
  ])(
    'leaves %s on Search further to the button, not the highlighted row',
    (_, handler) => {
      mountHotkeys();
      const onSearchFurther = vi.fn();
      render(() => createComponent(SearchFurther, { onSearchFurther }));
      const button = screen.getByRole('button', {
        name: 'No matches in the next pages. Search further',
      });
      const event = new KeyboardEvent('keydown', {
        key: 'Enter',
        cancelable: true,
      });
      let handled: boolean | undefined;
      button.addEventListener('keydown', (event) => {
        handled = handler()?.(event as KeyboardEvent);
      });
      button.dispatchEvent(event);
      expect(handled).toBe(false);
      expect(event.defaultPrevented).toBe(false);
      expect(mocks.open).not.toHaveBeenCalled();
    }
  );

  it.each([
    ['Enter', () => mocks.enter],
    ['Shift+Enter', () => mocks.shiftEnter],
  ])(
    'leaves %s on a Search filter chip to the chip, not the highlighted row',
    (_, handler) => {
      mountHotkeys();
      const type = {
        id: 'type',
        label: 'Type',
        kind: 'single',
        values: () => [{ id: 'all', label: 'All' }],
        isDefault: () => true,
        reset: vi.fn(),
        options: [{ id: 'all', label: 'All' }],
        selectedId: () => 'all',
        onSelect: vi.fn(),
      } satisfies SearchFacetVM;
      const tags = {
        id: 'tags',
        label: 'Tags',
        kind: 'multi',
        values: () => [{ id: 'a', label: 'alpha' }],
        isDefault: () => false,
        reset: vi.fn(),
        options: () => [
          { id: 'a', label: 'alpha' },
          { id: 'b', label: 'beta' },
        ],
        activeIds: () => ['a'],
        onChange: vi.fn(),
        placeholder: 'Search tags',
        mode: { value: () => 'any', onSelect: vi.fn(), visible: () => true },
      } satisfies SearchFacetVM;
      render(() => [
        createComponent(SearchFacetChip, { facet: type }),
        createComponent(SearchFacetChip, { facet: tags }),
      ]);
      const buttons = [
        screen.getByRole('group', { name: 'Type' }),
        screen.getByRole('group', { name: 'Tags' }),
      ].flatMap((chip) => [...chip.querySelectorAll('button')]);
      // Type's value; Tags' mode, value and clear.
      expect(buttons).toHaveLength(4);
      for (const button of buttons) {
        let handled: boolean | undefined;
        const listen = (event: Event) => {
          handled = handler()?.(event as KeyboardEvent);
        };
        button.addEventListener('keydown', listen);
        button.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Enter', cancelable: true })
        );
        button.removeEventListener('keydown', listen);
        expect(handled, button.outerHTML.slice(0, 80)).toBe(false);
      }
      expect(mocks.open).not.toHaveBeenCalled();
    }
  );

  it.each([true, false])(
    'retains row navigation (keyboard event: %s)',
    (keyboard) => {
      mountHotkeys();
      const event = keyboard
        ? new KeyboardEvent('keydown', { key: 'Enter' })
        : undefined;
      expect(mocks.enter?.(event)).toBe(true);
      expect(mocks.open).toHaveBeenCalledOnce();
    }
  );
});

describe('Enter on a result with one hit', () => {
  const hit = (type: string) => ({
    type,
    id: `${type}-1`,
    search: {
      contentHitData: [{ type: 'md', location: { type: 'md', nodeId: 'n1' } }],
    },
  });

  it("leaves a document to the row's own rule, as a click does", () => {
    mountHotkeys(undefined, hit('document'));
    expect(mocks.enter?.()).toBe(true);
    expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ type: 'document' }),
      expect.objectContaining({ location: undefined })
    );
  });

  it('opens an email at its one hit', () => {
    mountHotkeys(undefined, hit('email'));
    expect(mocks.enter?.()).toBe(true);
    expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ type: 'email' }),
      expect.objectContaining({ location: { type: 'md', nodeId: 'n1' } })
    );
  });
});

describe('Enter on a row the last search left on screen', () => {
  it('opens nothing while the next search loads', () => {
    mountHotkeys(
      undefined,
      { type: 'document', id: 'kept-1' },
      { isKeptRow: (id) => id === 'kept-1' }
    );
    expect(mocks.enter?.()).toBe(true);
    expect(mocks.open).not.toHaveBeenCalled();
  });

  it('opens nothing in a new split either', () => {
    mountHotkeys(
      undefined,
      { type: 'document', id: 'kept-1' },
      { isKeptRow: (id) => id === 'kept-1' }
    );
    expect(mocks.shiftEnter?.()).toBe(true);
    expect(mocks.open).not.toHaveBeenCalled();
  });

  it('opens a row of the new search', () => {
    mountHotkeys(
      undefined,
      { type: 'document', id: 'new-1' },
      { isKeptRow: (id) => id === 'kept-1' }
    );
    expect(mocks.enter?.()).toBe(true);
    expect(mocks.open).toHaveBeenCalledOnce();
  });
});

describe('go to first item', () => {
  it('answers whether the list had a row to land on', () => {
    mountHotkeys(undefined);
    expect(mocks.goToFirst?.()).toBe(false);
    dispose?.();

    mountHotkeys({ index: 0 });
    expect(mocks.goToFirst?.()).toBe(true);
  });
});

describe("the Search field's x", () => {
  // The Search view's Enter opens the highlighted result from the document's
  // capture phase, before a focused button hears the key.
  it('keeps its Enter, so the key clears the field rather than opening a result', async () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    mountHotkeys();
    const [query, setQuery] = createSignal('frogs');
    render(() =>
      createComponent(SearchbarInput, {
        label: 'Search',
        get value() {
          return query();
        },
        onChange: setQuery,
      })
    );
    const clear = await screen.findByRole('button', { name: 'Clear search' });
    clear.focus();
    const event = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
    });
    let handled: boolean | undefined;
    document.addEventListener(
      'keydown',
      (keydown) => {
        handled = mocks.enter?.(keydown);
      },
      { capture: true, once: true }
    );
    clear.dispatchEvent(event);
    expect(handled).toBe(false);
    expect(event.defaultPrevented).toBe(false);
    expect(mocks.open).not.toHaveBeenCalled();
    // Left to the button, Enter clicks it.
    fireEvent.click(clear);
    await waitFor(() => expect(query()).toBe(''));
  });
});
