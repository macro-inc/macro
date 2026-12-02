import { usePending } from '@app/observability/flow';
import BlockedByIcon from '@icon/system/regular/task-blocked-by.svg';
import { cn } from '@ui/utils/classname';
import { createSignal, type ParentProps } from 'solid-js';
import { PropertyTooltip } from '../extractors/PropertyTooltip';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { createTaskDependencyModel } from '../queries/task-dependencies';
import { withApiValues } from '../utils/transforms';

/** Badge hovers reuse the property card; list rows start no reads before hover intent. */
export function TaskDependencyHoverCard(
  props: ParentProps<{ taskId: string; class?: string; disabled?: boolean }>
) {
  const [activated, setActivated] = createSignal(false);
  const [requested, setRequested] = createSignal(false);
  const model = createTaskDependencyModel(
    () => (activated() && !props.disabled ? props.taskId : ''),
    'blockers'
  );
  usePending('tasks.dependencies.hover', () => activated() && model.pending());
  const property = () => {
    const value = model
      .properties()
      .find(
        (item) => item.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON
      );
    return (
      value &&
      withApiValues(value, {
        valueType: 'ENTITY',
        refs: model
          .blockers()
          .map((member) => ({ entity_id: member.id, entity_type: 'TASK' })),
      })
    );
  };
  return (
    <span
      class={cn(
        'inline-flex size-full shrink-0 items-center overflow-visible',
        props.class
      )}
      onPointerLeave={() => {
        if (model.blockers().length === 0) setRequested(false);
      }}
      onFocusOut={() => {
        if (model.blockers().length === 0) setRequested(false);
      }}
    >
      <PropertyTooltip
        property={property()}
        triggerClass="size-full overflow-visible"
        icon={
          <BlockedByIcon
            class={
              model.state()?.isBlocked
                ? 'size-3.5 shrink-0 text-red'
                : 'size-3.5 shrink-0 text-ink-muted'
            }
          />
        }
        taskMembers={model.blockers()}
        open={!props.disabled && requested() && model.blockers().length > 0}
        onOpenChange={(open) => {
          if (open && !props.disabled) setActivated(true);
          setRequested(open);
        }}
        disabled={
          props.disabled ||
          !!model.error() ||
          (!!model.state() && model.blockers().length === 0)
        }
      >
        {props.children}
      </PropertyTooltip>
    </span>
  );
}
