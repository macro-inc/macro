import type { SoupGroupHeaderRow } from '@app/features/soup';
import { t } from '@app/lib/i18n';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, tryMacroId } from '@core/user';
import { getPropertyOptionLabel } from '@entity';
import { SOUP_ROW_CLASS } from '@entity/composed/list-entity/row-geometry';
import { useListLayout } from '@entity/composed/list-entity/shared';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import ProjectIcon from '@icon/system/regular/cube.svg';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property';
import { AssigneeAvatar } from '@property/agent-assignee/AgentPortrait';
import { EntityDisplayName } from '@property/component/EntityDisplayName';
import { PropertyValueIcon } from '@property/component/propertyValue';
import { PropertyEmptyIcon } from '@property/extractors/PropertyEmpty';
import { usePropertyEntityDisplay } from '@property/hooks/usePropertyEntityDisplay';
import { usePropertyUserDisplay } from '@property/hooks/usePropertyUserDisplay';
import { useTaskStatus } from '@property/hooks/useTaskStatus';
import { systemOptionLabel } from '@property/utils/system-labels';
import {
  systemTaskStatusId,
  type TaskStatus,
  taskStatusOwnColor,
} from '@property/utils/task-status';
import { ComposerSurface, cn, Layer } from '@ui';
import { createMemo, type JSX, Match, Show, Switch } from 'solid-js';
import type { TaskGroupBy } from '../../types';

export const EMPTY_GROUP_PROPERTY_IDS: Partial<Record<TaskGroupBy, string>> = {
  priority: SYSTEM_PROPERTY_IDS.PRIORITY,
  project: SYSTEM_PROPERTY_IDS.PROJECT,
  assignee: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  date: SYSTEM_PROPERTY_IDS.DUE_DATE,
  due_date: SYSTEM_PROPERTY_IDS.DUE_DATE,
  start_date: SYSTEM_PROPERTY_IDS.START_DATE,
};

/** The group of tasks without the date a date grouping buckets by. */
export function isNoDateGroup(groupBy: TaskGroupBy, groupId: string) {
  return (
    (groupBy === 'due_date' && groupId === 'no_due_date') ||
    (groupBy === 'start_date' && groupId === 'no_start_date')
  );
}

const STATUS_GROUP_HEADER_TINTS: Record<string, string> = {
  [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED]:
    'bg-task-status-not-started/5 border-task-status-not-started/10 data-highlighted:bg-task-status-not-started/10 hover:bg-task-status-not-started/10',
  [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]:
    'bg-task-status-in-progress/5 border-task-status-in-progress/10 data-highlighted:bg-task-status-in-progress/10 hover:bg-task-status-in-progress/10',
  [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW]:
    'bg-task-status-in-review/5 border-task-status-in-review/10 data-highlighted:bg-task-status-in-review/10 hover:bg-task-status-in-review/10',
  [PROPERTY_OPTION_IDS.STATUS.COMPLETED]:
    'bg-task-status-completed/5 border-task-status-completed/10 data-highlighted:bg-task-status-completed/10 hover:bg-task-status-completed/10',
  [PROPERTY_OPTION_IDS.STATUS.CANCELED]:
    'bg-task-status-canceled/5 border-task-status-canceled/10 data-highlighted:bg-task-status-canceled/10 hover:bg-task-status-canceled/10',
};

/** The tint for a status with its own color, set as `--status-tint`. */
const OWN_COLOR_TINT =
  'bg-(--status-tint)/5 border-(--status-tint)/10 data-highlighted:bg-(--status-tint)/10 hover:bg-(--status-tint)/10';

export type StatusGroupHeaderTint = {
  class?: string;
  style?: JSX.CSSProperties;
};

/**
 * A status group's header tint: the option's own color when it has one, else
 * the color of the system option it stands for.
 */
export function statusGroupHeaderTint(
  status: TaskStatus | undefined
): StatusGroupHeaderTint {
  const own = taskStatusOwnColor(status);
  if (own) return { class: OWN_COLOR_TINT, style: { '--status-tint': own } };
  const systemId = systemTaskStatusId(status);
  return { class: systemId ? STATUS_GROUP_HEADER_TINTS[systemId] : undefined };
}

