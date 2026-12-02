import { ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import {
  calendarMonthLabel,
  calendarPeriodLabel,
} from '@app/features/calendar/utils/calendar-label';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import { createSignal, For, type ParentProps } from 'solid-js';

/** Match the desktop header while retaining the touch host's existing chrome. */
export function CalendarMainSkeleton(
  props: ParentProps<{ date: Date; period: CalendarPeriodView }>
) {
  const [controls, setControls] = createSignal<HTMLDivElement>();
  const collapsed = createLabelCollapse(controls, () => [
    'views',
    'new',
    'title',
    'year',
    'today',
  ]);
  const title = () => {
    if (collapsed('year')) return calendarMonthLabel(props.date, 'month');
    if (collapsed('title')) return calendarMonthLabel(props.date, 'short');
    return calendarMonthLabel(props.date);
  };
  return (
    <ViewSkeleton.Main>
      <ViewShell.TopBar class="min-h-12 gap-2 py-2">
        <div
          ref={setControls}
          class="flex min-w-0 flex-1 flex-wrap items-center gap-2"
        >
          <ViewSkeleton.Control control={2} />
          <ViewSkeleton.Control control={collapsed('today') ? 1 : 'Today'} />
          <h1 class="min-w-0 max-w-full shrink-0 truncate text-xl font-semibold">
            {title()}
          </h1>
          <div class="flex-1" />
          <div
            class="items-center gap-1"
            classList={{
              hidden: collapsed('views'),
              flex: !collapsed('views'),
            }}
          >
            <For each={CALENDAR_PERIODS}>
              {(view) => (
                <ViewSkeleton.Control control={calendarPeriodLabel(view)} />
              )}
            </For>
          </div>
          <ViewSkeleton.Control
            control={calendarPeriodLabel(props.period)}
            class={collapsed('views') ? 'max-w-18' : 'hidden'}
          />
          <ViewSkeleton.Control control={collapsed('new') ? 1 : '+ New ⌄'} />
        </div>
      </ViewShell.TopBar>
      {props.children}
    </ViewSkeleton.Main>
  );
}
