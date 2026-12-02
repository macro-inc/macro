import { ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { calendarPeriodLabel } from '@app/features/calendar/utils/calendar-label';
import { For, type ParentProps } from 'solid-js';

/** Match the desktop header while retaining the touch host's existing chrome. */
export function CalendarMainSkeleton(
  props: ParentProps<{ title: string; period: CalendarPeriodView }>
) {
  // Container widths exclude the toolbar's 20px inline inset.
  return (
    <ViewSkeleton.Main>
      <ViewShell.TopBar class="min-h-12 gap-2 py-2">
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <ViewSkeleton.Control control={2} />
          <ViewSkeleton.Control
            control="Today"
            class="hidden @min-[840px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[840px]/split-header:hidden"
          />
          <h1 class="min-w-0 truncate text-xl font-semibold">{props.title}</h1>
          <div class="flex-1" />
          <ViewSkeleton.Control
            control="Booking links"
            class="hidden @min-[1160px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[1160px]/split-header:hidden"
          />
          <div class="hidden items-center gap-1 @min-[740px]/split-header:flex">
            <For each={CALENDAR_PERIODS}>
              {(view) => (
                <ViewSkeleton.Control control={calendarPeriodLabel(view)} />
              )}
            </For>
          </div>
          <ViewSkeleton.Control
            control={calendarPeriodLabel(props.period)}
            class="max-w-18 @min-[740px]/split-header:hidden"
          />
          <ViewSkeleton.Control
            control="+ New ⌄"
            class="hidden @min-[840px]/split-header:inline-flex"
          />
          <ViewSkeleton.Control
            control={1}
            class="@min-[840px]/split-header:hidden"
          />
        </div>
      </ViewShell.TopBar>
      {props.children}
    </ViewSkeleton.Main>
  );
}
