import { ViewNavigationControls, ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import { useCalendarSearchUiFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import {
  type CalendarMonthLabelFormat,
  calendarMonthLabel,
  calendarPeriodLabel,
} from '@app/features/calendar/utils/calendar-label';
import { t } from '@app/lib/i18n';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import { cn } from '@ui';
import {
  createMemo,
  createSignal,
  For,
  type ParentProps,
  Show,
} from 'solid-js';
import {
  MonthTitleWidth,
  monthTitlesOfYear,
} from '../components/month-title-width';

/** Match the desktop header while retaining the touch host's existing chrome. */
export function CalendarMainSkeleton(
  props: ParentProps<{ date: Date; period: CalendarPeriodView }>
) {
  return (
    <ViewSkeleton.Main>
      <CalendarHeaderSkeleton date={props.date} period={props.period} />
      {props.children}
    </ViewSkeleton.Main>
  );
}

/** The desktop header's placeholder, collapsing its labels as the header does. */
export function CalendarHeaderSkeleton(props: {
  date: Date;
  period: CalendarPeriodView;
}) {
  const searchEnabled = useCalendarSearchUiFlag();
  const [controls, setControls] = createSignal<HTMLDivElement>();
  const collapsed = createLabelCollapse(
    controls,
    () => ['search', 'views', 'new', 'title', 'gaps', 'year', 'today'],
    { watchContent: true }
  );
  const titleFormat = (): CalendarMonthLabelFormat => {
    if (collapsed('year')) return 'month';
    if (collapsed('title')) return 'short';
    return 'full';
  };
  const titleLabel = (date: Date) => calendarMonthLabel(date, titleFormat());
  const titleWidthLabels = createMemo(() =>
    monthTitlesOfYear(props.date.getFullYear(), titleLabel)
  );
  // Each placeholder holds its control's label and pads it by the control's
  // icons, caret and padding, so it collapses where the header's does in any
  // language.
  return (
    <ViewShell.TopBar class="h-auto min-h-12 gap-2 py-2" navigation={false}>
      <div
        ref={setControls}
        class={cn(
          'flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2',
          collapsed('gaps') && 'gap-1'
        )}
      >
        <div
          class={cn(
            'flex min-w-0 shrink-0 items-center gap-2',
            collapsed('gaps') && 'gap-1'
          )}
        >
          <ViewNavigationControls size="icon-md" />
          <ViewSkeleton.Control control={2} />
          <Show
            when={!collapsed('today')}
            fallback={<ViewSkeleton.Control control={1} />}
          >
            <ViewSkeleton.Control control="Today" class="px-[9px]" />
          </Show>
        </div>
        <h1 class="grid min-w-0 max-w-full shrink-0 grid-cols-[minmax(0,max-content)] overflow-hidden">
          <MonthTitleWidth labels={titleWidthLabels()} />
          <span
            data-title-label=""
            class="col-start-1 row-start-1 min-w-0 truncate px-2 text-xl font-semibold tabular-nums"
          >
            {titleLabel(props.date)}
          </span>
        </h1>
        <div class="min-w-0 flex-1" />
        <div
          class={cn(
            'ml-auto flex shrink-0 items-center gap-2',
            collapsed('gaps') && 'gap-1'
          )}
        >
          <Show
            when={!collapsed('views')}
            fallback={
              <ViewSkeleton.Control
                control={calendarPeriodLabel(props.period)}
                class="px-5"
              />
            }
          >
            <div class="flex items-center gap-0.5 px-[3px]">
              <For each={CALENDAR_PERIODS}>
                {(view) => (
                  <ViewSkeleton.Control
                    control={calendarPeriodLabel(view)}
                    class="px-[13px]"
                  />
                )}
              </For>
            </div>
          </Show>
          <Show
            when={!collapsed('new')}
            fallback={<ViewSkeleton.Control control={1} />}
          >
            <ViewSkeleton.Control control={t('create.new')} class="px-[31px]" />
          </Show>
        </div>
        <Show when={searchEnabled()}>
          <ViewSkeleton.Control
            control={1}
            class={collapsed('search') ? undefined : 'w-52'}
          />
        </Show>
      </div>
    </ViewShell.TopBar>
  );
}
