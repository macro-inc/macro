import { t } from '@app/lib/i18n';
import BlockedMark from '@icon/system/fill/task-blocked-badge-fill.svg';
import StatusCanceled from '@icon/system/fill/task-canceled-fill.svg';
import StatusDone from '@icon/system/fill/task-completed-fill.svg';
import StatusDuplicate from '@icon/system/fill/task-duplicate-fill.svg';
import StatusBacklog from '@icon/system/regular/circle-dashed.svg';
import StatusCreated from '@icon/system/regular/task-created.svg';
import StatusInProgress from '@icon/system/regular/task-in-progress.svg';
import StatusInReview from '@icon/system/regular/task-in-review.svg';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import {
  isClosedStatus,
  systemTaskStatusId,
  type TaskStatus,
  taskStatusOwnColor,
} from '@property/utils/task-status';
import { cn } from '@ui/utils/classname';
import { type Component, type JSX, Match, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { EntityIconProps } from './EntityIcon';
import { ICON_SIZE_CLASSES } from './entity-icon-sizes';

const STATUS_ICONS: Record<
  string,
  {
    icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label: () => string;
    color: string;
  }
> = {
  [PROPERTY_OPTION_IDS.STATUS.BACKLOG]: {
    icon: StatusBacklog,
    label: () => t('entityActions.taskStatusBacklog'),
    color: 'text-task-status-not-started',
  },
  [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED]: {
    icon: StatusCreated,
    label: () => t('entityActions.taskStatusNotStarted'),
    color: 'text-task-status-not-started',
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]: {
    icon: StatusInProgress,
    label: () => t('entityActions.taskStatusInProgress'),
    color: 'text-task-status-in-progress',
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW]: {
    icon: StatusInReview,
    label: () => t('entityActions.taskStatusInReview'),
    color: 'text-task-status-in-review',
  },
  [PROPERTY_OPTION_IDS.STATUS.COMPLETED]: {
    icon: StatusDone,
    label: () => t('entityActions.taskStatusCompleted'),
    color: 'text-task-status-completed',
  },
  [PROPERTY_OPTION_IDS.STATUS.CANCELED]: {
    icon: StatusCanceled,
    label: () => t('entityActions.taskStatusCanceled'),
    color: 'text-task-status-canceled',
  },
  [PROPERTY_OPTION_IDS.STATUS.DUPLICATE]: {
    icon: StatusDuplicate,
    label: () => t('entityActions.taskStatusDuplicate'),
    color: 'text-task-status-canceled',
  },
};

/** The system option whose presentation a task's status uses. */
export function resolveTaskStatusId(status?: TaskStatus, completed?: boolean) {
  const systemId = systemTaskStatusId(status);
  if (systemId) return systemId;
  return completed
    ? PROPERTY_OPTION_IDS.STATUS.COMPLETED
    : PROPERTY_OPTION_IDS.STATUS.NOT_STARTED;
}

/**
 * A Status's color for a caller-owned footprint: the option's own color as a
 * style when it has one, else its system status's color class.
 */
export function resolveTaskStatusColor(
  status?: TaskStatus,
  completed?: boolean
): { class?: string; style?: JSX.CSSProperties } {
  const own = taskStatusOwnColor(status);
  if (own) return { style: { color: own } };
  return { class: STATUS_ICONS[resolveTaskStatusId(status, completed)].color };
}

/** Task identity reflects its live status, including lightweight preview seeds. */
export function TaskStatusIcon(
  props: Omit<EntityIconProps, 'targetType' | 'shared'> & {
    /** The task's Status option, or a system option id. */
    status?: TaskStatus;
    completed?: boolean;
    blocked?: boolean;
    /** The status slot size when rendering a badge. */
    badgeSize?: 'xs' | 'sm' | 'md';
    /** Hide the glyph from assistive technology when its caller supplies the label. */
    decorative?: boolean;
  }
) {
  const statusId = () => resolveTaskStatusId(props.status, props.completed);
  const status = () => STATUS_ICONS[statusId()];
  const showBadge = () => props.blocked && !isClosedStatus(statusId());
  const badge = () => {
    if (props.badgeSize === 'sm') return { mark: 7, box: 9 };
    if (props.badgeSize === 'xs') return { mark: 6, box: 8 };
    return { mark: 8, box: 11 };
  };

  const icon = () => (
    <span
      role="img"
      aria-label={
        showBadge()
          ? t('entityActions.taskBlockedStatusIconLabel', {
              status: status().label(),
              blocked: t('entityActions.taskBlocked'),
            })
          : t('entityActions.taskStatusIconLabel', { status: status().label() })
      }
      aria-hidden={props.decorative || undefined}
      class="relative flex size-full items-center justify-center overflow-visible"
    >
      <Dynamic
        component={status().icon}
        class="size-full"
        style={
          showBadge()
            ? {
                'mask-image': `radial-gradient(circle at calc(100% - ${badge().box / 2 - 2}px) calc(100% - ${badge().box / 2 - 2}px), transparent ${badge().box / 2}px, black ${badge().box / 2}px)`,
              }
            : undefined
        }
        stroke-width={props.weight === 'bold' ? '2.3' : '2'}
      />
      <Switch>
        <Match when={showBadge()}>
          <span
            class="absolute -right-0.5 -bottom-0.5 flex items-center justify-center"
            style={{ width: `${badge().box}px`, height: `${badge().box}px` }}
          >
            <BlockedMark
              aria-hidden="true"
              class="text-red"
              style={{
                width: `${badge().mark}px`,
                height: `${badge().mark}px`,
              }}
            />
          </span>
        </Match>
      </Switch>
    </span>
  );
  const color = () =>
    props.theme === 'monochrome'
      ? { class: 'text-current' }
      : resolveTaskStatusColor(props.status, props.completed);
  return (
    <span
      style={color().style}
      class={cn(
        ICON_SIZE_CLASSES[props.size ?? 'xs'],
        color().class,
        props.useBackground && 'bg-task/20 p-[20%]',
        props.class,
        showBadge() && 'overflow-visible'
      )}
    >
      {icon()}
    </span>
  );
}
