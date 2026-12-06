import {
  CollapsibleSection,
  createCollapsedSidebarSectionsStorage,
  SearchBar,
  setSidebarSectionCollapsed,
  ViewSidebar,
} from '@app/components/view-shell';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { useScheduling } from '@app/features/scheduling/context/scheduling-context';
import { createSchedulingOwner } from '@app/features/scheduling/primitives/create-scheduling-owner';
import { SchedulingHost } from '@app/features/scheduling/scheduling';
import { EventDetailsDialog } from '@app/features/scheduling/views/event-details-view';
import { EventEditor } from '@app/features/scheduling/views/event-editor-view';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import { useNavigate } from '@app/lib/split-router';
import { beginInteraction, usePending } from '@app/observability/flow';
import { bookingLinksRoute } from '@app/routes/routes';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Popover } from '@kobalte/core/popover';
import { Button, CopyButton, MenuLayer } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createEffect,
  createSignal,
  For,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';

const INLINE_LIMIT = 5;
const SEARCH_THRESHOLD = 10;
const SECTION_ID = 'booking-links';

function BookingLinksContent() {
  const userId = useUserId();
  const navigate = useNavigate();
  const capabilities = useScheduling();
  const owner = createSchedulingOwner(
    capabilities,
    () => ({
      id: capabilities.userId(),
      name: t('viewMenus.personal'),
      canEdit: true,
      canManageBookings: true,
    }),
    () => ({ from: '', to: '' }),
    () => false
  );
  const source = owner.source;
  usePending('calendar.booking_links', source.loading);
  const storage = createCollapsedSidebarSectionsStorage({
    key: 'calendar-booking-links-sidebar',
    userId,
    restore: true,
  });
  const [sections, setSections] = makePersistedState(
    createStore({ collapsedSidebarSectionIds: [] as string[] }),
    { storages: storage }
  );
  createEffect(
    on(
      userId,
      () => {
        const restored = storage.restore(sections);
        setSections(
          'collapsedSidebarSectionIds',
          restored?.collapsedSidebarSectionIds ?? []
        );
        owner.discardEditors();
        setDetails(undefined);
        setMoreOpen(false);
        setSearch('');
      },
      { defer: true }
    )
  );
  const open = () => !sections.collapsedSidebarSectionIds.includes(SECTION_ID);
  const setOpen = (value: boolean) =>
    setSections(
      'collapsedSidebarSectionIds',
      setSidebarSectionCollapsed(SECTION_ID, value)
    );
  const [moreOpen, setMoreOpen] = createSignal(false);
  const [search, setSearch] = createSignal('');
  const [details, setDetails] = createSignal<{
    id: string;
    opener: HTMLElement;
  }>();
  const profile = source.profile;
  const links = () =>
    profile()?.eventTypes.filter((event) => event.enabled) ?? [];
  const filteredLinks = () =>
    links().filter((event) =>
      event.title
        .toLocaleLowerCase()
        .includes(search().trim().toLocaleLowerCase())
    );
  const dialogOpen = () => !!details() || !!owner.event();
  const copy = async (slug: string) => {
    const current = profile();
    if (!current?.revision) return false;
    await capabilities.copyLink(current, slug);
    return true;
  };
  const manage = () =>
    fireAndForget(
      navigate({ route: bookingLinksRoute }),
      'calendar-booking-links'
    );
  const creationPending = () =>
    source.loading() || source.saving() || owner.calendarPending();
  const create = (opener?: HTMLElement) => {
    if (creationPending()) return;
    if (owner.awaitingCalendar()) {
      capabilities.connectCalendar();
      return;
    }
    const interaction = beginInteraction('calendar.booking_link.create');
    try {
      fireAndForget(
        owner.action(() => owner.createEvent(opener)),
        'calendar-booking-links'
      );
    } finally {
      interaction.end();
    }
  };
  const edit = (id: string, opener: HTMLElement) => {
    const event = links().find((item) => item.id === id);
    if (!event || source.saving()) return;
    const interaction = beginInteraction('calendar.booking_link.edit');
    try {
      owner.editEvent(event, opener);
    } finally {
      interaction.end();
    }
  };
  const view = (id: string, opener: HTMLElement) => {
    const interaction = beginInteraction('calendar.booking_link.details');
    try {
      setDetails({ id, opener });
    } finally {
      interaction.end();
    }
  };
  const rows = (all: boolean) => (
    <For each={all ? filteredLinks() : links().slice(0, INLINE_LIMIT)}>
      {(event) => (
        <div class="group/booking-link relative min-w-0">
          <ViewSidebar.Item
            class="pr-16"
            aria-label={t('calendar.viewBookingLinkLabel', {
              title: event.title,
            })}
            onClick={(click) => view(event.id, click.currentTarget)}
          >
            <ViewSidebar.Icon>
              <LinkIcon class="size-3.5" />
            </ViewSidebar.Icon>
            <span class="min-w-0 flex-1 truncate">{event.title}</span>
          </ViewSidebar.Item>
          <div class="absolute right-1 top-1/2 flex -translate-y-1/2 opacity-0 group-hover/booking-link:opacity-100 group-focus-within/booking-link:opacity-100">
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label={t('calendar.editBookingLinkLabel', {
                title: event.title,
              })}
              tooltip={t('calendar.editBookingLink')}
              onClick={(click) => edit(event.id, click.currentTarget)}
            >
              <PencilIcon class="size-4" />
            </Button>
            <CopyButton
              variant="ghost"
              size="icon-xs"
              aria-label={t('calendar.copyBookingLinkLabel', {
                title: event.title,
              })}
              tooltip={t('entityActions.copyLinkCommand')}
              icon={<CopyIcon class="size-4" />}
              onClick={() => copy(event.slug)}
            />
          </div>
        </div>
      )}
    </For>
  );
  return (
    <>
      <CollapsibleSection.Root
        sectionId={SECTION_ID}
        sectionLabel={t('calendar.bookingLinks')}
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span class="min-w-0 truncate">{t('calendar.bookingLinks')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <CollapsibleSection.Action
            aria-label={t('calendar.newBookingLink')}
            tooltip={t('calendar.newBookingLink')}
            disabled={creationPending()}
            onClick={(event) => create(event.currentTarget)}
          >
            <PlusIcon class="size-4" />
          </CollapsibleSection.Action>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label={t('calendar.bookingLinks')}>
            <Switch>
              <Match when={source.loading()}>
                <Skeleton.Root
                  label={t('calendar.loadingBookingLinks')}
                  class="flex flex-col gap-(--sidebar-row-gap)"
                >
                  <For each={[128, 104]}>
                    {(width) => (
                      <div class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11">
                        <Skeleton.Box radius="sm" class="size-3.5" />
                        <Skeleton.Line width={width} />
                      </div>
                    )}
                  </For>
                </Skeleton.Root>
              </Match>
              <Match when={source.error()}>
                <ViewSidebar.Item onClick={source.reload}>
                  {t('calendar.retryBookingLinks')}
                </ViewSidebar.Item>
              </Match>
              <Match
                when={
                  capabilities.canTakeBookings() === false &&
                  !profile()?.revision
                }
              >
                <ViewSidebar.Item onClick={capabilities.connectCalendar}>
                  <ViewSidebar.Icon>
                    <PlusIcon class="size-3.5" />
                  </ViewSidebar.Icon>
                  {t('calendar.bookingLinksConnectCalendar')}
                </ViewSidebar.Item>
              </Match>
              <Match when={profile() && links().length === 0}>
                <ViewSidebar.Item
                  disabled={creationPending()}
                  onClick={(event) => create(event.currentTarget)}
                >
                  <ViewSidebar.Icon>
                    <LinkIcon class="size-3.5" />
                  </ViewSidebar.Icon>
                  <span class="min-w-0 flex-1 truncate">
                    {t('calendar.noBookingLinks')}
                  </span>
                  <span class="text-xs">{t('create.create')}</span>
                </ViewSidebar.Item>
              </Match>
            </Switch>
            {rows(false)}
            <Show when={links().length > INLINE_LIMIT || moreOpen()}>
              <Popover
                open={moreOpen()}
                onOpenChange={(value) => {
                  if (!value && dialogOpen()) return;
                  setMoreOpen(value);
                  if (!value) setSearch('');
                }}
                placement="bottom-start"
                gutter={4}
                modal={false}
              >
                <Popover.Trigger as={ViewSidebar.Item}>
                  {links().length > INLINE_LIMIT
                    ? t('calendar.moreEvents', {
                        count: links().length - INLINE_LIMIT,
                      })
                    : t('calendar.bookingLinks')}
                </Popover.Trigger>
                <Show when={moreOpen()}>
                  <Popover.Portal>
                    <MenuLayer>
                      <Popover.Content
                        class="menu-surface z-action-menu flex max-h-[min(28rem,var(--kb-popper-content-available-height))] min-w-64 max-w-[min(24rem,var(--kb-popper-content-available-width),calc(100vw-1rem))] flex-col gap-2 p-2 outline-none"
                        onPointerDownOutside={closeMenuWithoutCreatingEvent}
                        onInteractOutside={(event) => {
                          if (dialogOpen()) event.preventDefault();
                        }}
                      >
                        <Popover.Title class="px-2 text-sm font-medium">
                          {t('calendar.bookingLinks')}
                        </Popover.Title>
                        <Show
                          when={
                            links().length > SEARCH_THRESHOLD ||
                            search().length > 0
                          }
                        >
                          <SearchBar
                            label={t('calendar.bookingLinks')}
                            placeholder={t('calendar.bookingLinks')}
                            size="sm"
                            value={search()}
                            onValueChange={setSearch}
                          />
                        </Show>
                        <div
                          class="min-h-0 overflow-y-auto"
                          aria-label={t('calendar.bookingLinks')}
                        >
                          {rows(true)}
                          <Show when={filteredLinks().length === 0}>
                            <p class="px-2 py-1 text-sm text-ink-muted">
                              {t('calendar.noMatchingBookingLinks')}
                            </p>
                          </Show>
                        </div>
                        <ViewSidebar.Item
                          disabled={creationPending()}
                          onClick={(event) => create(event.currentTarget)}
                        >
                          <ViewSidebar.Icon>
                            <PlusIcon class="size-3.5" />
                          </ViewSidebar.Icon>
                          {t('calendar.createBookingLink')}
                        </ViewSidebar.Item>
                        <ViewSidebar.Item onClick={manage}>
                          <ViewSidebar.Icon>
                            <ArrowSquareOutIcon class="size-3.5" />
                          </ViewSidebar.Icon>
                          {t('calendar.manageAllBookingLinks')}
                        </ViewSidebar.Item>
                      </Popover.Content>
                    </MenuLayer>
                  </Popover.Portal>
                </Show>
              </Popover>
            </Show>
            <Show when={links().length <= INLINE_LIMIT && !moreOpen()}>
              <ViewSidebar.Item onClick={manage}>
                <ViewSidebar.Icon>
                  <ArrowSquareOutIcon class="size-3.5" />
                </ViewSidebar.Icon>
                {t('calendar.manageAllBookingLinks')}
              </ViewSidebar.Item>
            </Show>
            <Show when={owner.error()}>
              <p role="alert" class="px-2 text-sm text-failure">
                {owner.error()}
              </p>
            </Show>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
      <Show when={profile()}>
        {(current) => (
          <>
            <Show keyed when={owner.event()}>
              {(event) => (
                <EventEditor
                  event={event}
                  events={current().eventTypes}
                  schedules={owner.eventSchedules()}
                  members={capabilities.members()}
                  team={false}
                  defaultHosts={[capabilities.userId()]}
                  saving={source.saving()}
                  createActive={owner.createActive()}
                  dialogTitle={
                    current().eventTypes.some((item) => item.id === event.id)
                      ? t('calendar.editBookingLink')
                      : t('calendar.newPersonalBookingLink')
                  }
                  link={(slug) => capabilities.link(current(), slug)}
                  onCopyLink={(slug) => capabilities.copyLink(current(), slug)}
                  onSave={owner.saveEvent}
                  onCancel={owner.closeEventEditor}
                />
              )}
            </Show>
            <Show keyed when={details()}>
              {(selection) => (
                <Show when={links().find((event) => event.id === selection.id)}>
                  {(event) => (
                    <EventDetailsDialog
                      event={event()}
                      link={capabilities.link(current(), event().slug)}
                      schedule={current().schedules.find(
                        (schedule) => schedule.id === event().scheduleId
                      )}
                      members={capabilities.members()}
                      team={false}
                      saving={source.saving()}
                      opener={selection.opener}
                      onCopyLink={() =>
                        capabilities.copyLink(current(), event().slug)
                      }
                      onClose={() => setDetails(undefined)}
                      onEdit={(next, opener) => {
                        if (opener) edit(next.id, opener);
                      }}
                    />
                  )}
                </Show>
              )}
            </Show>
          </>
        )}
      </Show>
    </>
  );
}

/** Reuse Scheduling's production capabilities without mounting its route. */
export function CalendarBookingLinksSection() {
  return (
    <SchedulingHost>
      <BookingLinksContent />
    </SchedulingHost>
  );
}
