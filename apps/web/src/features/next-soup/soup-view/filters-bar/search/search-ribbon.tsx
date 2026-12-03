import {
  isAssignedToMe,
  pickSearchRibbonTab,
  SEARCH_RIBBON_TAB_LABELS,
  SEARCH_RIBBON_TABS,
  type SearchRibbonFilter,
  type SearchRibbonTab,
  searchRibbonFilters,
  searchRibbonStarter,
  searchRibbonTab,
  toggleAssignedToMe,
} from '@app/features/next-soup/core/search-ribbon';
import {
  replaceSearchOperator,
  SEARCH_DATE_SPANS,
  searchStarterLabel,
  searchStarterValues,
  startSearchOperator,
} from '@app/features/next-soup/core/search-starters';
import { t } from '@app/lib/i18n';
import { CollapsibleToolbarItem } from '@components/app/split-layout/components/CollapsibleItem';
import {
  SplitToolbarLeft,
  SplitToolbarRight,
} from '@components/app/split-layout/components/SplitToolbar';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button, cn, Dropdown, SingleSelectCheck, Tabs } from '@ui';
import { createMemo, For, Match, Show, Switch } from 'solid-js';
import {
  type SoupViewContextValues,
  useSoupView,
} from '../../soup-view-context';

/** The search field the ribbon reads and writes. */
export type SearchRibbonField = Pick<
  SoupViewContextValues,
  'searchText' | 'setSearchText' | 'searchBindings' | 'focusSearchField'
>;

/**
 * The desktop Search view's ribbon under typed search: a tab per kind of
 * item on the toolbar's left, and on its right the filters that kind is
 * searched by, each a press away. Every control writes operators into the
 * field (`core/search-ribbon.ts`), which stays the search's only source, so
 * the ribbon and the typed text never disagree. The toolbar's left region
 * sizes to its content, so the tabs collapse to a menu through the toolbar's
 * priority collapse when the split is too narrow, never by a width query.
 */
export function SearchRibbon() {
  return <SearchRibbonBar field={useSoupView()} />;
}

/** The ribbon over any search field, for the view and its browser fixture. */
export function SearchRibbonBar(props: { field: SearchRibbonField }) {
  const soup = props.field;
  const text = () => soup.searchText();
  const bindings = () => soup.searchBindings();
  const tab = createMemo(() => searchRibbonTab(text(), bindings()));
  const filters = createMemo(() =>
    searchRibbonFilters(text(), tab() ?? 'all', bindings())
  );
  const tabOptions = () =>
    SEARCH_RIBBON_TABS.map((value) => ({
      value,
      label: t(SEARCH_RIBBON_TAB_LABELS[value]),
    }));
  const pickTab = (value: SearchRibbonTab) =>
    soup.setSearchText(pickSearchRibbonTab(text(), value, bindings()));

  return (
    <>
      <SplitToolbarLeft>
        <CollapsibleToolbarItem id="search-ribbon-tabs" priority={0}>
          {(collapsed) => (
            <Show
              when={!collapsed()}
              fallback={
                <CollapsedRibbonTabs
                  tab={tab()}
                  options={tabOptions()}
                  onPick={pickTab}
                />
              }
            >
              <Tabs
                aria-label={t('searchOperators.ribbonKinds')}
                size="sm"
                options={tabOptions()}
                value={tab()}
                onChange={pickTab}
              />
            </Show>
          )}
        </CollapsibleToolbarItem>
      </SplitToolbarLeft>
      <SplitToolbarRight>
        <div
          role="group"
          aria-label={t('searchOperators.ribbonFilters')}
          class="flex items-center gap-2"
        >
          <For each={filters()}>
            {(filter) => <RibbonFilter field={soup} filter={filter} />}
          </For>
        </div>
      </SplitToolbarRight>
    </>
  );
}

