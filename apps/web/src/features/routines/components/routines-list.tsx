import { useViewTabHotkeys } from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { t } from '@app/lib/i18n';
import {
  splitRootScope,
  useSplitPanel,
} from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Button, Tabs, ToggleSwitch } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  type Component,
  children,
  createSignal,
  For,
  type JSX,
  Match,
  type ParentProps,
  Show,
  type Signal,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { RoutineTemplate } from '../core/routine-templates';
import type { RoutineRow } from '../core/types';
import type { RoutineListTab } from '../routine-navigation';
import {
  RoutineCardGrid,
  RoutineCardSections,
  RoutinesEmpty,
} from './routine-cards';
import { RoutineSurface } from './routine-editor';
import type { RoutineRowMenuActions } from './routine-row-menu';
import { RoutineTemplateStrip } from './routine-template-strip';

/** What the suggestions row needs from the routines list. */
export type RoutinesDiscoverHost = {
  /** The person has no routines yet, so suggestions are where to start. */
  empty: boolean;
};

/**
 * Suggestions on the Routines page: one row above the list, and a Discover
 * tab with all of them.
 */
export type RoutinesDiscover = {
  /** The row above the list on All; `openDiscover` switches to Discover. */
  row(openDiscover: () => void, host: RoutinesDiscoverHost): JSX.Element;
  /**
   * Discover in place of the list, narrowed by the list's search. What it
   * shows counts as seen.
   */
  page(search: Accessor<string>): JSX.Element;
  /** Discover has something the person hasn't seen there. */
  unseen(): boolean;
};

/** The touch list's frame: its header, tabs, search and New button. */
export type RoutinesListMobileLayoutProps = ParentProps<{
  leading?: JSX.Element;
  discover: boolean;
  tab: RoutineListTab;
  search: Signal<string>;
  onTabChange(tab: RoutineListTab): void;
  onCreate(): void;
  registerSearchFocus?: (focus: () => void) => void;
}>;

type Group = {
  key: 'activity' | 'schedule';
  title: string;
  rows: RoutineRow[];
};

