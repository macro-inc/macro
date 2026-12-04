import {
  type ListControlOption,
  type ListFilterGroup,
  nextGroupSelection,
} from '@app/components/view-shell';
import { FilterOptionList } from '@app/features/next-soup/soup-view/filters-bar/filter-menu';
import type { SearchableOptionSource } from '@app/features/next-soup/soup-view/filters-bar/option-source';
import { SearchableMultiSelectInline } from '@app/features/next-soup/soup-view/filters-bar/searchable-multi-select';
import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { Button, Dropdown, Layer, Tabs } from '@ui';
import { createMemo, createSignal, type JSX, onCleanup, Show } from 'solid-js';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import type { DriveShareScope } from '../../core/drive-share-provenance';
import {
  type DriveFilterGroupId,
  useDriveFilters,
} from '../../filters/use-drive-filters';
import { createDriveAskAi } from '../../primitives/drive-ask-ai';
import { folderToProjectEntity } from '../shared/use-drive-display-items';

type DriveFilters = ReturnType<typeof useDriveFilters>;
type DriveFilterGroup = ListFilterGroup<DriveFilterGroupId, string>;

const TEST_IDS: Record<DriveFilterGroupId, string> = {
  type: 'drive-filter-type',
  'created-by': 'drive-filter-people',
  modified: 'drive-filter-modified',
  scope: 'drive-filter-source',
  tags: 'drive-filter-tags',
};

type FilterPillProps = {
  label: string;
  activeLabel?: string;
  active: boolean;
  onClear?: () => void;
  testId?: string;
};

function FilterPillTrigger(props: FilterPillProps) {
  let root: HTMLSpanElement | undefined;
  // Clearing swaps the active pill for the inactive trigger; keep keyboard
  // focus on the pill instead of losing it with the removed button.
  const clear = () => {
    props.onClear?.();
    queueMicrotask(() => root?.querySelector<HTMLElement>('button')?.focus());
  };
  return (
    <span ref={root} class="inline-flex">
      <Show
        when={props.active}
        fallback={
          <span data-testid={props.testId} class="inline-flex">
            <Dropdown.Trigger
              as={Button}
              variant="secondary"
              size="sm"
              class="max-w-52 text-xs"
            >
              <span class="truncate">{props.label}</span>
              <CaretDownIcon
                class="size-3 shrink-0 opacity-75"
                aria-hidden="true"
              />
            </Dropdown.Trigger>
          </span>
        }
      >
        <Layer depth={2}>
          <div
            data-testid={props.testId}
            class="inline-flex h-8 max-w-52 items-stretch overflow-clip rounded-full border border-accent/35 bg-accent/12 text-xs text-accent select-none"
          >
            <Dropdown.Trigger
              as="button"
              type="button"
              class="inline-flex min-w-0 items-center gap-1.5 px-2.5 font-medium outline-none transition-colors hover:bg-accent/15 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
            >
              <span class="truncate">{props.activeLabel ?? props.label}</span>
            </Dropdown.Trigger>
            <Show when={props.onClear}>
              <div class="w-px shrink-0 self-stretch bg-accent/25" />
              <button
                type="button"
                aria-label={t('drive.activeFilterRemove', {
                  label: props.label,
                })}
                class="inline-flex items-center justify-center px-1.5 text-accent/80 transition-colors hover:bg-accent/18 hover:text-accent outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
                onClick={(event) => {
                  event.stopPropagation();
                  clear();
                }}
              >
                <CloseIcon class="size-3" aria-hidden="true" />
              </button>
            </Show>
          </div>
        </Layer>
      </Show>
    </span>
  );
}

/**
 * The searchable picker the app's filter menu shows for a group with a search
 * box (Tags, People), drawn as this button's own menu: a fixed-width list
 * whose long names truncate, fed by the group's options or bounded source.
 */
