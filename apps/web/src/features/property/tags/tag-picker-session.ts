import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { useDropdownSearch } from '@property/editors/selectors/PropertyOptionSelector';
import { queryAccountSession } from '@queries/auth/account-scope';
import { useAddPropertyOptionMutation } from '@queries/properties/options';
import {
  type CreateTagResult,
  useEnsureTagSetMutation,
} from '@queries/properties/tags';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { PropertyOptionResponse } from '@service-properties/generated/schemas/propertyOptionResponse';
import type { TagScope } from '@service-properties/generated/schemas/tagScope';
import {
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  untrack,
} from 'solid-js';
import type { EditableTag, TagEditorDialogMode } from './TagEditorDialog';
import { DEFAULT_TAG_COLOR, TAG_COLOR_OPTIONS } from './tagColors';
import { navigateToTag } from './tagNavigation';
import type { useDocTags } from './useDocTags';

export type DocTags = ReturnType<typeof useDocTags>;

export type TagOptionItem = {
  scope: TagScope;
  option: PropertyOptionResponse;
};

export type CreateStep = 'color' | 'scope';
export type CreateTagSuccessHandler = (
  result: CreateTagResult
) => void | Promise<void>;

export function optionLabel(option: PropertyOptionResponse): string {
  return option.value.type === 'string' ? option.value.value : '';
}

function nextDisplayOrder(options: PropertyOptionResponse[]): number {
  return (
    options.reduce((max, option) => Math.max(max, option.displayOrder), -1) + 1
  );
}

/**
 * One tag picker session: the staged selection, search, keyboard navigation,
 * and tag creation, shared by the popover and the touch sheet.
 */
