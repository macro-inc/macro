import { beginInteraction } from '@app/observability/flow';
import { createSignal } from 'solid-js';
import {
  activeFilterCount,
  INBOX_CATEGORIES,
  type InboxCategory,
  type InboxFilters,
  type InboxStatus,
  parseInboxFilters,
  rowTypesFor,
} from '../core/inbox-filters';

/** The reader's inbox filters, kept in `storage` between visits. */
export function createInboxFilters(storage: {
  read: () => string | null;
  write: (value: string) => void;
}) {
  const saved = storage.read();
  const initial = parseInboxFilters(saved);
  const [filters, setFilters] = createSignal<InboxFilters>(initial);
  const serialized = JSON.stringify(initial);
  if (saved !== null && saved !== serialized) storage.write(serialized);
  const save = (next: InboxFilters) => {
    const interaction = beginInteraction('notifications.filter', {
      attributes: {
        'filter.all_kinds': next.categories === 'all',
        'filter.category_count':
          next.categories === 'all'
            ? INBOX_CATEGORIES.length
            : next.categories.length,
        'filter.unread_only': next.status === 'unread',
      },
    });
    try {
      setFilters(next);
      storage.write(JSON.stringify(next));
    } finally {
      interaction.end();
    }
  };

  const selectedCategories = () => {
    const categories = filters().categories;
    return categories === 'all' ? INBOX_CATEGORIES : categories;
  };
  const setCategories = (categories: InboxFilters['categories']) =>
    save({ ...filters(), categories });
  const isOnly = (category: InboxCategory) => {
    const selected = selectedCategories();
    return selected.length === 1 && selected.includes(category);
  };

  return {
    filters,
    rowTypes: () => rowTypesFor(filters()),
    activeCount: () => activeFilterCount(filters()),
    hasTypeFilter: () => filters().categories !== 'all',
    selectedCategories,
    isSelected: (category: InboxCategory) =>
      selectedCategories().includes(category),
    isOnly,
    /** The rows the feed reads: these kinds, and only unread ones under Unread. */
    scope: () => ({
      rowTypes: rowTypesFor(filters()),
      allKinds: filters().categories === 'all',
      unreadOnly: filters().status === 'unread',
    }),
    setStatus: (status: InboxStatus) => save({ ...filters(), status }),
    setSelected: (category: InboxCategory, selected: boolean) => {
      if (selectedCategories().includes(category) === selected) return;
      const categories = selectedCategories().filter(
        (item) => item !== category
      );
      setCategories(selected ? [...categories, category] : categories);
    },
    toggleOnly: (category: InboxCategory) =>
      setCategories(isOnly(category) ? 'all' : [category]),
    selectNone: () => setCategories([]),
    /** Show every kind again; the All and Unread choice stays. */
    reset: () => setCategories('all'),
  };
}
