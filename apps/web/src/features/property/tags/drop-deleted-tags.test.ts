import { createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useDropDeletedTags } from './drop-deleted-tags';

const option = (id: string) => ({
  id,
  propertyDefinitionId: 'own-definition',
  displayOrder: 0,
  value: { type: 'string', value: id },
  color: null,
});

const tagSets = (...optionIds: string[]) => [
  {
    scope: 'user',
    definition: { id: 'own-definition' },
    options: optionIds.map(option),
  },
];

const MOUNTED_AT = 1_000_000;

const { invalidateTags } = vi.hoisted(() => ({ invalidateTags: vi.fn() }));
const [tagsQuery, setTagsQuery] = createStore({
  isSuccess: true,
  isPlaceholderData: false,
  isFetching: false,
  dataUpdatedAt: 0,
  data: tagSets(),
});

vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => tagsQuery,
  invalidateTags,
}));

const setup = (initial: string[], enabled = () => true) =>
  createRoot((dispose) => {
    const [selected, setSelected] = createSignal<readonly string[]>(initial);
    useDropDeletedTags({
      selected,
      remove: (ids) =>
        setSelected((current) => current.filter((id) => !ids.includes(id))),
      enabled,
    });
    return { selected, setSelected, dispose };
  });

describe('useDropDeletedTags', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(MOUNTED_AT);
    invalidateTags.mockClear();
    setTagsQuery({
      isSuccess: true,
      isPlaceholderData: false,
      isFetching: false,
      dataUpdatedAt: MOUNTED_AT - 60_000,
      data: tagSets('kept', 'doomed'),
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('drops a tag deleted while selected and keeps the others', () => {
    const { selected, dispose } = setup(['kept', 'doomed']);
    expect(selected()).toEqual(['kept', 'doomed']);

    setTagsQuery({ dataUpdatedAt: MOUNTED_AT + 5_000, data: tagSets('kept') });

    expect(selected()).toEqual(['kept']);
    expect(invalidateTags).not.toHaveBeenCalled();
    dispose();
  });

  it('refetches a list older than the selection instead of dropping', () => {
    const { selected, setSelected, dispose } = setup(['kept']);
    vi.setSystemTime(MOUNTED_AT + 10_000);
    setSelected(['kept', 'new-from-a-teammate']);

    expect(selected()).toEqual(['kept', 'new-from-a-teammate']);
    expect(invalidateTags).toHaveBeenCalledOnce();
    dispose();
  });

  it('waits for a settled, real list', () => {
    setTagsQuery({ isPlaceholderData: true, data: tagSets() });
    const { selected, dispose } = setup(['kept']);
    setTagsQuery({ dataUpdatedAt: MOUNTED_AT + 5_000 });
    expect(selected()).toEqual(['kept']);

    setTagsQuery({ isFetching: true, isPlaceholderData: false });
    expect(selected()).toEqual(['kept']);
    expect(invalidateTags).not.toHaveBeenCalled();
    dispose();
  });

  it('keeps the selection as stored while disabled, as for a saved view', () => {
    const [enabled, setEnabled] = createSignal(false);
    const { selected, dispose } = setup(['kept', 'doomed'], enabled);
    setTagsQuery({ dataUpdatedAt: MOUNTED_AT + 5_000, data: tagSets('kept') });
    expect(selected()).toEqual(['kept', 'doomed']);

    setEnabled(true);
    expect(selected()).toEqual(['kept']);
    dispose();
  });
});
