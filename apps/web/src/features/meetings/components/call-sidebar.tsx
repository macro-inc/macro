import { t } from '@app/lib/i18n';
import PhoneIcon from '@icon/system/regular/phone.svg';
import { Key } from '@solid-primitives/keyed';
import { cn, Skeleton, Tooltip } from '@ui';
import { For, Show } from 'solid-js';
import { isKeyboardActivation } from '../../calendar/utils/composer-focus';
import type { ActiveQuickCall } from '../context/call-sidebar';
import type { UpcomingCalendarEvent } from '../core/upcoming-calendar-events';

function CallListError(props: { message: string; onRetry: () => void }) {
  return (
    <div
      class="flex items-center justify-between gap-2 px-2 py-1 text-xs text-ink-muted"
      role="status"
    >
      <span>{props.message}</span>
      <button type="button" class="shrink-0 underline" onClick={props.onRetry}>
        {t('calendar.retry')}
      </button>
    </div>
  );
}

export function CallSidebar(props: {
  active: ActiveQuickCall[];
  upcoming: UpcomingCalendarEvent[];
  upcomingLoading: boolean;
  activeFailed?: boolean;
  upcomingFailed?: boolean;
  selectedEventId?: string;
  when: (call: UpcomingCalendarEvent) => string;
  canJoin: (event: UpcomingCalendarEvent) => boolean;
  onOpenEvent: (
    event: UpcomingCalendarEvent,
    anchor: HTMLElement,
    keyboard: boolean
  ) => void;
  onJoin: (url: string) => void;
  onRetryActive: () => void;
  onRetryUpcoming: () => void;
}) {
  return (
    <div class="flex min-w-0 flex-col gap-1 overflow-x-clip">
      <For each={props.active}>
        {(call) => (
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-lg bg-hover px-2 py-2 text-left hover:bg-active focus-visible:bg-active"
            onClick={() => props.onJoin(call.url)}
            aria-label={t('calendar.joinEvent', { title: call.title })}
          >
            <PhoneIcon
              aria-hidden="true"
              class="size-3.5 shrink-0 text-success"
            />
            <Tooltip as="span" class="min-w-0 flex-1" label={call.title}>
              <span class="truncate text-xs font-medium text-ink">
                {call.title}
              </span>
            </Tooltip>
            <span class="ml-auto shrink-0 text-[10px] text-success">
              {t('calendar.liveNow')}
            </span>
          </button>
        )}
      </For>
      <Show when={props.active.length > 0 && props.activeFailed}>
        <CallListError
          message={t('calendar.activeCallsFailed')}
          onRetry={props.onRetryActive}
        />
      </Show>
      <Key each={props.upcoming} by="id">
        {(calendarEvent) => (
          <div
            class={cn(
              'min-w-0 overflow-hidden rounded-lg',
              props.selectedEventId === calendarEvent().id
                ? 'bg-active'
                : 'hover:bg-hover'
            )}
          >
            <div class="flex w-full items-center gap-2 px-2 py-2">
              <button
                type="button"
                class="flex min-w-0 flex-1 items-center gap-2 text-left focus-visible:bg-hover"
                onClick={(event) =>
                  props.onOpenEvent(
                    calendarEvent(),
                    event.currentTarget,
                    isKeyboardActivation(event)
                  )
                }
                aria-label={t('calendar.openEvent', {
                  title: calendarEvent().title,
                })}
                aria-current={
                  props.selectedEventId === calendarEvent().id
                    ? 'true'
                    : undefined
                }
              >
                <span
                  aria-hidden="true"
                  class="size-2.5 shrink-0 rounded-sm"
                  style={{ 'background-color': calendarEvent().color }}
                />
                <Tooltip
                  as="span"
                  class="min-w-0 flex-1"
                  label={calendarEvent().title}
                >
                  <span class="truncate text-xs text-ink">
                    {calendarEvent().title}
                  </span>
                </Tooltip>
                <span class="ml-auto shrink-0 text-xs tabular-nums text-ink-muted">
                  {props.when(calendarEvent())}
                </span>
              </button>
              <Show
                when={props.canJoin(calendarEvent()) && calendarEvent().url}
              >
                {(url) => (
                  <button
                    type="button"
                    class="shrink-0 rounded-md bg-ink-muted/10 px-2 py-1 text-xs text-ink hover:bg-active"
                    aria-label={t('calendar.joinEvent', {
                      title: calendarEvent().title,
                    })}
                    onClick={() => props.onJoin(url())}
                  >
                    {t('calendar.join')}
                  </button>
                )}
              </Show>
            </div>
          </div>
        )}
      </Key>
      <Show when={props.upcomingLoading && props.upcoming.length === 0}>
        <Skeleton.Root
          label={t('calendar.loadingEvents')}
          class="space-y-1 px-2 py-1"
        >
          <Skeleton.Box class="h-7 w-full" />
          <Skeleton.Box class="h-7 w-full" />
        </Skeleton.Root>
      </Show>
      <Show when={props.upcomingFailed}>
        <CallListError
          message={t('calendar.upcomingEventsFailed')}
          onRetry={props.onRetryUpcoming}
        />
      </Show>
      <Show
        when={
          !props.upcomingLoading &&
          !props.upcomingFailed &&
          props.upcoming.length === 0
        }
      >
        <p class="px-2 py-1 text-xs text-ink-muted">
          {t('calendar.noUpcomingEvents')}
        </p>
      </Show>
    </div>
  );
}