function SearchableGroupMenu(props: {
  group: DriveFilterGroup;
  source?: SearchableOptionSource<string>;
  activeIds: () => string[];
  onChange: (ids: string[], options: ListControlOption<string>[]) => void;
  close: () => void;
  inputRef: (element: HTMLInputElement) => void;
}) {
  const options = () => props.source?.options() ?? props.group.options;
  return (
    <SearchableMultiSelectInline
      source={props.source}
      options={options}
      activeIds={props.activeIds}
      onChange={(ids) => props.onChange(ids, options())}
      onSelectionComplete={props.close}
      placeholder={props.group.searchPlaceholder}
      createOption={props.group.createOption}
      preserveOrder={props.group.preserveOrder}
      footer={props.group.footer}
      inputRef={props.inputRef}
    />
  );
}

/**
 * One filter's button on the row. Its menu is the one the app's shared filter
 * menu (`ListFilterDropdown`) shows for that group, opened straight from the
 * button instead of from a submenu.
 */
function DriveFilterButton(props: {
  group: DriveFilterGroup;
  filters: DriveFilters;
  /** Hands the bar a way to open this menu (the filter hotkey). */
  registerOpen: (open: () => void) => () => void;
}) {
  const filters = props.filters;
  const id = props.group.id;
  const [isOpen, setIsOpen] = createSignal(false);
  const activeIds = () => [...filters.selectedIds(id)];
  // Built once per button, as the shared menu builds one per submenu: it
  // reads only while the menu is open.
  const source = props.group.createSource?.(activeIds, isOpen);
  const setOpen = (open: boolean) => {
    setIsOpen(open);
    // Each opening starts from an empty search.
    if (!open) source?.setSearch('');
  };
  // The open state lives in the button, so a button that goes away (Type
  // leaving on Recent) takes its open menu with it.
  onCleanup(props.registerOpen(() => setOpen(true)));
  let searchInput: HTMLInputElement | undefined;

  const setGroupIds = (
    ids: readonly string[],
    options: readonly ListControlOption<string>[] = props.group.options
  ) => {
    const next = nextGroupSelection(filters.selectedIds(id), ids, options);
    if (next) filters.setGroupSelection(id, next);
  };

  const selected = () =>
    filters
      .selectedIds(id)
      .filter((value) => value !== props.group.defaultOptionId);
  const labelOf = (value: string) =>
    id === 'created-by'
      ? filters.creatorLabel(value)
      : (props.group.options.find((option) => option.id === value)?.label ??
        value);
  const activeLabel = () => {
    const ids = selected();
    if (ids.length === 0) return undefined;
    const first = labelOf(ids[0]);
    return ids.length === 1 ? first : `${first} +${ids.length - 1}`;
  };

  const onSelect = (value: string) => {
    if (props.group.selectionMode === 'single') {
      // The radio list reports only a new value; the pill's × clears one.
      filters.setSelected(id, value, true);
      return;
    }
    filters.setSelected(id, value, !filters.isSelected(id, value));
  };

  const searchable = () => Boolean(props.group.searchPlaceholder);

  return (
    <Dropdown open={isOpen()} onOpenChange={setOpen} placement="bottom-start">
      <FilterPillTrigger
        testId={TEST_IDS[id]}
        label={props.group.label}
        activeLabel={activeLabel()}
        active={selected().length > 0}
        onClear={() => filters.clearGroup(id)}
      />
      <Show
        when={searchable()}
        fallback={
          <Dropdown.Content class="max-h-80 min-w-44 overflow-y-auto">
            <FilterOptionList
              options={props.group.options}
              selectionMode={props.group.selectionMode}
              isSelected={(value) => filters.isSelected(id, value)}
              onSelect={onSelect}
              onOnly={(value) => setGroupIds([value])}
              closeOnSelect
            />
          </Dropdown.Content>
        }
      >
        <Dropdown.Content
          class="w-65 max-w-[90vw]"
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            // Kobalte focuses the menu itself on a deferred tick; land after it.
            setTimeout(() =>
              requestAnimationFrame(() => {
                if (searchInput?.isConnected)
                  searchInput.focus({ preventScroll: true });
              })
            );
          }}
        >
          <Dropdown.Group class="p-0 gap-0">
            <SearchableGroupMenu
              group={props.group}
              source={source}
              activeIds={activeIds}
              onChange={setGroupIds}
              close={() => setOpen(false)}
              inputRef={(element) => {
                searchInput = element;
              }}
            />
          </Dropdown.Group>
        </Dropdown.Content>
      </Show>
    </Dropdown>
  );
}

