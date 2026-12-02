import {
  isAssignedToMe,
  pickSearchRibbonTab,
  SEARCH_RIBBON_FILTERS,
  SEARCH_RIBBON_TAB_LABELS,
  SEARCH_RIBBON_TABS,
  type SearchRibbonFilter,
  type SearchRibbonTab,
  searchRibbonStarter,
  searchRibbonTab,
  toggleAssignedToMe,
} from '@app/features/next-soup/core/search-ribbon';
import {
  replaceSearchOperator,
  SEARCH_DATE_SPANS,
  searchStarterApplies,
  searchStarterLabel,
  searchStarterValues,
  startSearchOperator,
} from '@app/features/next-soup/core/search-starters';
import { t } from '@app/lib/i18n';
import { SplitToolbarLeft } from '@components/app/split-layout/components/SplitToolbar';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button, cn, Dropdown, SingleSelectCheck, Tabs } from '@ui';
import { createMemo, For, Match, Switch } from 'solid-js';
import { useSoupView } from '../../soup-view-context';

/**
 * The desktop Search view's ribbon under typed search: a tab per kind of
 * item, and the filters that kind is searched by, each a press away. Every
 * control writes operators into the field (`core/search-ribbon.ts`), which
 * stays the search's only source, so the ribbon and the typed text never
 * disagree.
 */
export function SearchRibbon() {
  const soup = useSoupView();
  const text = () => soup.searchText();
  const bindings = () => soup.searchBindings();
  const tab = createMemo(() => searchRibbonTab(text(), bindings()));
  const filters = createMemo(() =>
    // A filter the kinds left can't meet would be read as a word, so it is
    // left out, unless the text already sets it and it can be taken off.
    SEARCH_RIBBON_FILTERS[tab() ?? 'all'].filter((filter) => {
      const starter = searchRibbonStarter(filter);
      return (
        searchStarterApplies(text(), starter, bindings()) ||
        searchStarterValues(text(), starter, bindings()).length > 0
      );
    })
  );
  const tabOptions = () =>
    SEARCH_RIBBON_TABS.map((value) => ({
      value,
      label: t(SEARCH_RIBBON_TAB_LABELS[value]),
    }));
  const pickTab = (value: SearchRibbonTab) =>
    soup.setSearchText(pickSearchRibbonTab(text(), value, bindings()));

  return (
    <SplitToolbarLeft>
      <div class="@container/search-ribbon flex w-full min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <Tabs
          aria-label={t('searchOperators.ribbonKinds')}
          class="shrink-0 @max-[720px]/search-ribbon:hidden"
          size="sm"
          options={tabOptions()}
          value={tab()}
          onChange={pickTab}
        />
        <CollapsedRibbonTabs
          class="@min-[721px]/search-ribbon:hidden"
          tab={tab()}
          options={tabOptions()}
          onPick={pickTab}
        />
        <div class="grow" />
        <div
          role="group"
          aria-label={t('searchOperators.ribbonFilters')}
          class="flex flex-wrap items-center gap-2"
        >
          <For each={filters()}>
            {(filter) => <RibbonFilter filter={filter} />}
          </For>
        </div>
      </div>
    </SplitToolbarLeft>
  );
}

/** The kinds as a menu, for a split too narrow for every tab. */
function CollapsedRibbonTabs(props: {
  class: string;
  tab: SearchRibbonTab | undefined;
  options: { value: SearchRibbonTab; label: string }[];
  onPick: (tab: SearchRibbonTab) => void;
}) {
  const selected = () =>
    props.options.find((option) => option.value === props.tab);
  return (
    <div class={props.class}>
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          aria-label={t('searchOperators.ribbonKinds')}
          variant="secondary"
          size="sm"
        >
          {selected()?.label ?? t('searchOperators.starterType')}
          <CaretDownIcon
            aria-hidden="true"
            class="size-3 text-ink-extra-muted"
          />
        </Dropdown.Trigger>
        <Dropdown.Content>
          <Dropdown.Group>
            <For each={props.options}>
              {(option) => (
                <Dropdown.Item onSelect={() => props.onPick(option.value)}>
                  <span class="flex-1 truncate">{option.label}</span>
                  <SingleSelectCheck active={props.tab === option.value} />
                </Dropdown.Item>
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </div>
  );
}

/**
 * One filter: Unread and Assigned to me toggle their operator, Date picks a
 * span from its menu, and the rest write their operator at the field's end
 * and give it the keyboard, where the field's suggestions list its values.
 * A filter the text sets shows its value.
 */
function RibbonFilter(props: { filter: SearchRibbonFilter }) {
  const soup = useSoupView();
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
        <DateFilter label={label()} set={values().length > 0} />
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
function DateFilter(props: { label: string; set: boolean }) {
  const soup = useSoupView();
  const span = () =>
    searchStarterValues(soup.searchText(), 'date', soup.searchBindings())
      .at(-1)
      ?.value.toLowerCase();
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
