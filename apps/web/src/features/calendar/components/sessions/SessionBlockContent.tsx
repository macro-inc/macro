import { formatDuration } from '@app/components/date-time-range/time-options';
import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { cn } from '@ui';
import { differenceInMinutes } from 'date-fns';
import { Show } from 'solid-js';
import {
  type CalendarSessionBlock,
  sessionBlockLayout,
  sessionStatusTone,
  shouldShowSessionTime,
} from '../../core/calendar-session';
import type { CalendarTimeFormat } from '../../types';
import {
  formatCompactCalendarTime,
  formatCompactCalendarTimeRange,
} from '../../utils/time-format';
import { TaskCheck } from '../tasks/TaskCheck';

export interface SessionRenderProps {
  event: { start: Date | null; end: Date | null };
  view?: { type: string };
  isMirror: boolean;
  isDragging: boolean;
  isResizing: boolean;
}

/**
 * A block of a task's time on the grid: its checkbox, title and time range
 * following the event block's layout (two lines at 1h and 30m, one line at
 * 15m), with live range and duration while dragging or resizing.
 */
export function SessionBlockContent(props: {
  block: CalendarSessionBlock;
  renderProps: SessionRenderProps;
  isSelected: boolean;
  timeFormat: CalendarTimeFormat;
  timeZone?: string;
  isNarrow?: boolean;
  canComplete: boolean;
  onComplete: () => void;
  timerSeconds?: number;
}) {
  const title = () => props.block.task?.title || t('calendar.untitledTask');
  const isLiveDrag = () =>
    props.renderProps.isMirror ||
    props.renderProps.isDragging ||
    props.renderProps.isResizing;
  const activeSpan = () => {
    const start = props.renderProps.event.start;
    const end = props.renderProps.event.end;
    if (isLiveDrag() && start && end) return { start, end };
    return { start: props.block.start, end: props.block.end };
  };
  const isMonthView = () => props.renderProps.view?.type === 'dayGridMonth';
  const layout = () => {
    if (isMonthView()) return 'single-line';
    const { start, end } = activeSpan();
    return sessionBlockLayout(start, end);
  };
  const isSingleLine = () => layout() === 'single-line';
  const statusTone = () => sessionStatusTone(props.block.task);
  const timeText = () => {
    if (
      !shouldShowSessionTime({
        isNarrow: props.isNarrow,
        viewType: props.renderProps.view?.type,
        isLiveDrag: isLiveDrag(),
      })
    ) {
      return undefined;
    }
    const { start, end } = activeSpan();
    if (isLiveDrag()) {
      const minutes = Math.max(1, differenceInMinutes(end, start));
      const range = formatCompactCalendarTimeRange(
        start,
        end,
        props.timeFormat,
        ' – ',
        props.timeZone
      );
      return `${range} · ${formatDuration(minutes)}`;
    }
    if (isSingleLine()) {
      return formatCompactCalendarTime(
        start,
        props.timeFormat,
        true,
        props.timeZone
      );
    }
    return formatCompactCalendarTimeRange(
      start,
      end,
      props.timeFormat,
      ' – ',
      props.timeZone
    );
  };

  return (
    <div
      class={cn(
        'calendar-session-content flex h-full min-h-0 w-full min-w-0 overflow-hidden',
        isSingleLine()
          ? 'calendar-session-layout-single-line flex-row items-center gap-1'
          : 'calendar-session-layout-stacked flex-col',
        layout() === 'compact' && 'calendar-session-layout-compact'
      )}
      data-calendar-session={props.block.blockId}
      data-session-kind={props.block.kind}
      data-session-layout={layout()}
      data-status-tone={statusTone()}
      data-session-selected={props.isSelected || undefined}
      data-completed={props.block.task?.completed || undefined}
      data-timing={props.timerSeconds !== undefined || undefined}
      data-live-drag={isLiveDrag() || undefined}
    >
      <Show
        when={isSingleLine()}
        fallback={
          <>
            <span class="flex min-w-0 shrink-0 items-center gap-1">
              <Show when={props.block.task}>
                {(task) => (
                  <TaskCheck
                    title={title()}
                    statusId={task().statusId}
                    completed={task().completed}
                    canComplete={props.canComplete}
                    onComplete={props.onComplete}
                    class="calendar-session-check size-3.5"
                  />
                )}
              </Show>
              <span class="calendar-event-title min-w-0 max-w-full shrink truncate font-medium leading-tight">
                {title()}
              </span>
              <Show when={props.timerSeconds !== undefined}>
                <TimerCount
                  compact
                  seconds={props.timerSeconds ?? 0}
                  class="ms-auto shrink-0 text-xs leading-tight text-failure"
                />
              </Show>
            </span>
            <Show when={timeText()}>
              {(text) => (
                <span class="calendar-session-time calendar-event-time shrink-0 truncate leading-tight tabular-nums">
                  {text()}
                </span>
              )}
            </Show>
          </>
        }
      >
        <Show when={props.block.task}>
          {(task) => (
            <TaskCheck
              title={title()}
              statusId={task().statusId}
              completed={task().completed}
              canComplete={props.canComplete}
              onComplete={props.onComplete}
              class="calendar-session-check size-3.5"
            />
          )}
        </Show>
        <span class="calendar-event-title min-w-0 flex-1 truncate font-medium leading-tight">
          {title()}
        </span>
        <Show
          when={props.timerSeconds !== undefined && !isLiveDrag()}
          fallback={
            <Show when={timeText()}>
              {(text) => (
                <span class="calendar-session-time calendar-event-time shrink-0 leading-tight tabular-nums">
                  {text()}
                </span>
              )}
            </Show>
          }
        >
          <TimerCount
            compact
            seconds={props.timerSeconds ?? 0}
            class="shrink-0 text-xs leading-tight text-failure"
          />
        </Show>
      </Show>
    </div>
  );
}

/** A task dragged from the Tasks list, as the planned hour it would become. */
export function SessionDragPreview(props: {
  title: string;
  renderProps?: SessionRenderProps;
  timeFormat?: CalendarTimeFormat;
  timeZone?: string;
}) {
  const timeText = () => {
    const start = props.renderProps?.event.start;
    const end = props.renderProps?.event.end;
    if (!start || !end || !props.timeFormat) return undefined;
    return formatCompactCalendarTimeRange(
      start,
      end,
      props.timeFormat,
      ' – ',
      props.timeZone
    );
  };
  return (
    <div
      class="calendar-session-content calendar-session-layout-stacked flex h-full min-h-0 w-full min-w-0 flex-col overflow-hidden"
      data-live-drag=""
    >
      <span class="flex min-w-0 shrink-0 items-center gap-1">
        <TaskStatusIcon
          completed={false}
          decorative
          class="size-3.5 shrink-0"
        />
        <span class="calendar-event-title min-w-0 flex-1 truncate font-medium leading-tight">
          {props.title || t('calendar.untitledTask')}
        </span>
      </span>
      <Show when={timeText()}>
        {(text) => (
          <span class="calendar-session-time calendar-event-time shrink-0 truncate leading-tight tabular-nums">
            {text()}
          </span>
        )}
      </Show>
    </div>
  );
}