export function TaskGroupHeader(props: {
  /** The row's element id, for `aria-activedescendant`. */
  id: string;
  row: SoupGroupHeaderRow;
  groupBy: TaskGroupBy;
  expanded: boolean;
  focused: boolean;
  /** Grid columns the header row spans. */
  columnCount: number;
  onToggle: () => void;
  onFocus: () => void;
}) {
  const isWide = useListLayout()?.isWide ?? (() => true);
  const alignWithRows = () => isWide() && !isMobile();
  const agent = usePropertyUserDisplay(() =>
    props.groupBy === 'assignee' && isBotPrincipalId(props.row.groupId)
      ? props.row.groupId
      : ''
  );
  // The grouped page names a project group the viewer can read; a group still
  // labeled by its key resolves the name here.
  const unnamedProjectId = () =>
    props.groupBy === 'project' && props.row.label === props.row.groupId
      ? props.row.groupId
      : '';
  const project = usePropertyEntityDisplay(unnamedProjectId, () =>
    unnamedProjectId() ? 'INITIATIVE' : undefined
  );
  const label = createMemo(() => {
    if (!props.row.groupId) return props.row.label || t('tasksView.notSet');

    if (props.groupBy === 'status' || props.groupBy === 'priority') {
      return (
        systemOptionLabel(props.row.groupId) ??
        getPropertyOptionLabel(props.row.groupId) ??
        props.row.label
      );
    }

    if (props.groupBy === 'project') {
      return unnamedProjectId() ? project.name() : props.row.label;
    }

    if (props.groupBy === 'assignee') {
      if (isBotPrincipalId(props.row.groupId)) return agent.name();
      const assigneeId = tryMacroId(props.row.groupId);
      if (!assigneeId) return props.row.label;
      return (
        getDisplayName(assigneeId, { emailFallback: 'local-part' }) ||
        props.row.label
      );
    }

    return props.row.label;
  });
  const status = useTaskStatus(() =>
    props.groupBy === 'status' ? props.row.groupId : undefined
  );
  const statusTint = createMemo(() => statusGroupHeaderTint(status()));

  return (
    <div
      id={props.id}
      role="row"
      class={isWide() ? SOUP_ROW_CLASS.wide : SOUP_ROW_CLASS.narrow}
    >
      <div
        role="gridcell"
        aria-colspan={props.columnCount}
        class="task-list-pane-cell"
      >
        {/* Desktop shares the email card's composer chrome: soft shadow in
            light mode, glass rim in dark mode. */}
        <Layer depth={3}>
          <ComposerSurface
            as="div"
            data-highlighted={props.focused || undefined}
            class={cn(
              'group/header relative mr-1 my-0.5 w-[calc(100%-0.5rem)] rounded-xl text-ink-muted hover:bg-active',
              !isMobile() && 'ml-(--soup-row-gutter)',
              // Paint the touch border without shifting the shared row geometry.
              isTouchDevice() &&
                'rounded-lg border-edge-muted bg-surface after:pointer-events-none after:absolute after:inset-0 after:rounded-[inherit] after:border after:border-inherit',
              statusTint().class,
              props.focused && 'bg-active'
            )}
            style={statusTint().style}
          >
            <button
              type="button"
              tabIndex={-1}
              class={cn(
                'grid min-w-0 w-full items-center gap-x-2 whitespace-nowrap rounded-[inherit] py-2 text-left text-xs font-semibold tracking-tight touch:min-h-11',
                alignWithRows()
                  ? 'grid-cols-[var(--soup-row-indicator-width)_minmax(0,1fr)] pl-(--soup-row-padding-l) pr-3'
                  : 'grid-cols-[1rem_minmax(0,1fr)] px-2'
              )}
              aria-expanded={props.expanded}
              onMouseMove={props.onFocus}
              onClick={props.onToggle}
            >
              <Layer depth={3}>
                <span class="flex aspect-square w-full items-center justify-center rounded-xs group-hover/header:bg-ink/5">
                  <CaretRightIcon
                    class={cn(
                      'size-4 transition-transform',
                      props.expanded && 'rotate-90'
                    )}
                  />
                </span>
              </Layer>
              <div class="flex min-w-0 items-center gap-2">
                <span
                  class={cn(
                    'flex h-5 shrink-0 items-center justify-center',
                    isMobile() ? 'w-5' : 'w-6 touch:w-9'
                  )}
                >
                  <Switch>
                    <Match
                      when={
                        !props.row.groupId ||
                        isNoDateGroup(props.groupBy, props.row.groupId)
                      }
                    >
                      <PropertyEmptyIcon
                        propertyDefinitionId={
                          EMPTY_GROUP_PROPERTY_IDS[props.groupBy]
                        }
                        class={cn(
                          'size-3.5 text-ink-extra-muted',
                          props.groupBy === 'priority' && 'size-4'
                        )}
                      />
                    </Match>
                    <Match
                      when={
                        props.groupBy === 'status' ||
                        props.groupBy === 'priority'
                      }
                    >
                      <PropertyValueIcon
                        optionId={props.row.groupId}
                        status={status()}
                        class="min-h-4 min-w-4 shrink-0"
                      />
                    </Match>
                    <Match when={props.groupBy === 'assignee'}>
                      <AssigneeAvatar
                        id={props.row.groupId}
                        size="sm"
                        suppressClick
                        showTooltip={false}
                      />
                    </Match>
                    <Match when={props.groupBy === 'project'}>
                      <ProjectIcon class="size-3.5 shrink-0" />
                    </Match>
                  </Switch>
                </span>
                <EntityDisplayName
                  name={label()}
                  loading={!!unnamedProjectId() && project.isLoading()}
                />
                <Show when={props.row.count !== undefined}>
                  <span class="shrink-0 rounded-full bg-ink/10 px-1.5 py-px text-xs font-medium tabular-nums text-ink-extra-muted">
                    {props.row.count}
                  </span>
                </Show>
              </div>
            </button>
          </ComposerSurface>
        </Layer>
      </div>
    </div>
  );
}
