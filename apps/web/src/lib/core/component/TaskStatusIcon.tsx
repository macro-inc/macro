import { t } from '@app/lib/i18n';
import BlockedMark from '@icon/system/fill/task-blocked-badge-fill.svg';
import StatusCanceled from '@icon/system/fill/task-canceled-fill.svg';
import StatusDone from '@icon/system/fill/task-completed-fill.svg';
import StatusDuplicate from '@icon/system/fill/task-duplicate-fill.svg';
import StatusBacklog from '@icon/system/regular/circle-dashed.svg';
import StatusUnknown from '@icon/system/regular/question.svg';
import StatusCreated from '@icon/system/regular/task-created.svg';
import StatusInProgress from '@icon/system/regular/task-in-progress.svg';
import StatusInReview from '@icon/system/regular/task-in-review.svg';
import { BUILTIN_TASK_STATUS_IDS } from '@property/task-statuses.generated';
import {
  builtinStatusCategory,
  isClosedCategory,
} from '@property/utils/task-status';
import type { StatusCategory } from '@service-properties/generated/schemas/statusCategory';
import { cn } from '@ui/utils/classname';
import { type Component, type JSX, Match, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { EntityIconProps } from './EntityIcon';
import { ICON_SIZE_CLASSES } from './entity-icon-sizes';

const STATUS_ICONS: Record<
  StatusCategory,
  {
    icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label: () => string;
    color: string;
  }
> = {
  backlog: {
    icon: StatusBacklog,
    label: () => 'Backlog',
    color: 'text-ink-muted',
  },
  unstarted: {
    icon: StatusCreated,
    label: () => t('entityActions.taskStatusNotStarted'),
    color: 'text-task-status-not-started',
  },
  started: {
    icon: StatusInProgress,
    label: () => t('entityActions.taskStatusInProgress'),
    color: 'text-task-status-in-progress',
  },
  completed: {
    icon: StatusDone,
    label: () => t('entityActions.taskStatusCompleted'),
    color: 'text-task-status-completed',
  },
  canceled: {
    icon: StatusCanceled,
    label: () => t('entityActions.taskStatusCanceled'),
    color: 'text-task-status-canceled',
  },
};

// Identity changes presentation only; category metadata keeps workflow semantics.
const STATUS_PRESENTATION_OVERRIDES = new Map<
  string,
  (typeof STATUS_ICONS)[StatusCategory]
>([
  [
    BUILTIN_TASK_STATUS_IDS.IN_REVIEW,
    {
      icon: StatusInReview,
      label: () => t('entityActions.taskStatusInReview'),
      color: 'text-task-status-in-review',
    },
  ],
  [
    BUILTIN_TASK_STATUS_IDS.DUPLICATE,
    {
      icon: StatusDuplicate,
      label: () => 'Duplicate',
      color: 'text-task-status-duplicate',
    },
  ],
]);

function statusPresentation(statusId?: string, category?: StatusCategory) {
  const override = statusId && STATUS_PRESENTATION_OVERRIDES.get(statusId);
  return override || (category ? STATUS_ICONS[category] : undefined);
}

const UNAVAILABLE_STATUS = {
  icon: StatusUnknown,
  label: () => 'Unavailable status',
  color: 'text-ink-extra-muted',
};

/** Only the generated builtin catalog provides a category for an ID. */
export function resolveTaskStatusId(statusId?: string, completed?: boolean) {
  return (
    statusId ??
    (completed
      ? BUILTIN_TASK_STATUS_IDS.COMPLETED
      : BUILTIN_TASK_STATUS_IDS.NOT_STARTED)
  );
}

/** The resolved color also belongs on a caller-owned icon footprint. */
export function resolveTaskStatusColor(statusId?: string, completed?: boolean) {
  const status = statusPresentation(statusId, builtinStatusCategory(statusId));
  return status
    ? status.color
    : statusId
      ? UNAVAILABLE_STATUS.color
      : STATUS_ICONS[completed ? 'completed' : 'unstarted'].color;
}

/** Task identity reflects its live status, including lightweight preview seeds. */
export function TaskStatusIcon(
  props: Omit<EntityIconProps, 'targetType' | 'shared'> & {
    statusId?: string;
    category?: StatusCategory;
    label?: string;
    hidden?: boolean;
    color?: string;
    completed?: boolean;
    blocked?: boolean;
    /** The status slot size when rendering a badge. */
    badgeSize?: 'xs' | 'sm' | 'md';
    /** Hide the glyph from assistive technology when its caller supplies the label. */
    decorative?: boolean;
  }
) {
  const status = () => {
    const presentation = statusPresentation(
      props.statusId,
      props.category ?? builtinStatusCategory(props.statusId)
    );
    if (presentation) return presentation;
    if (props.statusId) return UNAVAILABLE_STATUS;
    return STATUS_ICONS[props.completed ? 'completed' : 'unstarted'];
  };
  const showBadge = () =>
    props.blocked &&
    !isClosedCategory(
      props.category ??
        builtinStatusCategory(props.statusId) ??
        (props.statusId
          ? undefined
          : props.completed
            ? 'completed'
            : 'unstarted')
    );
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
              status: props.label ?? status().label(),
              blocked: t('entityActions.taskBlocked'),
            })
          : `Task: ${props.label ?? status().label()}${props.hidden ? ' (Hidden)' : ''}`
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
  return (
    <span
      class={cn(
        ICON_SIZE_CLASSES[props.size ?? 'xs'],
        props.theme === 'monochrome' ? 'text-current' : status().color,
        props.useBackground && 'bg-task/20 p-[20%]',
        props.class,
        showBadge() && 'overflow-visible'
      )}
      style={{ color: props.theme === 'monochrome' ? undefined : props.color }}
    >
      {icon()}
    </span>
  );
}
