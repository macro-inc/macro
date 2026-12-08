import { SearchBar, ViewShell, ViewSidebar } from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { createAutomaticReloadHold } from '@core/util/reloadForNewerBuild';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ChartIcon from '@icon/system/regular/chart-bar.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import PageIcon from '@icon/system/regular/globe.svg';
import InfoIcon from '@icon/system/regular/info.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import UserIcon from '@icon/system/regular/user.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Button, ButtonGroup, cn, pressHandlers } from '@ui';
import {
  batch,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  mapArray,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import type { BookingLinksState } from '../booking-links-search';
import { AvailabilityTopBar } from '../components/availability-topbar';
import { BookingPageLeaveDialog } from '../components/booking-page-leave-dialog';
import { BookingsDateRange } from '../components/bookings-date-range';
import { OwnerBadge } from '../components/owner-badge';
import { useScheduling } from '../context/scheduling-context';
import { reportDate, shiftReportDate } from '../core/insights';
import { createBookingPageLeave } from '../primitives/create-booking-page-leave';
import { createSchedulingOwner } from '../primitives/create-scheduling-owner';
import { OwnerSettingsSection } from './owner-settings-section';
import { SchedulingMobileHeader } from './scheduling-mobile-header';

const TABS = [
  {
    value: 'links' as const,
    label: 'Booking links',
    icon: LinkIcon,
    description:
      'Create a link, set your availability, and let people book time with you.',
  },
  {
    value: 'availability' as const,
    label: 'Availability',
    icon: ClockIcon,
    description:
      'Set your working hours and make exceptions for specific dates.',
  },
  {
    value: 'bookings' as const,
    label: 'Bookings',
    icon: CalendarIcon,
    description: 'Upcoming and past meetings booked through your links.',
  },
  {
    value: 'insights' as const,
    label: 'Insights',
    icon: ChartIcon,
    description: 'Understand how your booking links are being used.',
  },
  {
    value: 'page' as const,
    label: 'Booking page',
    icon: PageIcon,
    description:
      'Customize your public booking page, preview it, and share its link.',
  },
];

export function BookingWorkspaceView(props: {
  search: BookingLinksState;
  onSearchChange: (patch: Partial<BookingLinksState>) => void;
  registerBeforeLeave?: (
    guard: (signal: AbortSignal) => boolean | Promise<boolean>,
    /** Whether the page has unsaved changes the guard protects. */
    hasChanges: () => boolean
  ) => void | (() => void);
  registerSearchFocus?: (focus: (() => boolean) | undefined) => void;
}) {
  const capabilities = useScheduling();
  const search = props.search;
  const setSearch = props.onSearchChange;
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const today = reportDate(new Date(), zone);
  const [from, setFrom] = createSignal(shiftReportDate(today, -30));
  const [to, setTo] = createSignal(shiftReportDate(today, 30));
  const [query, setQuery] = createSignal('');
  const [bookingsSearch, setBookingsSearch] = createSignal('');
  const [availabilitySearch, setAvailabilitySearch] = createSignal('');
  const [startingAgent, setStartingAgent] = createSignal(false);
  const scopes = createMemo(() => {
    const available = capabilities.scopes();
    return [
      ...available.filter((scope) => !scope.teamId),
      ...available.filter((scope) => scope.teamId),
    ];
  });
  const selectedOwnerId = () =>
    scopes().some((scope) => scope.id === search.owner)
      ? search.owner
      : scopes()[0]?.id;
  const owners = createMemo(
    mapArray(
      () => scopes().map((scope) => scope.id),
      (id) =>
        createSchedulingOwner(
          capabilities,
          () => scopes().find((scope) => scope.id === id)!,
          () => ({
            from: new Date(`${from()}T00:00:00`).toISOString(),
            to: new Date(`${shiftReportDate(to(), 1)}T00:00:00`).toISOString(),
          }),
          () => search.tab === 'bookings' && selectedOwnerId() === id
        )
    )
  );
  const owner = () =>
    owners().find((item) => item.scope().id === selectedOwnerId()) ??
    owners()[0];
  const tab = () => TABS.find((item) => item.value === search.tab) ?? TABS[0];
  const canCreate = () =>
    !!owner()?.scope().canEdit &&
    !owner()?.awaitingCalendar() &&
    !owner()?.calendarPending();
  const editingSchedule = () =>
    search.tab === 'availability' && !!owner()?.schedule();
  const hasListHeader = () =>
    !isTouchDevice() &&
    (search.tab === 'links' ||
      search.tab === 'bookings' ||
      (search.tab === 'availability' && !editingSchedule()));
  const promptReplacesList = () =>
    !!owner()?.awaitingCalendar() &&
    (search.tab === 'links' || search.tab === 'availability');
  let focusSearch: (() => void) | undefined;
  props.registerSearchFocus?.(() => {
    if (!hasListHeader() || promptReplacesList() || !focusSearch) return false;
    focusSearch();
    return true;
  });
  onCleanup(() => props.registerSearchFocus?.(undefined));
  const isSaving = () => owners().some((item) => item.source.saving());
  const discardEditors = () => {
    for (const current of owners()) current.discardEditors();
  };
  const dirtyOwners = () =>
    owners().filter((current) => current.hasProfileChanges());
  const hasPageChanges = () => dirtyOwners().length > 0;
  const pageLeave = createBookingPageLeave({
    dirty: hasPageChanges,
    busy: isSaving,
    save: async () => {
      for (const current of dirtyOwners()) await current.saveProfile();
    },
    discard: () => {
      for (const current of dirtyOwners()) current.revertProfile();
    },
  });
  const unregisterBeforeLeave = props.registerBeforeLeave?.(
    pageLeave.requestLeave,
    hasPageChanges
  );
  if (unregisterBeforeLeave) onCleanup(unregisterBeforeLeave);
  const beforeUnload = (event: BeforeUnloadEvent) => {
    if (!hasPageChanges()) return;
    event.preventDefault();
    event.returnValue = '';
  };
  createAutomaticReloadHold(hasPageChanges);
  createEffect(() => {
    if (!hasPageChanges()) return;
    window.addEventListener('beforeunload', beforeUnload);
    onCleanup(() => window.removeEventListener('beforeunload', beforeUnload));
  });
  const commitSelection = (patch: Partial<BookingLinksState>) => {
    discardEditors();
    setSearch(patch);
  };
  const requestSelection = async (patch: Partial<BookingLinksState>) => {
    if (pageLeave.open()) return false;
    const result = pageLeave.requestLeave();
    if (!(typeof result === 'boolean' ? result : await result)) return false;
    commitSelection(patch);
    return true;
  };
  // Route history bypasses the UI setters. Dispose event/schedule editors,
  // but retain booking-page drafts so same-view history cannot lose edits.
  createEffect(
    on(
      [selectedOwnerId, () => search.tab],
      (selection, previous) => {
        if (
          previous &&
          (selection[0] !== previous[0] || selection[1] !== previous[1])
        )
          discardEditors();
      },
      { defer: true }
    )
  );
  const selectTab = (value: string) => {
    if (isSaving()) return;
    const next = TABS.find((item) => item.value === value);
    if (!next || next.value === search.tab) return;
    fireAndForget(requestSelection({ tab: next.value }), 'scheduling');
  };
  const selectOwner = (id: string) => {
    if (
      id === selectedOwnerId() ||
      isSaving() ||
      !scopes().some((scope) => scope.id === id)
    )
      return;
    fireAndForget(requestSelection({ owner: id }), 'scheduling');
  };
  const create = async (opener: HTMLElement) => {
    const current = owner();
    if (!current || !canCreate()) return;
    if (search.tab === 'availability') {
      current.createSchedule(opener);
      return;
    }
    if (search.tab !== 'links' && !(await requestSelection({ tab: 'links' })))
      return;
    if (owner() !== current) return;
    await current.action(() => current.createEvent(opener));
  };
  createEffect(
    on(
      () =>
        [
          search.createBookingLink,
          owner(),
          owner()?.source.profile(),
          capabilities.canTakeBookings(),
        ] as const,
      ([requested, current, profile, canTakeBookings]) => {
        if (!requested || !current || !profile || !current.scope().canEdit)
          return;
        if (!current.scope().teamId && canTakeBookings === undefined) return;
        setSearch({ createBookingLink: false, tab: 'links' });
        if (current.awaitingCalendar()) return;
        fireAndForget(
          current.action(() => current.createEvent()),
          'scheduling'
        );
      }
    )
  );
  const createWithAgent = async () => {
    const current = owner();
    if (
      !current?.scope().canEdit ||
      !current.source.profile() ||
      current.source.saving() ||
      startingAgent()
    )
      return;
    setStartingAgent(true);
    try {
      const allowed = pageLeave.requestLeave();
      if (!(typeof allowed === 'boolean' ? allowed : await allowed)) return;
      if (
        owner() !== current ||
        !current.scope().canEdit ||
        !current.source.profile() ||
        current.source.saving()
      )
        return;
      await current.action(() =>
        capabilities.createBookingLinkWithAgent(current.scope())
      );
    } finally {
      setStartingAgent(false);
    }
  };
  return (
    <ViewShell.Root
      asidePreferenceKey="booking-links"
      aside={{ preserveDuringResize: false }}
      resizable
      main={{ preferredWidth: 720 }}
    >
      <BookingPageLeaveDialog
        open={pageLeave.open()}
        pending={pageLeave.busy()}
        canSave={dirtyOwners().every(
          (current) => current.scope().canEdit && !!current.source.profile()
        )}
        error={pageLeave.error()}
        onKeepEditing={pageLeave.keepEditing}
        onDiscard={pageLeave.discard}
        onSave={() => fireAndForget(pageLeave.save(), 'scheduling')}
      />
      <ViewShell.Aside>
        <ViewSidebar.Root
          reorderId="scheduling"
          aria-label="Scheduling navigation"
        >
          <ViewSidebar.Header>
            <div class="flex min-w-0 items-center gap-1">
              <ViewSidebar.CloseButton />
              <ViewSidebar.Title>Scheduling</ViewSidebar.Title>
            </div>
          </ViewSidebar.Header>
          <ViewSidebar.Content>
            <ViewSidebar.Section
              id="owner"
              label={t('viewMenus.calendarOwner')}
              pinned
            >
              <ViewSidebar.Nav
                aria-label="Booking calendar owner"
                class="max-h-[calc(4*var(--sidebar-row-height)+3*var(--sidebar-row-gap))] overflow-y-auto overscroll-none touch:max-h-[calc(11rem+3*var(--sidebar-row-gap))]"
              >
                <For each={scopes()}>
                  {(scope) => (
                    <ViewSidebar.Item
                      active={selectedOwnerId() === scope.id}
                      aria-current={
                        selectedOwnerId() === scope.id ? 'true' : undefined
                      }
                      title={
                        scope.teamId ? scope.name : t('viewMenus.personal')
                      }
                      disabled={isSaving()}
                      {...pressHandlers(() => selectOwner(scope.id))}
                    >
                      <ViewSidebar.Icon>
                        <Show
                          when={selectedOwnerId() === scope.id}
                          fallback={
                            <Show
                              when={scope.teamId}
                              fallback={<UserIcon class="size-4" />}
                            >
                              <UsersIcon class="size-4" />
                            </Show>
                          }
                        >
                          <CheckIcon class="size-4 text-accent" />
                        </Show>
                      </ViewSidebar.Icon>
                      <span class="truncate">
                        {scope.teamId ? scope.name : 'Personal'}
                      </span>
                    </ViewSidebar.Item>
                  )}
                </For>
              </ViewSidebar.Nav>
            </ViewSidebar.Section>
            <ViewSidebar.Section
              id="views"
              label={t('viewMenus.schedulingViews')}
              headerless
            >
              <ViewSidebar.Nav aria-label="Booking tabs">
                <For each={TABS}>
                  {(item) => (
                    <ViewSidebar.Item
                      active={search.tab === item.value}
                      disabled={isSaving()}
                      onClick={() => selectTab(item.value)}
                    >
                      <ViewSidebar.Icon>
                        <item.icon />
                      </ViewSidebar.Icon>
                      {item.label}
                    </ViewSidebar.Item>
                  )}
                </For>
              </ViewSidebar.Nav>
            </ViewSidebar.Section>
          </ViewSidebar.Content>
        </ViewSidebar.Root>
      </ViewShell.Aside>
      <ViewShell.Main class="relative touch:pt-[calc(var(--safe-top,0px)+3.75rem)] touch:pb-(--mobile-content-inset-bottom)">
        <Show when={isTouchDevice()}>
          <SchedulingMobileHeader
            tabs={TABS}
            tab={search.tab}
            scopes={scopes()}
            ownerId={selectedOwnerId()}
            disabled={isSaving()}
            editorTitle={
              editingSchedule()
                ? owner()
                    ?.source.profile()
                    ?.schedules.some(
                      (schedule) => schedule.id === owner()?.schedule()?.id
                    )
                  ? 'Edit schedule'
                  : 'Create schedule'
                : undefined
            }
            createLabel={
              canCreate() &&
              (search.tab === 'links' || search.tab === 'availability')
                ? search.tab === 'links'
                  ? 'New booking link'
                  : 'New schedule'
                : undefined
            }
            createDisabled={
              isSaving() || startingAgent() || !owner()?.source.profile()
            }
            createAgentAction={
              <Show when={search.tab === 'links' && canCreate()}>
                <Button
                  aria-label="Create with agent"
                  tooltip="Create with agent"
                  variant="ghost"
                  size="icon-md"
                  class="size-10 rounded-full"
                  disabled={
                    isSaving() || startingAgent() || !owner()?.source.profile()
                  }
                  onClick={() => fireAndForget(createWithAgent(), 'scheduling')}
                >
                  <SparkleIcon class="size-5" />
                </Button>
              </Show>
            }
            onTab={selectTab}
            onOwner={selectOwner}
            onBack={() => owner()?.closeScheduleEditor()}
            onCreate={(opener) => fireAndForget(create(opener), 'scheduling')}
          />
        </Show>
        <Show
          when={
            isTouchDevice() ||
            (search.tab !== 'bookings' &&
              search.tab !== 'page' &&
              search.tab !== 'insights')
          }
        >
          <SchedulingHeader
            list={hasListHeader()}
            actions={
              <>
                <Show when={canCreate()}>
                  <Show when={search.tab === 'links'}>
                    <HeaderActionGroup label="Booking link tools">
                      <ButtonGroup.Button
                        aria-label="Create with agent"
                        tooltip="Create with agent"
                        variant="ghost"
                        size="icon-md"
                        disabled={
                          !owner()?.source.profile() ||
                          isSaving() ||
                          startingAgent()
                        }
                        onClick={() =>
                          fireAndForget(createWithAgent(), 'scheduling')
                        }
                      >
                        <SparkleIcon class="size-4" />
                      </ButtonGroup.Button>
                    </HeaderActionGroup>
                  </Show>
                  <ViewCreateButton
                    presentation="toolbar"
                    aria-label={
                      search.tab === 'availability'
                        ? 'New schedule'
                        : 'New booking link'
                    }
                    disabled={
                      !owner()?.source.profile() ||
                      isSaving() ||
                      startingAgent()
                    }
                    onClick={(event) =>
                      fireAndForget(create(event.currentTarget), 'scheduling')
                    }
                  />
                </Show>
                <Show when={!promptReplacesList()}>
                  <ListHeaderSearch
                    label={
                      search.tab === 'availability'
                        ? 'Search schedules'
                        : 'Search booking links'
                    }
                    value={
                      search.tab === 'availability'
                        ? availabilitySearch()
                        : query()
                    }
                    onValueChange={(value) =>
                      search.tab === 'availability'
                        ? setAvailabilitySearch(value)
                        : setQuery(value)
                    }
                    registerFocus={(focus) => (focusSearch = focus)}
                  />
                </Show>
              </>
            }
          >
            <Show
              when={search.tab === 'availability'}
              fallback={
                <div class="flex min-w-0 flex-1 items-center gap-2">
                  <div class="flex min-w-0 items-center gap-1">
                    <ViewSidebar.Title caret={false} class="pl-2">
                      {tab().label}
                    </ViewSidebar.Title>
                    <Button
                      aria-label={`About ${tab().label.toLowerCase()}`}
                      variant="ghost"
                      size="icon-sm"
                      tooltip={tab().description}
                    >
                      <InfoIcon class="size-4 text-ink-muted" />
                    </Button>
                  </div>
                  <Show when={owner()}>
                    {(current) => (
                      <div class="hidden min-w-0 sm:block">
                        <OwnerBadge scope={current().scope()} />
                      </div>
                    )}
                  </Show>
                </div>
              }
            >
              <div class="flex min-w-0 flex-1 items-center gap-2">
                <AvailabilityTopBar
                  editing={editingSchedule()}
                  creating={
                    !owner()
                      ?.source.profile()
                      ?.schedules.some(
                        (schedule) => schedule.id === owner()?.schedule()?.id
                      )
                  }
                  disabled={isSaving() || !owner()?.source.profile()}
                  onBack={() => owner()?.closeScheduleEditor()}
                />
                <Show when={!editingSchedule() && owner()}>
                  {(current) => (
                    <div class="hidden min-w-0 sm:block">
                      <OwnerBadge scope={current().scope()} />
                    </div>
                  )}
                </Show>
              </div>
            </Show>
          </SchedulingHeader>
        </Show>
        <Show
          when={
            isTouchDevice() &&
            !promptReplacesList() &&
            (search.tab === 'links' ||
              (search.tab === 'availability' && !editingSchedule()))
          }
        >
          <ViewShell.Header class="touch:pt-0">
            <div class="flex min-w-0 flex-wrap items-center gap-3">
              <Show when={search.tab === 'links'}>
                <SearchBar
                  label="Search booking links"
                  placeholder="Search booking links…"
                  value={query()}
                  onValueChange={setQuery}
                  class="max-w-md flex-1"
                />
                <Show when={canCreate()}>
                  <div class="ml-auto flex shrink-0 items-center gap-2 touch:hidden">
                    <Button
                      aria-label="Create with agent"
                      tooltip={{ content: 'Create with agent', disabled: true }}
                      variant="secondary"
                      size="md"
                      disabled={
                        !owner()?.source.profile() ||
                        owner()?.source.saving() ||
                        startingAgent()
                      }
                      onClick={() =>
                        fireAndForget(createWithAgent(), 'scheduling')
                      }
                    >
                      <SparkleIcon class="size-4" />
                      <span>Create with agent</span>
                    </Button>
                    <Button
                      aria-label="New booking link"
                      tooltip={{ content: 'New booking link', disabled: true }}
                      variant="secondary"
                      size="md"
                      disabled={
                        !owner()?.source.profile() ||
                        owner()?.source.saving() ||
                        startingAgent()
                      }
                      onClick={(event) =>
                        fireAndForget(create(event.currentTarget), 'scheduling')
                      }
                    >
                      <PlusIcon class="size-4" />
                      <span>New</span>
                    </Button>
                  </div>
                </Show>
              </Show>
              <Show when={search.tab === 'availability'}>
                <SearchBar
                  label="Search schedules"
                  placeholder="Search schedules…"
                  value={availabilitySearch()}
                  onValueChange={setAvailabilitySearch}
                  class="max-w-md flex-1"
                />
                <Show when={canCreate()}>
                  <div class="ml-auto shrink-0 touch:hidden">
                    <Button
                      aria-label="New schedule"
                      tooltip="New schedule"
                      variant="secondary"
                      size="md"
                      disabled={isSaving() || !owner()?.source.profile()}
                      onClick={(event) =>
                        fireAndForget(create(event.currentTarget), 'scheduling')
                      }
                    >
                      <PlusIcon class="size-4" />
                      <span>New</span>
                    </Button>
                  </div>
                </Show>
              </Show>
            </div>
          </ViewShell.Header>
        </Show>
        <ViewShell.Content
          class={cn('px-4', {
            'not-touch:px-0':
              search.tab === 'bookings' ||
              search.tab === 'page' ||
              search.tab === 'insights',
            'flex min-h-0 flex-col overflow-hidden':
              editingSchedule() || search.tab === 'page',
            'overflow-auto pb-8': !editingSchedule() && search.tab !== 'page',
            'pb-4': search.tab === 'page',
          })}
        >
          <For each={owners()}>
            {(current) => (
              <div
                class="min-w-0"
                classList={{
                  'flex min-h-0 flex-1 flex-col':
                    editingSchedule() || search.tab === 'page',
                }}
                hidden={owner() !== current}
              >
                <Show when={current.source.loading()}>
                  <p role="status" class="py-8 text-sm text-ink-muted">
                    Loading {tab().label.toLowerCase()}…
                  </p>
                </Show>
                <Show when={current.error() || current.source.error()}>
                  <div
                    role="alert"
                    class="mb-4 flex flex-wrap items-center gap-3 rounded-xl bg-failure-bg p-4 text-sm text-failure"
                  >
                    <p class="min-w-0 flex-1">
                      {current.error() || current.source.error()}
                    </p>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={current.source.reload}
                    >
                      Try again
                    </Button>
                  </div>
                </Show>
                <Show when={!current.scope().canEdit}>
                  <p class="mb-4 rounded-lg bg-surface-2 p-3 text-sm text-ink-muted">
                    Only team owners and admins can edit {current.scope().name}{' '}
                    scheduling.
                  </p>
                </Show>
                <Show when={search.tab === 'links' && owner() === current}>
                  <OwnerSettingsSection
                    kind="links"
                    owner={current}
                    search={promptReplacesList() ? '' : query()}
                  />
                </Show>
                <Show when={search.tab === 'availability'}>
                  <OwnerSettingsSection
                    kind="availability"
                    owner={current}
                    search={availabilitySearch()}
                    scheduleTopBarOwned
                  />
                </Show>
                <Show when={search.tab === 'bookings' && owner() === current}>
                  <OwnerSettingsSection
                    kind="bookings"
                    registerSearchFocus={(focus) => (focusSearch = focus)}
                    bookingsTitle={
                      !isTouchDevice() ? (
                        <div class="flex items-center gap-2">
                          <ViewSidebar.Title caret={false}>
                            Bookings
                          </ViewSidebar.Title>
                          <div class="hidden @min-[900px]/split-header:flex">
                            <OwnerBadge scope={current.scope()} />
                          </div>
                        </div>
                      ) : undefined
                    }
                    owner={current}
                    search={bookingsSearch()}
                    onSearchChange={setBookingsSearch}
                    dateRange={
                      <BookingsDateRange
                        inline={isTouchDevice()}
                        from={from()}
                        to={to()}
                        onChange={(start, end) =>
                          batch(() => {
                            setFrom(start);
                            setTo(end);
                          })
                        }
                      />
                    }
                  />
                </Show>
                <Show when={search.tab === 'insights' && owner() === current}>
                  <OwnerSettingsSection
                    kind="insights"
                    owner={current}
                    insightsTitle={
                      !isTouchDevice() ? (
                        <div class="flex items-center gap-2">
                          <ViewSidebar.Title caret={false}>
                            Insights
                          </ViewSidebar.Title>
                          <div class="hidden @min-[900px]/split-header:flex">
                            <OwnerBadge scope={current.scope()} />
                          </div>
                        </div>
                      ) : undefined
                    }
                  />
                </Show>
                <Show when={search.tab === 'page' && owner() === current}>
                  <OwnerSettingsSection
                    kind="page"
                    owner={current}
                    pageTitle={
                      !isTouchDevice() ? (
                        <ViewSidebar.Title caret={false}>
                          Booking page
                        </ViewSidebar.Title>
                      ) : undefined
                    }
                  />
                </Show>
              </div>
            )}
          </For>
        </ViewShell.Content>
      </ViewShell.Main>
    </ViewShell.Root>
  );
}

function SchedulingHeader(props: {
  list: boolean;
  children: JSX.Element;
  actions: JSX.Element;
}) {
  return (
    <Show
      when={props.list}
      fallback={<ViewShell.TopBar>{props.children}</ViewShell.TopBar>}
    >
      <ListHeader title={props.children}>{props.actions}</ListHeader>
    </Show>
  );
}