/**
 * Secondary desktop row directly below Drive's top header: Ask AI, the Shared
 * with me scope switcher, then a button per filter (Type, People, Modified,
 * Source and, when tags exist, Tags), each opening that filter's menu from the
 * app's shared filter menu.
 */
export function DriveDesktopFilterBar(props: {
  /** Receives the filter hotkey's action, which reports whether it opened a menu. */
  registerOpenFilter?: (open: () => boolean) => void;
}) {
  const { state, sidebar } = useDriveView();
  const { host, selectedEntities } = useDriveRedesign();
  const filters = useDriveFilters();
  const askAi = createDriveAskAi(host.askAi, 'drive-ask-ai');

  const activeFolder = createMemo(() => {
    const id = state.projectId();
    if (!id) return undefined;
    const found = sidebar.folders().find((folder) => folder.id === id);
    return found ? folderToProjectEntity(found) : undefined;
  });

  const handleAskAi = () =>
    askAi.ask({
      selected: selectedEntities(),
      folder: activeFolder(),
      location: state.value().location,
      shareScope: filters.shareScope(),
      searchQuery: state.value().search,
    });

  const group = (id: DriveFilterGroupId) =>
    filters.groups().find((candidate) => candidate.id === id);
  const openers: Partial<Record<DriveFilterGroupId, () => void>> = {};
  const registerOpen = (id: DriveFilterGroupId) => (open: () => void) => {
    openers[id] = open;
    return () => {
      if (openers[id] === open) delete openers[id];
    };
  };
  // The filter hotkey opens the first filter: Type, or Source where Type
  // isn't offered.
  props.registerOpenFilter?.(() => {
    const open = openers.type ?? openers.scope;
    open?.();
    return Boolean(open);
  });

  // A button stays mounted while its group is offered, so its open menu
  // survives the group's options updating.
  const button = (id: DriveFilterGroupId): JSX.Element => (
    <Show when={group(id)}>
      {(current) => (
        <DriveFilterButton
          group={current()}
          filters={filters}
          registerOpen={registerOpen(id)}
        />
      )}
    </Show>
  );

  return (
    <div
      role="toolbar"
      aria-label={t('drive.viewOptions')}
      data-testid="drive-filter-bar"
      class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge-muted bg-panel/45 px-4 py-2"
    >
      <Button
        variant="secondary"
        size="sm"
        data-testid="drive-ask-ai"
        tooltip={t('drive.askAiTooltip')}
        disabled={askAi.pending()}
        class="text-xs font-medium text-ink"
        onClick={handleAskAi}
      >
        <SparkleIcon class="size-3.5 shrink-0 text-accent" aria-hidden="true" />
        <span>{t('drive.askAi')}</span>
      </Button>

      <div class="h-4 w-px shrink-0 bg-edge-muted" aria-hidden="true" />

      <Show when={filters.isShared()}>
        <Tabs<DriveShareScope>
          size="sm"
          aria-label={t('drive.sharedScopeLabel')}
          data-testid="drive-share-scope-tabs"
          value={filters.shareScope()}
          onChange={(value) => filters.setShareScope(value)}
          options={[
            { value: 'all', label: t('drive.sharedScopeAll') },
            { value: 'direct', label: t('drive.sharedScopeDirect') },
            {
              value: 'team_or_channel',
              label: t('drive.sharedScopeTeamOrChannel'),
            },
          ]}
        />
        <div class="h-4 w-px shrink-0 bg-edge-muted" aria-hidden="true" />
      </Show>

      {button('type')}
      {button('created-by')}
      {button('modified')}
      {button('scope')}
      {button('tags')}

      <Show when={filters.activeCount() > 0}>
        <Button
          variant="ghost"
          size="xs"
          class="text-xs text-ink-muted hover:text-ink"
          onClick={filters.clear}
        >
          {t('drive.clearAllFilters')}
        </Button>
      </Show>
    </div>
  );
}