export function RoutinesList(props: {
  rows: RoutineRow[];
  loading: boolean;
  error: boolean;
  pendingId?: string;
  /** Frames the list on touch; touch shows the bare list without one. */
  mobileLayout?: Component<RoutinesListMobileLayoutProps>;
  mobileLeading?: JSX.Element;
  /** Kept by the host while the selected routine replaces the list. */
  search?: Signal<string>;
  registerSearchFocus?: (focus: () => void) => void;
  onCreate: () => void;
  onOpen: (id: string, history?: boolean) => void;
  onToggle: (row: RoutineRow) => void;
  onRetry: () => void;
  /** A draft form above the desktop All view's suggestions. */
  composer?: JSX.Element;
  /** What each row's context menu does; absent where rows have none. */
  menu?: RoutineRowMenuActions;
  /**
   * Templates to start from, above the list; absent where none are offered.
   * Suggestions take their place where they are on.
   */
  templates?: RoutineTemplate[];
  onTemplate?: (template: RoutineTemplate) => void;
  /** Suggestions and the Discover tab; absent where they are off. */
  discover?: RoutinesDiscover;
  tab?: RoutineListTab;
  onTabChange?: (tab: RoutineListTab) => void;
  /** What a routine spent on AI lately, as text; absent where not shown. */
  usage?: (id: string) => string | undefined;
}) {
  const searchState = props.search ?? createSignal('');
  const [search, setSearch] = searchState;
  const [localTab, setLocalTab] = createSignal<RoutineListTab>('all');
  const [enabledOnly, setEnabledOnly] = createSignal(false);
  const showing = () => (props.discover ? (props.tab ?? localTab()) : 'all');
  const setShow = (next: RoutineListTab) => {
    if (next === showing()) return;
    if (props.onTabChange) props.onTabChange(next);
    else setLocalTab(next);
  };
  let list: HTMLDivElement | undefined;
  const matches = (row: RoutineRow) =>
    (!enabledOnly() || row.enabled) &&
    `${row.name} ${row.whenDetails ?? row.when} ${row.does}`
      .toLowerCase()
      .includes(search().trim().toLowerCase());
  // A routine shows for its own match or for one of what its runs created.
  const filtered = () =>
    props.rows.filter((row) => matches(row) || row.children.some(matches));
  const groups = (): Group[] =>
    (['activity', 'schedule'] as const)
      .map((key) => ({
        key,
        title:
          key === 'activity'
            ? t('routinesList.activity')
            : t('routinesList.schedule'),
        rows: filtered().filter((row) => row.group === key),
      }))
      .filter((group) => group.rows.length > 0);
  // What the suggestions row asks of the list.
  const discoverHost: RoutinesDiscoverHost = {
    get empty() {
      return props.rows.length === 0 && !props.loading && !props.error;
    },
  };
  const tabIds = (): RoutineListTab[] =>
    props.discover ? ['all', 'discover'] : [];
  const [tabsElement, setTabsElement] = createSignal<HTMLElement>();
  const panel = useSplitPanel();
  if (panel) {
    useViewTabHotkeys<RoutineListTab>({
      scopeId: splitRootScope(panel),
      enabled: panel.isPanelActive,
      tabs: tabsElement,
      ids: tabIds,
      activeId: showing,
      setActiveId: setShow,
      label: (tab) =>
        tab === 'all'
          ? t('routinesList.all')
          : t('routineSuggestions.discover'),
    });
  }
  const tabs = (): JSX.Element => (
    <Tabs
      aria-label={t('routinesList.showLabel')}
      ref={setTabsElement}
      options={[
        {
          value: 'all',
          label: t('routinesList.all'),
          count: props.rows.length,
        },
        ...(props.discover
          ? [
              {
                value: 'discover' as const,
                label: t('routineSuggestions.discover'),
                dot:
                  showing() !== 'discover' && props.discover.unseen()
                    ? ('violet' as const)
                    : undefined,
              },
            ]
          : []),
      ]}
      value={showing()}
      onChange={setShow}
    />
  );
  const filter = () => (
    <Show when={props.rows.length > 0 || enabledOnly()}>
      <ToggleSwitch
        class="min-h-9 text-sm text-ink"
        label={t('routinesList.onOnly')}
        checked={enabledOnly()}
        onChange={setEnabledOnly}
      />
    </Show>
  );
  const body = (desktop: boolean) => (
    <div class="@container/routines min-h-0 min-w-0 flex-1 overflow-auto touch:pt-(--mobile-content-inset-top)">
      <div class="mx-auto w-full max-w-5xl px-4 pt-5 pb-6 touch:px-3 touch:pt-1 touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+1rem)]">
        <Show when={props.error && showing() === 'all'}>
          <div
            role="alert"
            class="mb-3 flex items-center justify-between gap-2 text-sm text-failure"
          >
            {t('routinesList.loadFailed')}
            <Button variant="ghost" size="sm" onClick={props.onRetry}>
              {t('routinesList.retry')}
            </Button>
          </div>
        </Show>
        <Show when={desktop}>
          <ComposerSlot
            hidden={showing() !== 'all' || Boolean(search().trim())}
          >
            {props.composer}
          </ComposerSlot>
        </Show>
        <Show
          when={showing() === 'discover' && props.discover}
          fallback={
            <RoutineCardsPage
              {...props}
              desktop={desktop}
              search={search()}
              enabledOnly={enabledOnly()}
              filter={desktop ? filter() : undefined}
              groups={groups()}
              empty={!filtered().length}
              listRef={(element) => (list = element)}
              onOpenDiscover={() => setShow('discover')}
              discoverHost={discoverHost}
            />
          }
        >
          {(discover) => discover().page(search)}
        </Show>
      </div>
    </div>
  );

  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col">
      <Show
        when={!isTouchDevice()}
        fallback={
          <Show when={props.mobileLayout} fallback={body(false)}>
            {(layout) => (
              <Dynamic
                component={layout()}
                leading={props.mobileLeading}
                discover={Boolean(props.discover)}
                tab={showing()}
                onTabChange={setShow}
                search={searchState}
                registerSearchFocus={props.registerSearchFocus}
                onCreate={props.onCreate}
              >
                {body(false)}
              </Dynamic>
            )}
          </Show>
        }
      >
        <ListHeader
          title={
            <div class="flex min-w-0 items-center gap-3">
              <h1 class="text-sm font-semibold text-ink">
                {t('routinesList.title')}
              </h1>
              <Show when={props.discover}>{tabs()}</Show>
            </div>
          }
        >
          <ViewCreateButton
            presentation="toolbar"
            aria-label={t('routinesList.create')}
            onClick={props.onCreate}
          />
          <ListHeaderSearch
            label={t('routinesList.search')}
            value={search()}
            onValueChange={setSearch}
            focusResults={() => list?.focus()}
            registerFocus={(focus) => props.registerSearchFocus?.(focus)}
          />
        </ListHeader>
        {body(true)}
      </Show>
    </div>
  );
}

