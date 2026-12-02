import { ViewNavigationControls, ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import { useCalendarSearchUiFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import {
  calendarMonthLabel,
  calendarPeriodLabel,
} from '@app/features/calendar/utils/calendar-label';
import { For, type ParentProps, Show } from 'solid-js';
import {
  MonthTitleWidth,
  monthTitlesOfYear,
} from '../components/month-title-width';

/** Match the desktop header while retaining the touch host's existing chrome. */
export function CalendarMainSkeleton(
  props: ParentProps<{ month: Date; period: CalendarPeriodView }>
) {
  return (
    <ViewSkeleton.Main>
      <CalendarHeaderSkeleton month={props.month} period={props.period} />
      {props.children}
    </ViewSkeleton.Main>
  );
}

/** The desktop header's placeholder, wrapping onto the rows the header takes. */
export function CalendarHeaderSkeleton(props: {
  month: Date;
  period: CalendarPeriodView;
}) {
  const searchEnabled = useCalendarSearchUiFlag();
  // Container widths exclude the toolbar's 20px inline inset. Placeholders
  // take their controls' widths, so the row wraps where the header's does:
  // the title keeps the widest month's width beside the date controls, and
  // the actions go below it.
  return (
    <ViewShell.TopBar class="h-auto min-h-12 gap-2 py-2" navigation={false}>
      <div class="flex min-w-0 flex-1 flex-wrap items-center gap-2 @max-[420px]/split-header:gap-1">
        <div class="flex min-w-0 items-center gap-2 @max-[420px]/split-header:gap-1">
          <ViewNavigationControls size="icon-md" />
          <ViewSkeleton.Control control={2} />
          <ViewSkeleton.Control
            control="Today"
            class="hidden w-[59px] @min-[840px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[840px]/split-header:hidden"
          />
          <h1 class="grid min-w-0 grid-cols-[minmax(0,max-content)] overflow-hidden">
            <MonthTitleWidth
              labels={monthTitlesOfYear(
                props.month.getFullYear(),
                calendarMonthLabel
              )}
            />
            <span class="col-start-1 row-start-1 min-w-0 truncate px-2 text-xl font-semibold">
              {calendarMonthLabel(props.month)}
            </span>
          </h1>
        </div>
        <div class="ml-auto flex shrink-0 items-center gap-2 @max-[420px]/split-header:gap-1">
          <ViewSkeleton.Control
            control="Booking links"
            class="hidden w-[155px] @min-[1160px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[1160px]/split-header:hidden"
          />
          <div class="hidden w-[274px] items-center justify-between @min-[740px]/split-header:flex">
            <For each={CALENDAR_PERIODS}>
              {(view) => (
                <ViewSkeleton.Control control={calendarPeriodLabel(view)} />
              )}
            </For>
          </div>
          <ViewSkeleton.Control
            control={calendarPeriodLabel(props.period)}
            class="w-[83px] @min-[740px]/split-header:hidden"
          />
          <ViewSkeleton.Control
            control="+ New ⌄"
            class="hidden w-[92px] @min-[840px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[840px]/split-header:hidden"
          />
        </div>
        <Show when={searchEnabled()}>
          <ViewSkeleton.Control
            control={1}
            class="@min-[1020px]/split-header:w-52"
          />
        </Show>
      </div>
    </ViewShell.TopBar>
  );
}
