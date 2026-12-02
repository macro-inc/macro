import { ListFilterDropdown } from '@app/components/view-shell/ListDropdowns';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { DriveState } from '../core/types';
import { createDriveState } from '../primitives/drive-state';
import { useDriveFilters } from './use-drive-filters';

let state: ReturnType<typeof createDriveState>;
vi.mock('../context/drive-context', () => ({
  useDriveView: () => ({ state, actions: { userId: () => 'me' } }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@core/component/EntityIcon', () => ({ EntityIcon: () => null }));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));
const [tagsQuery, setTagsQuery] = createStore({
  isSuccess: true,
  isPlaceholderData: false,
  isFetching: false,
  dataUpdatedAt: 0,
  data: [] as { options: { id: string }[] }[],
});
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => tagsQuery,
  invalidateTags: vi.fn(),
}));
vi.mock('@property/tags/use-tag-filter-group', () => ({
  useTagFilterGroup: () => () => ({ id: 'tags', label: 'Tags', options: [] }),
}));
vi.mock('@core/user/use-contact-filter-options', () => ({
  useContactFilterOptions: vi.fn(),
}));
vi.mock('@ui', async () => ({
  ...(await import('@ui/components/Badge')),
  ...(await import('@ui/components/Button')),
  ...(await import('@ui/components/ButtonGroup')),
  ...(await import('@ui/utils/classname')),
  ...(await import('@ui/components/Dropdown')),
  ...(await import('@ui/components/Layer')),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@core/mobile/inputModality', () => ({ isModality: () => false }));

let motionStyles: HTMLStyleElement;
beforeEach(() => {
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  motionStyles.remove();
  vi.unstubAllGlobals();
});

it.each(['pointer', 'keyboard'])(
  'keeps the Drive Type submenu mounted while toggling file types, then adds and closes (%s)',
  async (input) => {
    const [value, setValue] = createSignal<DriveState>({
      location: { kind: 'tab', tab: 'owned' },
      scope: 'default',
      sort: 'updated_at',
      search: '',
      facets: {},
      expandedFolderIds: [],
      favoritesOpen: true,
      databasesOpen: true,
      rootOpen: true,
    });
    render(() => {
      state = createDriveState({
        state: value,
        setState: setValue,
        folders: () => [],
        list: { reset: vi.fn() },
        showList: vi.fn(),
      });
      const filters = useDriveFilters();
      return (
        <ListFilterDropdown
          groups={filters.groups()}
          isSelected={filters.isSelected}
          onSelectionChange={filters.setSelected}
        />
      );
    });
    fireEvent.keyDown(screen.getByRole('button', { name: 'Filter list' }), {
      key: 'Enter',
    });
    const trigger = await screen.findByRole('menuitem', { name: 'Type' });
    // Let the newly opened root menu finish its deferred autofocus first.
    await new Promise((resolve) => setTimeout(resolve, 50));
    await waitFor(() => expect(document.activeElement).toBe(trigger));
    fireEvent.keyDown(trigger, { key: 'ArrowRight' });
    const markdown = await screen.findByRole('menuitemcheckbox', {
      name: 'Markdown',
    });
    const pdf = screen.getByRole('menuitemcheckbox', { name: 'PDFs' });
    const select = (element: HTMLElement) => {
      if (input === 'keyboard') {
        element.focus();
        fireEvent.keyDown(element, { key: ' ' });
      } else
        fireEvent(
          element.querySelector<HTMLElement>('[data-multiselect-checkbox]')!,
          new MouseEvent('pointerup', {
            button: 0,
            bubbles: true,
          })
        );
    };

    select(markdown);
    expect(value().facets.type).toEqual(['doc-markdown']);
    expect(markdown.isConnected).toBe(true);
    select(pdf);
    expect(value().facets.type).toEqual(['doc-markdown', 'file-pdf']);
    expect(pdf.getAttribute('aria-checked')).toBe('true');
    select(markdown);
    expect(value().facets.type).toEqual(['file-pdf']);
    expect(markdown.getAttribute('aria-checked')).toBe('false');
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(markdown.isConnected).toBe(true);
    pdf.focus();
    fireEvent.keyDown(pdf, { key: 'Enter' });
    await waitFor(() => expect(pdf.isConnected).toBe(false));
    expect(value().facets.type).toEqual(['file-pdf']);
  }
);

it('drops a tag deleted while selected from the selection and the count', () => {
  setTagsQuery({
    dataUpdatedAt: Date.now() - 60_000,
    data: [{ options: [{ id: 'kept' }, { id: 'doomed' }] }],
  });
  const [value, setValue] = createSignal<DriveState>({
    location: { kind: 'tab', tab: 'owned' },
    scope: 'default',
    sort: 'updated_at',
    search: '',
    facets: { tags: ['kept', 'doomed'] },
    expandedFolderIds: [],
    favoritesOpen: true,
    databasesOpen: true,
    rootOpen: true,
  });
  let filters!: ReturnType<typeof useDriveFilters>;
  render(() => {
    state = createDriveState({
      state: value,
      setState: setValue,
      folders: () => [],
      list: { reset: vi.fn() },
      showList: vi.fn(),
    });
    filters = useDriveFilters();
    return null;
  });
  expect(filters.activeCount()).toBe(2);

  setTagsQuery({
    dataUpdatedAt: Date.now() + 1_000,
    data: [{ options: [{ id: 'kept' }] }],
  });

  expect(filters.selectedIds('tags')).toEqual(['kept']);
  expect(filters.activeCount()).toBe(1);
});