/** The kinds as a menu, for a split too narrow for every tab. */
function CollapsedRibbonTabs(props: {
  tab: SearchRibbonTab | undefined;
  options: { value: SearchRibbonTab; label: string }[];
  onPick: (tab: SearchRibbonTab) => void;
}) {
  const selected = () =>
    props.options.find((option) => option.value === props.tab);
  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger variant="secondary" size="sm">
        {selected()?.label ?? t('searchOperators.starterType')}
        <CaretDownIcon aria-hidden="true" class="size-3 text-ink-extra-muted" />
      </Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.Group>
          <For each={props.options}>
            {(option) => (
              <Dropdown.Item
                onSelect={() => {
                  // As a tab: picking the kind already picked changes nothing.
                  if (option.value !== props.tab) props.onPick(option.value);
                }}
              >
                <span class="flex-1 truncate">{option.label}</span>
                <SingleSelectCheck active={props.tab === option.value} />
              </Dropdown.Item>
            )}
          </For>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * One filter: Unread and Assigned to me toggle their operator, Date picks a
 * span from its menu, and the rest write their operator at the field's end
 * and give it the keyboard, where the field's suggestions list its values.
 * A filter the text sets shows its value.
 */
function RibbonFilter(props: {
  field: SearchRibbonField;
  filter: SearchRibbonFilter;
}) {
  const soup = props.field;
  const text = () => soup.searchText();
  const bindings = () => soup.searchBindings();
  const starter = () => searchRibbonStarter(props.filter);
  const values = () => searchStarterValues(text(), starter(), bindings());
  const label = () => searchStarterLabel(starter(), values());

  return (
    <Switch>
      <Match when={props.filter === 'unread'}>
        <Button
          variant="secondary"
          size="sm"
          aria-pressed={values().length > 0}
          onClick={() =>
            soup.setSearchText(
              startSearchOperator(text(), 'unread', bindings())
            )
          }
        >
          {t('searchOperators.starterUnread')}
        </Button>
      </Match>
      <Match when={props.filter === 'assignedToMe'}>
        <Button
          variant="secondary"
          size="sm"
          aria-pressed={isAssignedToMe(text(), bindings())}
          onClick={() =>
            soup.setSearchText(toggleAssignedToMe(text(), bindings()))
          }
        >
          {t('searchOperators.assignedToMe')}
        </Button>
      </Match>
      <Match when={props.filter === 'date'}>
        <DateFilter field={soup} label={label()} set={values().length > 0} />
      </Match>
      <Match when={true}>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            soup.setSearchText(
              startSearchOperator(text(), starter(), bindings())
            );
            soup.focusSearchField();
          }}
        >
          <FilterLabel label={label()} set={values().length > 0} />
          <CaretDownIcon
            aria-hidden="true"
            class="size-3 text-ink-extra-muted"
          />
        </Button>
      </Match>
    </Switch>
  );
}

/** A filter's name, or once set its value, in accent ink, as on the phone. */
function FilterLabel(props: { label: string; set: boolean }) {
  return (
    <span class={cn('max-w-40 truncate', props.set && 'text-accent-ink')}>
      {props.label}
    </span>
  );
}

/** Date's spans, written as `newer_than:`; the span set picks it off. */
function DateFilter(props: {
  field: SearchRibbonField;
  label: string;
  set: boolean;
}) {
  const soup = props.field;
  // Only a `newer_than:` is one of the menu's spans: `older_than:7d` isn't.
  const span = () => {
    const set = searchStarterValues(
      soup.searchText(),
      'date',
      soup.searchBindings()
    ).at(-1);
    return set?.name === 'newer_than' ? set.value.toLowerCase() : undefined;
  };
  const pick = (value: string) =>
    soup.setSearchText(
      replaceSearchOperator(
        soup.searchText(),
        'date',
        span() === value ? undefined : `newer_than:${value}`,
        soup.searchBindings()
      )
    );
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger variant="secondary" size="sm">
        <FilterLabel label={props.label} set={props.set} />
        <CaretDownIcon aria-hidden="true" class="size-3 text-ink-extra-muted" />
      </Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.Group>
          <For each={SEARCH_DATE_SPANS}>
            {(option) => (
              <Dropdown.Item onSelect={() => pick(option.value)}>
                <span class="flex-1 truncate">{t(option.label)}</span>
                <SingleSelectCheck active={span() === option.value} />
              </Dropdown.Item>
            )}
          </For>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
