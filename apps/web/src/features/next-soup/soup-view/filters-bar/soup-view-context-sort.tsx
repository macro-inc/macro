import type { ListView } from '@app/constants/list-views';
import { SortDropdown } from '@app/features/next-soup/soup-view/filters-bar/sort-dropdown';
import {
  CHANNEL_SORT_OPTIONS,
  CRM_COMPANY_SORT_OPTIONS,
  CRM_PEOPLE_SORT_OPTIONS,
  DEFAULT_SORT_OPTIONS,
  DOCUMENT_SORT_OPTIONS,
  EMAIL_SORT_OPTIONS,
  isSortOptionActive,
  type SortOption,
  sortOptionToEntry,
  TASK_SORT_OPTIONS,
} from '@app/features/next-soup/soup-view/sort-options';
import { useSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import {
  type Accessor,
  createMemo,
  createSignal,
  Match,
  Switch,
} from 'solid-js';

type SortOpenProps = {
  grouped?: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
};

export const SoupViewContextSort = (props: { grouped?: boolean } = {}) => {
  const panel = useSplitPanelOrThrow();

  const [sortOpen, setSortOpen] = createSignal(false);

  registerHotkey({
    hotkey: 's',
    scopeId: panel.splitHotkeyScope,
    description: 'Open sort menu',
    hotkeyToken: TOKENS.soup.sort,
    keyDownHandler: () => {
      setSortOpen(true);
      return true;
    },
  });

  const component = createMemo(() => {
    const content = panel.handle.content();

    if (content.type !== 'component') return;

    return content.id;
  });

  const isComponentListView = (listView: ListView) => {
    return component() === listView;
  };

  const openProps = (): SortOpenProps => ({
    grouped: props.grouped,
    open: sortOpen(),
    onOpenChange: setSortOpen,
  });

  return (
    <Switch>
      <Match when={isComponentListView('home')}>
        <ViewSort {...openProps()} options={DEFAULT_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('agents')}>
        <ViewSort {...openProps()} options={DEFAULT_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('mail')}>
        <ViewSort {...openProps()} options={EMAIL_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('documents')}>
        <ViewSort {...openProps()} options={DOCUMENT_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('tasks')}>
        <ViewSort {...openProps()} options={TASK_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('channels')}>
        <ViewSort {...openProps()} options={CHANNEL_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('calls')}>
        <ViewSort {...openProps()} options={DEFAULT_SORT_OPTIONS} />
      </Match>
      <Match when={isComponentListView('companies')}>
        <CompaniesSort {...openProps()} />
      </Match>
      <Match when={isComponentListView('folders')}>
        <ViewSort {...openProps()} options={DEFAULT_SORT_OPTIONS} />
      </Match>
      <Match when={component() === 'tag'}>
        <ViewSort {...openProps()} options={DEFAULT_SORT_OPTIONS} />
      </Match>
    </Switch>
  );
};

const useSortDropdown = (
  options: Accessor<SortOption[]> | SortOption[] = DEFAULT_SORT_OPTIONS
) => {
  const { soup } = useSoupView();

  const isActive = (option: SortOption) =>
    isSortOptionActive(soup.sort.active()[0], option);

  const onSelect = (option: SortOption) => {
    soup.sort.setAll([sortOptionToEntry(option)]);
  };

  const resolvedOptions =
    typeof options === 'function' ? options : () => options;

  return { isActive, onSelect, options: resolvedOptions };
};

const ViewSort = (props: SortOpenProps & { options: SortOption[] }) => {
  const sort = useSortDropdown(() => props.options);

  return (
    <SortDropdown
      grouped={props.grouped}
      isActive={sort.isActive}
      onSelect={sort.onSelect}
      options={sort.options()}
      open={props.open}
      onOpenChange={props.onOpenChange}
    />
  );
};

const CompaniesSort = (props: SortOpenProps) => {
  const { activeTab } = useSoupView();
  const sort = useSortDropdown(() =>
    activeTab() === 'people'
      ? CRM_PEOPLE_SORT_OPTIONS
      : CRM_COMPANY_SORT_OPTIONS
  );

  return (
    <SortDropdown
      grouped={props.grouped}
      isActive={sort.isActive}
      onSelect={sort.onSelect}
      options={sort.options()}
      open={props.open}
      onOpenChange={props.onOpenChange}
    />
  );
};
