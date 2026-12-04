import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import PriorityUrgent from '@icon/system/fill/priority-urgent-fill.svg';
import PriorityHigh from '@icon/wide-priority-high.svg';
import PriorityLow from '@icon/wide-priority-low.svg';
import PriorityMedium from '@icon/wide-priority-medium.svg';
import type { StatusOptionMetadata } from '@service-properties/generated/schemas/statusOptionMetadata';
import { type Component, Match, Show, Switch } from 'solid-js';
import { twMerge } from 'tailwind-merge';
import { PROPERTY_OPTION_IDS } from '../../constants';

type PropertyValueIconProps = {
  optionId: string;
  class?: string;
  statusMetadata?: StatusOptionMetadata;
  label?: string;
  color?: string;
};

const knownPropertyIds = new Set<string>(
  Object.values(PROPERTY_OPTION_IDS).flatMap((group) => Object.values(group))
);
const taskStatusIds = new Set<string>(
  Object.values(PROPERTY_OPTION_IDS.STATUS)
);

/**
 * Render appropriate icons for property option values - based on common,
 * hard-coded property option ids.
 *
 * @example
 * ```tsx
 * <PropertyValueIcon
 *   optionId={PROPERTY_OPTION_IDS.PRIORITY.HIGH}
 * />
 * ```
 */
export const PropertyValueIcon: Component<PropertyValueIconProps> = (props) => {
  const status = () => props.statusMetadata;
  return (
    <Show when={knownPropertyIds.has(props.optionId) || status()}>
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
        <Match when={taskStatusIds.has(props.optionId) || status()}>
          <TaskStatusIcon
            decorative
            statusId={props.optionId}
            category={status()?.category}
            label={props.label}
            color={props.color}
            class={twMerge('size-3 shrink-0', props.class)}
          />
        </Match>
      </Switch>
    </Show>
  );
};