export function createTagPickerSession(props: {
  docTags: DocTags;
  onClose: () => void;
  /** Dismiss an enclosing menu when opening the tag's item list. */
  onNavigate?: () => void;
  onOpenEditEditor: (
    mode: Extract<TagEditorDialogMode, { type: 'edit' }>
  ) => void;
  /**
   * A sheet with Done: picking a tag, or clearing them all, keeps the picker
   * open, and Escape cancels. A popover instead saves and closes on a pick,
   * and Escape saves.
   */
  confirmsWithDone: boolean;
  /** Embedded menus handle keys locally so their parent cannot intercept them. */
  keyboardTarget?: 'document' | 'local';
}) {
  const [search, setSearch] = createSignal('');
  const [saved, setSaved] = createSignal(false);
  const [selectedIds, setSelectedIds] = createSignal<Set<string>>(
    new Set(props.docTags.appliedTags().map((tag) => tag.optionId))
  );
  const [createStep, setCreateStep] = createSignal<CreateStep | null>(null);
  const [createDraftLabel, setCreateDraftLabel] = createSignal('');
  const [selectedColorIndex, setSelectedColorIndex] = createSignal(0);
  const [selectedScopeIndex, setSelectedScopeIndex] = createSignal(0);
  const currentTeamQuery = useCurrentTeamQuery();
  const addOption = useAddPropertyOptionMutation();
  const ensureTagSet = useEnsureTagSetMutation();
  const split = useSplitLayout();
  const panel = useSplitPanel();
  let scrollContainerRef: HTMLDivElement | undefined;

  const initialAppliedTags = createMemo(() => props.docTags.appliedTags());
  const initialAppliedIds = createMemo(
    () => new Set(initialAppliedTags().map((tag) => tag.optionId))
  );
  const initialTagState = createMemo(() => {
    const optionScopes = new Map<string, TagScope>();
    const optionsById = new Map<string, PropertyOptionResponse>();
    const itemsByScope = new Map<TagScope, TagOptionItem[]>();

    for (const set of props.docTags.tagSets()) {
      for (const option of set.options) {
        optionsById.set(option.id, option);
      }

      itemsByScope.set(
        set.scope,
        [...set.options]
          .sort((a, b) => a.displayOrder - b.displayOrder)
          .map((option) => {
            optionScopes.set(option.id, set.scope);
            return {
              scope: set.scope,
              option,
            };
          })
      );
    }

    const selectedItems = initialAppliedTags().flatMap((tag) => {
      const option = optionsById.get(tag.optionId);
      return option ? [{ scope: tag.scope, option }] : [];
    });

    return {
      optionScopes,
      itemsByScope,
      selectedItems,
      items: [...itemsByScope.values()].flat(),
    };
  });

  // Retain draft intent if an optimistic option deletion later rolls back.
  const locallyAddedIds = new Set<string>();
  const locallyRemovedIds = new Set<string>();
  createEffect(() => {
    const appliedTags = initialAppliedTags();
    const validIds = initialTagState().optionScopes;
    if (untrack(saved)) return;

    const next = new Set(
      appliedTags
        .map((tag) => tag.optionId)
        .filter((id) => validIds.has(id) && !locallyRemovedIds.has(id))
    );
    for (const id of locallyAddedIds) {
      if (validIds.has(id)) next.add(id);
    }
    setSelectedIds(next);
  });

  const isSelected = (optionId: string) => selectedIds().has(optionId);

  const toggleSelected = (optionId: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(optionId)) {
        next.delete(optionId);
        locallyAddedIds.delete(optionId);
        if (initialAppliedIds().has(optionId)) locallyRemovedIds.add(optionId);
      } else {
        next.add(optionId);
        locallyRemovedIds.delete(optionId);
        if (!initialAppliedIds().has(optionId)) locallyAddedIds.add(optionId);
      }
      return next;
    });
  };

  const persistSelection = async () => {
    if (saved()) return true;
    // Nothing staged, nothing to write: a picker closed before it showed the
    // item's tags would otherwise write the empty selection it started with.
    if (locallyAddedIds.size === 0 && locallyRemovedIds.size === 0) return true;
    setSaved(true);

    try {
      await props.docTags.setTagSelection(selectedIds());
      return true;
    } catch (error) {
      setSaved(false);
      console.error('Failed to persist tag selection', error);
      return false;
    }
  };

  const save = async () => {
    return persistSelection();
  };

  const saveAndClose = async () => {
    const savePromise = save();
    props.onClose();
    await savePromise;
  };

  /** Row picks save and close on desktop; checkbox toggles stay in the session. */
  const pick = (item: TagOptionItem, event?: { shiftKey?: boolean }) => {
    toggleSelected(item.option.id);
    if (!props.confirmsWithDone && !event?.shiftKey) {
      fireAndForget(saveAndClose(), 'tag-picker');
    }
  };

  const clearAll = () => {
    for (const id of selectedIds()) {
      if (initialAppliedIds().has(id)) locallyRemovedIds.add(id);
    }
    locallyAddedIds.clear();
    setSelectedIds(new Set<string>());
    if (!props.confirmsWithDone) fireAndForget(saveAndClose(), 'tag-picker');
  };

  const filteredItems = createMemo(() => {
    const query = search().trim().toLowerCase();
    const matchesSearch = (item: TagOptionItem) =>
      !query || optionLabel(item.option).toLowerCase().includes(query);

    const selectedAtOpen =
      initialTagState().selectedItems.filter(matchesSearch);
    const remainingForScope = (scope: TagScope) =>
      (initialTagState().itemsByScope.get(scope) ?? []).filter(
        (item) =>
          !initialAppliedIds().has(item.option.id) && matchesSearch(item)
      );

    return [
      ...selectedAtOpen,
      ...remainingForScope('user'),
      ...remainingForScope('team'),
    ];
  });

  const selectedAtOpenItems = createMemo(() => {
    const query = search().trim().toLowerCase();
    return initialTagState().selectedItems.filter(
      (item) => !query || optionLabel(item.option).toLowerCase().includes(query)
    );
  });

  const remainingItemsForScope = (scope: TagScope) => {
    const query = search().trim().toLowerCase();
    return (initialTagState().itemsByScope.get(scope) ?? []).filter(
      (item) =>
        !initialAppliedIds().has(item.option.id) &&
        (!query || optionLabel(item.option).toLowerCase().includes(query))
    );
  };

  const createLabel = () => search().trim();
  const exactTagMatchExists = () => {
    const label = createLabel().toLowerCase();
    return (
      !!label &&
      initialTagState().items.some(
        (item) => optionLabel(item.option).toLowerCase() === label
      )
    );
  };
  const showCreateRow = () =>
    createLabel().length > 0 && !exactTagMatchExists();
  const showClearAllRow = () =>
    selectedIds().size > 0 && !search().trim() && !createStep();
  const showCreateRowDivider = () =>
    showCreateRow() && (filteredItems().length > 0 || showClearAllRow());
  const itemIndex = (item: TagOptionItem) => filteredItems().indexOf(item);
  const clearAllRowIndex = () => filteredItems().length;
  const createRowIndex = () =>
    filteredItems().length + (showClearAllRow() ? 1 : 0);
  const teamName = () =>
    currentTeamQuery.data?.team.name?.trim() || t('taskProperties.ownerTeam');
  const scopeOptions = createMemo<{ scope: TagScope; label: string }[]>(() => [
    {
      scope: 'team',
      label: t('taskProperties.sharedWith', { team: teamName() }),
    },
    { scope: 'user', label: t('taskProperties.ownerPersonal') },
  ]);
  const selectedColor = () =>
    TAG_COLOR_OPTIONS[selectedColorIndex()]?.color ?? DEFAULT_TAG_COLOR;
  const createItemCount = () =>
    createStep() === 'color' ? TAG_COLOR_OPTIONS.length : scopeOptions().length;

  const beginCreate = () => {
    const label = createLabel();
    if (!showCreateRow() || !label) return;
    // Returning to edit the name must retain the chosen color and sharing option.
    setCreateDraftLabel(label);
    setCreateStep('color');
  };

  const backFromCreate = () => {
    if (addOption.isPending || ensureTagSet.isPending) return;
    setCreateStep((step) => (step === 'scope' ? 'color' : null));
  };

  const editableTagForItem = (item: TagOptionItem): EditableTag => ({
    scope: item.scope,
    propertyDefinitionId: item.option.propertyDefinitionId,
    option: item.option,
  });

  const beginEdit = async (item: TagOptionItem) => {
    if (!(await persistSelection())) return;
    props.onOpenEditEditor({
      type: 'edit',
      tag: editableTagForItem(item),
    });
  };

  const openTaggedItems = async (item: TagOptionItem) => {
    if (!(await persistSelection())) return;
    props.onClose();
    props.onNavigate?.();
    navigateToTag(
      split.openWithSplit,
      {
        optionId: item.option.id,
        propertyDefinitionId: item.option.propertyDefinitionId,
        label:
          item.option.value.type === 'string'
            ? item.option.value.value
            : item.option.id,
      },
      { handle: panel?.handle }
    );
  };

  // One add at a time: a second Enter or click while one is on its way would
  // add the tag twice.
  let creating = false;
  const createTag = async (scope: TagScope) => {
    const value = createDraftLabel().trim();
    if (!value || creating) return;
    creating = true;

    // The add is dropped if another login takes over before it is sent.
    const session = queryAccountSession();
    try {
      if (!(await persistSelection())) return;

      const provisioned = await ensureTagSet.mutateAsync({ scope, session });
      if (!provisioned.definition) return;

      const created = await addOption.mutateAsync({
        session,
        propertyDefinitionId: provisioned.definition.id,
        body: {
          type: 'select_string',
          option: {
            value,
            display_order: nextDisplayOrder(provisioned.options),
            color: selectedColor(),
          },
        },
      });
      // A tag made under the login that left is not applied under the next.
      if (queryAccountSession() !== session) return;
      await props.docTags.applyTag(scope, created.id);
      props.onClose();
    } catch (error) {
      console.error('Failed to create tag', error);
    } finally {
      creating = false;
    }
  };

  const handleCreateKeyDown = (event: KeyboardEvent) => {
    const step = createStep();
    if (!step) return;
    // Native buttons own activation; Enter on Back must not advance the flow.
    if (
      event.target instanceof Element &&
      event.target.closest('button') &&
      (event.key === 'Enter' || event.key === ' ')
    )
      return;

    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      backFromCreate();
      return;
    }

    const count = createItemCount();
    if (count === 0) return;

    if (event.key === 'ArrowDown' || (event.ctrlKey && event.key === 'j')) {
      event.preventDefault();
      if (step === 'color') {
        setSelectedColorIndex((prev) => (prev + 1) % count);
      } else {
        setSelectedScopeIndex((prev) => (prev + 1) % count);
      }
    } else if (
      event.key === 'ArrowUp' ||
      (event.ctrlKey && event.key === 'k')
    ) {
      event.preventDefault();
      if (step === 'color') {
        setSelectedColorIndex((prev) => (prev - 1 + count) % count);
      } else {
        setSelectedScopeIndex((prev) => (prev - 1 + count) % count);
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (step === 'color') {
        setCreateStep('scope');
      } else {
        const scope = scopeOptions()[selectedScopeIndex()]?.scope;
        if (scope) fireAndForget(createTag(scope), 'tag-picker');
      }
    }
  };

  const dropdown = useDropdownSearch({
    itemCount: () =>
      filteredItems().length +
      (showClearAllRow() ? 1 : 0) +
      (showCreateRow() ? 1 : 0),
    onSelect: (index, event) => {
      if (showCreateRow() && index === createRowIndex()) {
        beginCreate();
        return;
      }

      if (showClearAllRow() && index === clearAllRowIndex()) {
        clearAll();
        return;
      }

      const item = filteredItems()[index];
      if (item) pick(item, event);
    },
    onClose: () => (props.confirmsWithDone ? props.onClose() : saveAndClose()),
    enableNumericHotkeys: false,
  });

  // Reset selected index to top when search term or list changes.
  createEffect(() => {
    if (createStep()) return;
    search();
    filteredItems().length;
    dropdown.setSelectedIndex(0);
  });

  createEffect(() => {
    if (createStep()) return;
    const index = dropdown.selectedIndex();
    if (!dropdown.keyboardMode() || !scrollContainerRef) return;

    const row = scrollContainerRef.querySelector<HTMLDivElement>(
      `[data-tag-index="${index}"]`
    );
    row?.scrollIntoView({ block: 'nearest' });
  });

  const handleKeyDown = (event: KeyboardEvent) => {
    if (saved()) return;
    if (createStep()) {
      handleCreateKeyDown(event);
      return;
    }
    dropdown.handleKeyDown(event);
  };

  if (props.keyboardTarget !== 'local') {
    onMount(() => {
      document.addEventListener('keydown', handleKeyDown);
    });
    onCleanup(() => {
      document.removeEventListener('keydown', handleKeyDown);
    });
  }

  return {
    handleKeyDown,
    search,
    setSearch: (value: string) => {
      setSearch(value);
      dropdown.setSearchQuery(value);
    },
    isSelected,
    toggleSelected,
    pick,
    clearAll,
    persistSelection,
    saveAndClose,
    filteredItems,
    selectedAtOpenItems,
    remainingItemsForScope,
    hasTags: () => initialTagState().items.length > 0,
    showCreateRow,
    showClearAllRow,
    showCreateRowDivider,
    itemIndex,
    clearAllRowIndex,
    createRowIndex,
    createLabel,
    teamName,
    scopeOptions,
    createStep,
    setCreateStep,
    createDraftLabel,
    selectedColorIndex,
    setSelectedColorIndex,
    selectedScopeIndex,
    setSelectedScopeIndex,
    creating: () => addOption.isPending || ensureTagSet.isPending,
    beginCreate,
    backFromCreate,
    beginEdit,
    openTaggedItems,
    createTag,
    dropdown,
    setScrollContainer: (element: HTMLDivElement) => {
      scrollContainerRef = element;
    },
  };
}

export type TagPickerSession = ReturnType<typeof createTagPickerSession>;
