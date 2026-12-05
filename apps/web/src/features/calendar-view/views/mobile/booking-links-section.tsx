import { ViewSidebar } from '@app/components/view-shell';
import { CopyAvailabilityButton } from '@app/features/calendar/availability/CopyAvailabilityButton';
import { useConnectCalendar } from '@app/features/calendar/hooks/use-connect-calendar';
import { copyBookingLink } from '@app/features/scheduling/booking-link';
import {
  bookingLinksSearch,
  bookingLinksSearchCodec,
} from '@app/features/scheduling/booking-links-search';
import { usePersonalBookingProfile } from '@app/features/scheduling/queries/source';
import { t } from '@app/lib/i18n';
import { useNavigate } from '@app/lib/split-router';
import { bookingLinksRoute } from '@app/routes/routes';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import CopyIcon from '@icon/system/regular/copy.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button, CopyFeedback } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createCopyState } from '@ui/utils/create-copy-state';
import { For, Match, Switch } from 'solid-js';

export function MobileCalendarBookingLinksSection() {
  const user = useUserId();
  const navigate = useNavigate();
  const connectCalendar = useConnectCalendar();
  const personal = usePersonalBookingProfile(() => user() ?? '');
  const source = personal.profile;
  const profile = () => (source.isSuccess ? source.data : undefined);
  const links = () =>
    profile()?.eventTypes.filter((event) => event.enabled) ?? [];
  // A saved booking page keeps its links while no calendar can take bookings.
  const awaitingCalendar = () =>
    personal.canTakeBookings() === false && !profile()?.revision;
  const createBookingLink = () =>
    fireAndForget(
      navigate(
        { route: bookingLinksRoute },
        {
          search: {
            [bookingLinksSearch.namespace]: bookingLinksSearchCodec.serialize({
              ...bookingLinksSearch.defaults,
              createBookingLink: true,
            }),
          },
        }
      ),
      'calendar-booking-links'
    );
  const copy = async (slug: string) => {
    const owner = profile();
    if (!owner?.revision) return false;
    return copyBookingLink(owner, slug, { silent: true });
  };
  return (
    <section
      aria-label={t('calendar.menuBookingLinks')}
      class="flex flex-col gap-2"
    >
      <div class="flex items-center justify-between px-3 text-xs font-medium text-ink-extra-muted">
        <span>{t('calendar.menuBookingLinks')}</span>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t('calendar.menuNewBookingLink')}
          onClick={createBookingLink}
        >
          <PlusIcon class="size-5" />
        </Button>
      </div>
      <Switch>
        <Match when={source.isPending}>
          <Skeleton.Root
            class="px-3"
            label={t('calendar.menuLoadingBookingLinks')}
          >
            <div class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11">
              <Skeleton.Line width={128} />
            </div>
            <div class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11">
              <Skeleton.Line width={160} />
            </div>
          </Skeleton.Root>
        </Match>
        <Match when={source.isError}>
          <Button
            variant="ghost"
            onClick={() =>
              fireAndForget(source.refetch(), 'calendar-booking-links')
            }
          >
            {t('calendar.menuRetryBookingLinks')}
          </Button>
        </Match>
        <Match when={awaitingCalendar()}>
          <ViewSidebar.Item
            onClick={(e) => {
              e.preventDefault();
              fireAndForget(connectCalendar(), 'calendar-connect');
            }}
          >
            <span class="min-w-0 flex-1 truncate">
              {t('calendar.menuConnectCalendar')}
            </span>
            <PlusIcon class="size-5" />
          </ViewSidebar.Item>
        </Match>
        <Match when={profile() && links().length === 0}>
          <ViewSidebar.Item onClick={createBookingLink}>
            <ViewSidebar.Icon>
              <LinkIcon class="size-3.5" />
            </ViewSidebar.Icon>
            <span class="min-w-0 flex-1 truncate">
              {t('calendar.menuNoBookingLinks')}
            </span>
            <span class="text-xs">{t('create.create')}</span>
          </ViewSidebar.Item>
        </Match>
      </Switch>
      <For each={links()}>
        {(event) => (
          <BookingLinkCopyItem
            title={event.title}
            onCopy={() => copy(event.slug)}
          />
        )}
      </For>
      <CopyAvailabilityButton
        class="w-full justify-start"
        size="lg"
        label={t('calendar.copyAvailability')}
      />
      <ViewSidebar.Item
        onClick={() =>
          fireAndForget(
            navigate({ route: bookingLinksRoute }),
            'calendar-booking-links'
          )
        }
      >
        {t('calendar.manageBookingLinks')}
      </ViewSidebar.Item>
    </section>
  );
}

/** A booking link row that copies it and turns its icon into a check. */
function BookingLinkCopyItem(props: {
  title: string;
  onCopy: () => Promise<boolean>;
}) {
  const { copy, copied } = createCopyState();
  return (
    <ViewSidebar.Item
      onClick={(e) => {
        e.preventDefault();
        fireAndForget(copy(props.onCopy), 'calendar-booking-copy');
      }}
    >
      <span class="min-w-0 flex-1 truncate">{props.title}</span>
      <CopyFeedback copied={copied()}>
        <CopyIcon class="size-5" />
      </CopyFeedback>
    </ViewSidebar.Item>
  );
}
