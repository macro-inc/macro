import { OutsideFlow, useFlow } from '@app/observability/flow';
import { SnapPager } from '@ui/components/SnapPager/SnapPager';
import {
  type Accessor,
  createMemo,
  For,
  type JSX,
  on,
  Show,
  untrack,
} from 'solid-js';
import {
  createPageStaging,
  type ScheduleIdle,
} from '../primitives/create-page-staging';
import { type CalendarPageId, useCalendarPager } from './CalendarPagerContext';

interface StagedCalendarPagesProps {
  inert: (id: CalendarPageId) => boolean;
  /** True while off-screen pages wait, such as for the visible page's data. */
  paused?: Accessor<boolean>;
  /** How many pages from the viewport off-screen builds go; all by default. */
  reach?: Accessor<number>;
  /** When off-screen pages are built: the main thread's idle time by default. */
  schedule?: ScheduleIdle;
  children: (id: CalendarPageId) => JSX.Element;
}

/**
 * A page built off screen loads outside the view's flow: the view is ready
 * when the page the reader sees is. It stays outside once paged to.
 */
function StagedPage(props: { onScreen: boolean; children: JSX.Element }) {
  return untrack(() => props.onScreen) ? (
    props.children
  ) : (
    <OutsideFlow>{props.children}</OutsideFlow>
  );
}

/**
 * The pager's seven page frames, each building its page only once it is on
 * screen or the main thread is idle, so opening the calendar or changing its
 * view waits for one grid instead of seven. A new view starts over, since it
 * remounts every built grid.
 */
export function StagedCalendarPages(props: StagedCalendarPagesProps) {
  const calendarPager = useCalendarPager();
  const flow = useFlow();
  const staging = createMemo(
    on(calendarPager.periodView, () =>
      createPageStaging({
        pages: calendarPager.pager.pages,
        activePage: calendarPager.activePageId,
        viewport: calendarPager.pager.fractionalPosition,
        moving: () =>
          calendarPager.pager.phase() !== 'idle' ||
          calendarPager.pager.locked(),
        paused: props.paused,
        reach: props.reach,
        trace: calendarPager.viewTrace() ?? {
          run: (work) => flow.span.run(work),
        },
        schedule: props.schedule,
      })
    )
  );
  return (
    <For each={calendarPager.pager.pages()}>
      {(page) => (
        <SnapPager.Page page={page} inert={props.inert(page.key)}>
          <Show when={staging().isBuilt(page.key)}>
            <StagedPage onScreen={staging().isBuiltOnScreen(page.key)}>
              {props.children(page.key)}
            </StagedPage>
          </Show>
        </SnapPager.Page>
      )}
    </For>
  );
}
