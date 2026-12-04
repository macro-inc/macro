import { SubscriptionMark } from '@app/features/calendar/components/SourceControls';
import type { CalendarSource } from '@app/features/calendar/types';
import { groupCalendarSourcesByAccount } from '@app/features/calendar/utils/calendar-source-groups';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useAvailabilityCalendarsQuery,
  useSetAvailabilityCalendarMutation,
} from '@queries/calendar/availability';
import { Button, Checkbox } from '@ui';
import { createUniqueId, For, Show } from 'solid-js';
import {
  CalendarSettingsGroup,
  CalendarSettingsRow,
} from './calendar-settings-parts';

/**
 * The phone Settings page's Busy calendars drill-in. Each connected account's
 * calendars sit under its address, as in the navigation drawer, so same-named
 * calendars on two accounts can be told apart.
 */
export function MobileBusyCalendars(props: {
  sources: readonly CalendarSource[];
}) {
  const user = useUserId();
  const busy = useAvailabilityCalendarsQuery(user);
  const setBusy = useSetAvailabilityCalendarMutation();
  const busyCalendars = () => (busy.isSuccess ? busy.data.calendars : []);
  const groups = () =>
    groupCalendarSourcesByAccount(
      props.sources.filter((source) => source.emailLinkId)
    );
  const change = (calendarId: string, checked: boolean) => {
    const userId = user();
    if (!userId) return;
    setBusy.mutate(
      { userId, calendarIds: [calendarId], contributesToAvailability: checked },
      {
        onError: () => toast.failure(t('calendar.busyCalendarsSaveError')),
      }
    );
  };
  return (
    <CalendarSettingsGroup title={t('calendar.busyCalendarsTitle')}>
      <Show when={busy.isError}>
        <p role="alert" class="p-4">
          {t('calendar.busyCalendarsError')}
          <Button
            variant="ghost"
            onClick={() => fireAndForget(busy.refetch(), 'calendar-settings')}
          >
            {t('common.retry')}
          </Button>
        </p>
      </Show>
      <Show when={busy.isLoading}>
        <p role="status" class="p-4">
          {t('calendar.loadingCalendars')}
        </p>
      </Show>
      <For each={groups()}>
        {(group) => {
          const heading = createUniqueId();
          return (
            <div role="group" aria-labelledby={heading}>
              <h3
                id={heading}
                class="truncate px-4 pt-3 pb-1 text-xs text-ink-extra-muted"
              >
                {group.emailAddress}
              </h3>
              <For each={group.calendars}>
                {(source) => {
                  const value = () =>
                    busyCalendars().find(
                      (item) => item.calendarId === source.id
                    )?.contributesToAvailability;
                  return (
                    <CalendarSettingsRow>
                      <Checkbox
                        checked={value() === true}
                        indeterminate={value() === undefined}
                        disabled={value() === undefined || setBusy.isPending}
                        class="min-h-10 w-full gap-3"
                        onChange={(checked) => change(source.id, checked)}
                      >
                        <Checkbox.Control />
                        <Checkbox.Label class="flex min-w-0 flex-1 items-center gap-2">
                          <span class="min-w-0 flex-1 wrap-anywhere">
                            {source.name}
                          </span>
                          <Show when={source.isSubscription}>
                            <SubscriptionMark
                              label={t('calendar.settingsSubscriptionCalendar')}
                            />
                          </Show>
                        </Checkbox.Label>
                      </Checkbox>
                    </CalendarSettingsRow>
                  );
                }}
              </For>
            </div>
          );
        }}
      </For>
    </CalendarSettingsGroup>
  );
}
