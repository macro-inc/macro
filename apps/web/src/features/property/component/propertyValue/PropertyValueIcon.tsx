import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import PriorityUrgent from '@icon/system/fill/priority-urgent-fill.svg';
import PriorityHigh from '@icon/wide-priority-high.svg';
import PriorityLow from '@icon/wide-priority-low.svg';
import PriorityMedium from '@icon/wide-priority-medium.svg';
import {
  isKnownTaskStatus,
  type TaskStatus,
} from '@property/utils/task-status';
import { type Component, Match, Switch } from 'solid-js';
import { twMerge } from 'tailwind-merge';
import { PROPERTY_OPTION_IDS } from '../../constants';

type PropertyValueIconProps = {
  optionId: string;
  /**
   * The Status option as the caller resolved it (`useTaskStatus`), so a
   * catalog's own status shows its category. Without it only system ids do.
   */
  status?: TaskStatus;
  class?: string;
};

/** Fixed ids of other properties' options, which are never a Status. */
const otherPropertyOptionIds = new Set<string>(
  Object.values(PROPERTY_OPTION_IDS.PRIORITY)
);

/**
 * Render appropriate icons for property option values: fixed Priority ids,
 * and Status options, including a catalog's own, by their category.
 *
 * @example
 * ```tsx
 * <PropertyValueIcon
 *   optionId={PROPERTY_OPTION_IDS.PRIORITY.HIGH}
 * />
 * ```
 */
export const PropertyValueIcon: Component<PropertyValueIconProps> = (props) => {
  const status = () => props.status ?? props.optionId;
  const isTaskStatus = () =>
    !otherPropertyOptionIds.has(props.optionId) && isKnownTaskStatus(status());
  return (
    <Switch>
      {/* Priority */}
      <Match when={props.optionId === PROPERTY_OPTION_IDS.PRIORITY.LOW}>
        <PriorityLow
          class={twMerge('size-3', props.class, 'text-ink-extra-muted')}
        />
      </Match>
      <Match when={props.optionId === PROPERTY_OPTION_IDS.PRIORITY.MEDIUM}>
        <PriorityMedium
          class={twMerge('size-3', props.class, 'text-ink-extra-muted')}
        />
      </Match>
      <Match when={props.optionId === PROPERTY_OPTION_IDS.PRIORITY.HIGH}>
        <PriorityHigh
          class={twMerge('size-3', props.class, 'text-ink-extra-muted')}
        />
      </Match>
      <Match when={props.optionId === PROPERTY_OPTION_IDS.PRIORITY.URGENT}>
        <PriorityUrgent
          class={twMerge(
            'size-3 shrink-0',
            props.class,
            'text-priority-urgent'
          )}
        />
      </Match>

      {/* Status */}
      <Match when={isTaskStatus()}>
        <TaskStatusIcon
          decorative
          status={status()}
          class={twMerge('size-3 shrink-0', props.class)}
        />
      </Match>
    </Switch>
  );
};
