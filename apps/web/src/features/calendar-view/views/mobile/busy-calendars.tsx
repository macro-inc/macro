import { SubscriptionMark } from '@app/features/calendar/components/SourceControls';
import type { CalendarSource } from '@app/features/calendar/types';
import { groupCalendarSourcesByAccount } from '@app/features/calendar/utils/calendar-source-groups';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type {
  useAvailabilityCalendarsQuery,
  useSetAvailabilityCalendarMutation,
} from '@queries/calendar/availability';
import { Key } from '@solid-primitives/keyed';
import { Button, Checkbox, Skeleton } from '@ui';
import { createUniqueId, Show } from 'solid-js';
import {
  CalendarSettingsGroup,
  CalendarSettingsRow,
} from './calendar-settings-parts';

type AvailabilityCalendarsQuery = ReturnType<
  typeof useAvailabilityCalendarsQuery
>;
type SetAvailabilityCalendarMutation = ReturnType<
  typeof useSetAvailabilityCalendarMutation
>;

/**
 * The phone Settings page's Busy calendars drill-in. Each connected account's
 * calendars sit under its address, as in the navigation drawer, so same-named
 * calendars on two accounts can be told apart. It reads the page's own
 * availability query, so opening it sends no request of its own, and saves
 * through the page's mutation, which outlives Back, so a save that fails after
 * the list closes still says so.
 */
export function MobileBusyCalendars(props: {
  sources: readonly CalendarSource[];
  busy: AvailabilityCalendarsQuery;
  setBusy: SetAvailabilityCalendarMutation;
}) {
  const user = useUserId();
  const busyCalendars = () =>
    props.busy.isSuccess ? props.busy.data.calendars : [];
  const groups = () =>
    groupCalendarSourcesByAccount(
      props.sources.filter((source) => source.emailLinkId)
    );
  const change = (calendarId: string, checked: boolean) => {
    const userId = user();
    if (!userId) return;
    props.setBusy.mutate(
      { userId, calendarIds: [calendarId], contributesToAvailability: checked },
      {
        onError: () => toast.failure(t('calendar.busyCalendarsSaveError')),
      }
    );
  };
  return (
    <CalendarSettingsGroup title={t('calendar.busyCalendarsTitle')}>
      <Show when={props.busy.isError}>
        <p role="alert" class="p-4">
          {t('calendar.busyCalendarsError')}
          <Button
            variant="ghost"
            onClick={() =>
              fireAndForget(props.busy.refetch(), 'calendar-settings')
            }
          >
            {t('calendar.retry')}
          </Button>
        </p>
      </Show>
      <Show when={props.busy.isLoading}>
        <Skeleton.List
          label={t('calendar.loadingCalendars')}
          variant="entity"
          count={4}
        />
      </Show>
      <Key each={groups()} by={(group) => group.key}>
        {(group) => {
          const heading = createUniqueId();
          return (
            <div role="group" aria-labelledby={heading}>
              <h3
                id={heading}
                class="px-4 pt-3 pb-1 text-xs wrap-anywhere text-ink-extra-muted"
              >
                {group().emailAddress}
              </h3>
              <Key each={group().calendars} by={(source) => source.id}>
                {(source) => {
                  const value = () =>
                    busyCalendars().find(
                      (item) => item.calendarId === source().id
                    )?.contributesToAvailability;
                  return (
                    <CalendarSettingsRow>
                      <Checkbox
                        checked={value() === true}
                        indeterminate={value() === undefined}
                        disabled={
                          value() === undefined || props.setBusy.isPending
                        }
                        class="min-h-10 w-full gap-3"
                        onChange={(checked) => change(source().id, checked)}
                      >
                        <Checkbox.Control />
                        <Checkbox.Label class="flex min-w-0 flex-1 items-center gap-2">
                          <span class="min-w-0 flex-1 wrap-anywhere">
                            {source().name}
                          </span>
                          <Show when={source().isSubscription}>
                            <SubscriptionMark
                              label={t('calendar.subscriptionCalendar')}
                            />
                          </Show>
                        </Checkbox.Label>
                      </Checkbox>
                    </CalendarSettingsRow>
                  );
                }}
              </Key>
            </div>
          );
        }}
      </Key>
    </CalendarSettingsGroup>
  );
}