type ListBodyProps = {
  desktop: boolean;
  loading: boolean;
  error: boolean;
  pendingId?: string;
  search: string;
  enabledOnly: boolean;
  filter?: JSX.Element;
  groups: Group[];
  empty: boolean;
  listRef(element: HTMLDivElement): void;
  onCreate: () => void;
  onOpen: (id: string, history?: boolean) => void;
  onToggle: (row: RoutineRow) => void;
  menu?: RoutineRowMenuActions;
  templates?: RoutineTemplate[];
  onTemplate?: (template: RoutineTemplate) => void;
  discover?: RoutinesDiscover;
  discoverHost: RoutinesDiscoverHost;
  onOpenDiscover(): void;
  usage?: (id: string) => string | undefined;
};

/**
 * Above the routines: the suggestions row, else the templates strip. Both
 * stay out of the way of a search.
 */
function RoutinesAbove(props: ListBodyProps) {
  return (
    <Show
      when={props.discover}
      fallback={
        <Show when={(props.templates?.length ?? 0) > 0 && props.onTemplate}>
          {(onTemplate) => (
            <RoutineTemplateStrip
              templates={props.templates ?? []}
              onUse={onTemplate()}
              onAll={props.onCreate}
            />
          )}
        </Show>
      }
    >
      {(discover) => discover().row(props.onOpenDiscover, props.discoverHost)}
    </Show>
  );
}

/**
 * The draft form above All. Searching or Discover hides it without removing
 * it, so a draft under way carries on.
 */
function ComposerSlot(props: { hidden: boolean; children?: JSX.Element }) {
  const composer = children(() => props.children);
  return (
    <Show when={composer()}>
      <div class="mb-7" hidden={props.hidden}>
        {composer()}
      </div>
    </Show>
  );
}

/** Where the cards will be while the routines load: a row of each card's shape. */
export function RoutineCardsSkeleton() {
  return (
    <Skeleton.Root
      label={t('routinesList.loading')}
      class="mx-auto w-full max-w-5xl"
    >
      <RoutineCardGrid>
        <For each={[0, 1, 2]}>
          {() => (
            <li class="min-w-0">
              <RoutineSurface class="flex h-20 flex-col justify-center px-3.5">
                <Skeleton.Line size="sm" width="1/2" />
                <Skeleton.Line size="xs" width="3/4" />
              </RoutineSurface>
            </li>
          )}
        </For>
      </RoutineCardGrid>
    </Skeleton.Root>
  );
}

/**
 * Suggestions or templates, then the routines as cards by what starts
 * them, or where to start when there are none.
 */
function RoutineCardsPage(props: ListBodyProps) {
  const searching = () => Boolean(props.search.trim()) || props.enabledOnly;
  return (
    <div
      ref={props.listRef}
      role="region"
      aria-label={t('routinesList.listLabel')}
      aria-busy={props.loading}
      tabIndex={-1}
      class="flex min-w-0 flex-col gap-7 outline-none"
    >
      <Show when={props.desktop && !props.search.trim()}>
        <RoutinesAbove {...props} />
      </Show>
      <section
        aria-label={t('routinesList.yourRoutines')}
        class="flex min-w-0 flex-col gap-5"
      >
        <Show when={props.desktop}>
          <div class="flex min-w-0 items-center justify-between gap-3">
            <h2 class="text-sm font-semibold text-ink">
              {t('routinesList.yourRoutines')}
            </h2>
            {props.filter}
          </div>
        </Show>
        <Switch
          fallback={
            <p class="px-1 py-10 text-center text-sm text-ink-muted">
              {props.error
                ? t('routinesList.unavailable')
                : props.enabledOnly && !props.search.trim()
                  ? t('routinesList.noEnabledRoutines')
                  : t('routinesList.noMatches')}
            </p>
          }
        >
          <Match when={!props.empty}>
            <RoutineCardSections
              groups={props.groups}
              pendingId={props.pendingId}
              onOpen={props.onOpen}
              onToggle={props.onToggle}
              menu={props.menu}
              usage={props.usage}
            />
          </Match>
          <Match when={props.loading}>
            <RoutineCardsSkeleton />
          </Match>
          <Match when={!props.error && !searching()}>
            <RoutinesEmpty
              onCreate={props.onCreate}
              onOpenDiscover={props.discover ? props.onOpenDiscover : undefined}
            />
          </Match>
        </Switch>
      </section>
    </div>
  );
}
