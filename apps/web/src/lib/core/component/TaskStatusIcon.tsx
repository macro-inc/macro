import StatusCanceled from '@icon/system/fill/task-canceled-fill.svg';
import StatusDone from '@icon/system/fill/task-completed-fill.svg';
import StatusDuplicate from '@icon/system/fill/task-duplicate-fill.svg';
import StatusBacklog from '@icon/system/regular/circle-dashed.svg';
import StatusUnknown from '@icon/system/regular/question.svg';
import StatusCreated from '@icon/system/regular/task-created.svg';
import StatusInProgress from '@icon/system/regular/task-in-progress.svg';
import StatusInReview from '@icon/system/regular/task-in-review.svg';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import { builtinStatusCategory } from '@property/utils/task-status';
import type { StatusCategory } from '@service-properties/generated/schemas/statusCategory';
import { cn } from '@ui/utils/classname';
import type { Component, JSX } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { EntityIconProps } from './EntityIcon';
import { ICON_SIZE_CLASSES } from './entity-icon-sizes';

const STATUS_ICONS: Record<
  StatusCategory,
  {
    icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label: string;
    color: string;
  }
> = {
  backlog: {
    icon: StatusBacklog,
    label: 'Backlog',
    color: 'text-ink-muted',
  },
  unstarted: {
    icon: StatusCreated,
    label: 'Not started',
    color: 'text-task-status-not-started',
  },
  started: {
    icon: StatusInProgress,
    label: 'In progress',
    color: 'text-task-status-in-progress',
  },
  in_review: {
    icon: StatusInReview,
    label: 'In review',
    color: 'text-task-status-in-review',
  },
  completed: {
    icon: StatusDone,
    label: 'Completed',
    color: 'text-task-status-completed',
  },
  canceled: {
    icon: StatusCanceled,
    label: 'Canceled',
    color: 'text-task-status-canceled',
  },
};

// Identity changes presentation only; Duplicate retains its canceled semantics.
const STATUS_PRESENTATION_OVERRIDES = new Map<
  string,
  (typeof STATUS_ICONS)[StatusCategory]
>([
  [
    PROPERTY_OPTION_IDS.STATUS.DUPLICATE,
    {
      icon: StatusDuplicate,
      label: 'Duplicate',
      color: 'text-task-status-duplicate',
    },
  ],
]);

const UNAVAILABLE_STATUS = {
  icon: StatusUnknown,
  label: 'Unavailable status',
  color: 'text-ink-extra-muted',
};

/** Task identity reflects its live status, including lightweight preview seeds. */
export function TaskStatusIcon(
  props: Omit<EntityIconProps, 'targetType' | 'shared'> & {
    statusId?: string;
    category?: StatusCategory;
    label?: string;
    hidden?: boolean;
    color?: string;
    completed?: boolean;
    /** Hide the glyph from assistive technology when its caller supplies the label. */
    decorative?: boolean;
  }
) {
  const status = () => {
    const override =
      props.statusId && STATUS_PRESENTATION_OVERRIDES.get(props.statusId);
    if (override) return override;
    const category = props.category ?? builtinStatusCategory(props.statusId);
    if (category) return STATUS_ICONS[category];
    if (props.statusId) return UNAVAILABLE_STATUS;
    return STATUS_ICONS[props.completed ? 'completed' : 'unstarted'];
  };

  return (
    <span
      role="img"
      aria-label={`Task: ${props.label ?? status().label}${props.hidden ? ' (Hidden)' : ''}`}
      aria-hidden={props.decorative || undefined}
      class={cn(
        ICON_SIZE_CLASSES[props.size ?? 'xs'],
        props.theme === 'monochrome' ? 'text-current' : status().color,
        props.useBackground && 'bg-task/20 p-[20%]',
        props.class
      )}
      style={{ color: props.theme === 'monochrome' ? undefined : props.color }}
    >
      <Dynamic
        component={status().icon}
        class="size-full"
        stroke-width={props.weight === 'bold' ? '2.3' : '2'}
      />
    </span>
  );
}
