import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { expect, it, vi } from 'vitest';
import type { CrmActivityViewState } from './core/activity-view';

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
vi.mock('../email-view/filters/use-email-filters', () => ({
  createEmailFilters: () => ({}),
}));

import { createCrmActivityFilters } from './activity-filters-adapter';

it.each(['notes', 'email'] as const)(
  'drops a tag deleted while selected from the %s filters and their count',
  (tab) => {
    setTagsQuery({
      dataUpdatedAt: Date.now() - 60_000,
      data: [{ options: [{ id: 'kept' }, { id: 'doomed' }] }],
    });
    const { state, dispose } = createRoot((dispose) => {
      const [state, setState] = createStore<CrmActivityViewState>({
        search: '',
        facets: { tags: ['kept', 'doomed'] },
        sort: 'updated_at',
        direction: 'desc',
        groupBy: 'none',
      });
      createCrmActivityFilters(tab, state, setState);
      return { state, dispose };
    });

    setTagsQuery({
      dataUpdatedAt: Date.now() + 1_000,
      data: [{ options: [{ id: 'kept' }] }],
    });

    expect(state.facets.tags).toEqual(['kept']);
    dispose();
  }
);
