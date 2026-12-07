import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import type { Accessor, Component, JSX, Signal } from 'solid-js';
import type { RoutineRowMenuActions } from '../components/routine-row-menu';
import {
  type RoutinesDiscover,
  RoutinesList,
  type RoutinesListMobileLayoutProps,
} from '../components/routines-list';
import type { RoutineListSource } from '../context/routine-sources';
import type { RoutineTemplate } from '../core/routine-templates';
import type { RoutineRow } from '../core/types';
import { createRoutineRows } from '../primitives/routines-list';
import type { RoutineListTab } from '../routine-navigation';
import { toggleRoutine } from '../routine-toggle';

export function RoutinesListView(props: {
  source: RoutineListSource;
  userId: Accessor<string | undefined>;
  /** The touch list's frame, from the entry that picks the device. */
  mobileLayout?: Component<RoutinesListMobileLayoutProps>;
  mobileLeading?: JSX.Element;
  search?: Signal<string>;
  registerSearchFocus?: (focus: () => void) => void;
  onCreate(): void;
  onOpen(id: string): void;
  /** A draft form above the desktop All view's suggestions. */
  composer?: JSX.Element;
  /** Templates to start from, above the list. */
  templates?: RoutineTemplate[];
  onTemplate?: (template: RoutineTemplate) => void;
  /** Suggestions: a row above the list and the Discover tab. */
  discover?: RoutinesDiscover;
  tab?: RoutineListTab;
  onTabChange?: (tab: RoutineListTab) => void;
  /** What each row's context menu does; absent where rows have none. */
  menu?: RoutineRowMenuActions;
}) {
  // A phone lists top-level routines only; what they created is on their pages.
  const rows = createRoutineRows(
    props.source,
    props.userId,
    () => !isTouchDevice()
  );
  // Turning one off on desktop can be taken back; a phone keeps its list as it was.
  const toggle = (row: RoutineRow) =>
    toggleRoutine(props.source, row, { undo: !isTouchDevice() });
  return (
    <RoutinesList
      mobileLayout={props.mobileLayout}
      mobileLeading={props.mobileLeading}
      search={props.search}
      registerSearchFocus={props.registerSearchFocus}
      rows={rows()}
      loading={props.source.loading()}
      error={props.source.error()}
      onRetry={() => fireAndForget(props.source.refresh(), 'routines')}
      onCreate={props.onCreate}
      onOpen={props.onOpen}
      composer={props.composer}
      pendingId={props.source.pendingId()}
      onToggle={toggle}
      templates={props.templates}
      onTemplate={props.onTemplate}
      discover={props.discover}
      tab={props.tab}
      onTabChange={props.onTabChange}
      menu={props.menu}
    />
  );
}
