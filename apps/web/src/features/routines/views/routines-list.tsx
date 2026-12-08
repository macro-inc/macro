import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Accessor,
  type Component,
  createMemo,
  type JSX,
  type Signal,
} from 'solid-js';
import type { RoutineRowMenuActions } from '../components/routine-row-menu';
import {
  type RoutinesDiscover,
  RoutinesList,
  type RoutinesListMobileLayoutProps,
} from '../components/routines-list';
import { atLeast, usageShort } from '../components/usage-text';
import type { RoutineListSource } from '../context/routine-sources';
import type { RoutinesUsage } from '../context/usage';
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
  /** Reads what the listed routines spent on AI; absent while usage is off. */
  createUsage?: (routineIds: Accessor<readonly string[]>) => RoutinesUsage;
}) {
  // A phone lists top-level routines only; what they created is on their pages.
  const rows = createRoutineRows(
    props.source,
    props.userId,
    () => !isTouchDevice()
  );
  // Only the owner sees what a routine spent (D6). The list shows top-level
  // routines; what they created is only a count on their cards.
  const ownedIds = createMemo(
    () =>
      rows()
        .filter((row) => row.editable)
        .map((row) => row.id),
    [],
    { equals: (a, b) => a.join() === b.join() }
  );
  const usage = createMemo(() => props.createUsage?.(ownedIds));
  // A phase of the list view's load: what the listed routines spent.
  usePending(
    'routines.usage',
    () => {
      const read = usage();
      if (!read) return false;
      return (
        !read.unit() ||
        ownedIds().some((id) => read.routine(id).status === 'pending')
      );
    },
    { 'routine.count': ownedIds().length }
  );
  const usageOf = (id: string) => {
    const read = usage();
    const unit = read?.unit();
    if (!read || !unit) return undefined;
    const listed = read.routine(id);
    if (listed.status !== 'ready' || !listed.value) return undefined;
    return t('routineUsage.listUsage', {
      usage: atLeast(usageShort(listed.value, unit), listed.value.partial),
    });
  };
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
      usage={usage() ? usageOf : undefined}
    />
  );
}
