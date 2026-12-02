import { ViewNavigationControls, ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import { useCalendarSearchUiFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import {
  type CalendarTitleSize,
  calendarPeriodLabel,
  calendarTitleLabel,
} from '@app/features/calendar/utils/calendar-label';
import { t } from '@app/lib/i18n';
import { cn } from '@ui/utils/classname';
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
  // Container widths exclude the toolbar's 20px inline inset. Each placeholder
  // holds its control's label and pads it by the control's icons, caret and
  // padding, so the row wraps where the header's does in any language: the
  // title keeps the widest month's width beside the date controls, and the
  // actions go below it.
  return (
    <ViewShell.TopBar class="h-auto min-h-12 gap-2 py-2" navigation={false}>
      <div class="flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2 @max-[420px]/split-header:gap-1">
        <div class="mr-auto flex min-w-0 items-center gap-2 @max-[420px]/split-header:gap-1">
          <ViewNavigationControls size="icon-md" />
          <ViewSkeleton.Control control={2} />
          <ViewSkeleton.Control
            control="Today"
            class="hidden px-[9px] @min-[840px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[840px]/split-header:hidden"
          />
          <h1 class="grid min-w-0 grid-cols-[minmax(0,max-content)] overflow-hidden">
            <TitleSkeleton
              month={props.month}
              size="full"
              class="hidden @min-[400px]/split-header:grid"
            />
            <TitleSkeleton
              month={props.month}
              size="short"
              class="hidden @min-[320px]/split-header:grid @min-[400px]/split-header:hidden"
            />
            <TitleSkeleton
              month={props.month}
              size="month"
              class="grid @min-[320px]/split-header:hidden"
            />
          </h1>
        </div>
        <div class="ml-auto flex shrink-0 items-center gap-2 @max-[420px]/split-header:gap-1">
          <ViewSkeleton.Control
            control={t('calendar.bookingLinks')}
            class="hidden px-[33px] @min-[1160px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[1160px]/split-header:hidden"
          />
          <div class="hidden items-center gap-0.5 px-[3px] @min-[740px]/split-header:flex">
            <For each={CALENDAR_PERIODS}>
              {(view) => (
                <ViewSkeleton.Control
                  control={calendarPeriodLabel(view)}
                  class="px-[13px]"
                />
              )}
            </For>
          </div>
          <ViewSkeleton.Control
            control={calendarPeriodLabel(props.period)}
            class="px-5 @min-[740px]/split-header:hidden"
          />
          <ViewSkeleton.Control
            control={t('create.new')}
            class="hidden px-[31px] @min-[840px]/split-header:inline-flex"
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

/** The title in one of the header's sizes, as wide as the year's widest. */
function TitleSkeleton(props: {
  month: Date;
  size: CalendarTitleSize;
  class: string;
}) {
  const label = (date: Date) => calendarTitleLabel(date, props.size);
  return (
    <span
      class={cn(
        'col-start-1 row-start-1 min-w-0 grid-cols-[minmax(0,max-content)]',
        props.class
      )}
    >
      <MonthTitleWidth
        labels={monthTitlesOfYear(props.month.getFullYear(), label)}
      />
      <span
        data-title-label=""
        class="col-start-1 row-start-1 min-w-0 truncate px-2 text-xl font-semibold tabular-nums"
      >
        {label(props.month)}
      </span>
    </span>
  );
}
