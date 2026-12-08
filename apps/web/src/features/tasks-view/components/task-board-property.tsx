import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import ProjectIcon from '@icon/system/regular/cube.svg';
import { Property } from '@property';
import { AssigneeAvatar } from '@property/agent-assignee/AgentPortrait';
import { EntityFilterActions } from '@property/component/EntityFilterActions';
import { PropertyValueIcon } from '@property/component/propertyValue/PropertyValueIcon';
import type { PropertySaveFn } from '@property/core/context';
import { PropertyEmptyIcon } from '@property/extractors/PropertyEmpty';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property as PropertyValue } from '@property/types';
import {
  builtinStatusCategory,
  isClosedCategory,
} from '@property/utils/task-status';
import {
  getEntityValues,
  getSelectValues,
  hasValue,
} from '@property/utils/typeGuards';
import { TaskDependencyHoverCard } from '@property/views/task-dependency-hover-card';
import { Match, Show, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';

export function TaskBoardColumnIcon(props: {
  propertyDefinitionId: string;
  id: string;
}) {
  const hasOptionIcon = () => {
    if (!props.id) {
      return false;
    }

    return (
      props.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS ||
      props.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PRIORITY
    );
  };

  return (
    <Switch
      fallback={
        <PropertyEmptyIcon
          propertyDefinitionId={props.propertyDefinitionId}
          class="size-4 text-ink-muted"
        />
      }
    >
      <Match when={hasOptionIcon()}>
        <PropertyValueIcon optionId={props.id} class="min-h-4 min-w-4" />
      </Match>
      <Match
        when={
          props.id &&
          props.id !== 'no_due_date' &&
          props.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
        }
      >
        <CalendarIcon class="size-4 text-ink-muted" />
      </Match>
      <Match
        when={
          props.id && props.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT
        }
      >
        <ProjectIcon class="size-4 text-ink-muted" />
      </Match>
      <Match
        when={
          props.id &&
          props.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES
        }
      >
        <AssigneeAvatar
          id={props.id}
          size="sm"
          class="size-4"
          suppressClick
          showTooltip={false}
        />
      </Match>
    </Switch>
  );
}

/** The same property editor primitives as task lists, without a block or row context. */
export function TaskBoardProperty(props: {
  property: PropertyValue;
  taskId: string;
  canEdit: boolean;
  blocked?: boolean;
  iconOnly?: boolean;
  onSave: PropertySaveFn;
  dueDateUrgency?: 'danger' | 'warning';
  onFilterByEntity?: (entityId: string) => void;
  /** Text shown with the date icon in place of the value, such as a range. */
  valueText?: string;
  /** The editor the card field opens instead of the property's own. */
  editor?: typeof Property.PopoverEditor;
}) {
  return (
    <Property.Root
      property={props.property}
      canEdit={props.canEdit}
      onSave={props.onSave}
    >
      {(shown) => {
        const isAssignee = () =>
          shown().propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES;
        const isProject = () =>
          shown().propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT;
        const isDate = () => shown().valueType === 'DATE';
        const hasSelectIcon = () => getSelectValues(shown()).length > 0;
        const showProjectIcon = () =>
          props.iconOnly || getEntityValues(shown()).length !== 1;
        const statusOption = () =>
          shown().options?.find(
            (option) => option.id === getSelectValues(shown())[0]
          );
        const statusCategory = () =>
          statusOption()?.status?.category ??
          builtinStatusCategory(getSelectValues(shown())[0]);

        return (
          <>
            <Property.Tooltip
              property={shown()}
              actions={
                <Show when={props.onFilterByEntity}>
                  {(onFilter) => (
                    <EntityFilterActions
                      property={shown()}
                      onFilter={onFilter()}
                    />
                  )}
                </Show>
              }
            >
              <Property.Pill
                variant="ghost"
                aria-label={shown().displayName}
                class={
                  props.iconOnly
                    ? 'min-h-6 min-w-6 justify-center p-0.5'
                    : 'max-w-40 gap-1 px-1.5'
                }
              >
                <Switch
                  fallback={
                    <PropertyEmptyIcon
                      propertyDefinitionId={shown().propertyDefinitionId}
                      class="size-3.5 text-ink-extra-muted"
                    />
                  }
                >
                  <Match when={isAssignee() && hasValue(shown())}>
                    <Property.UserStack
                      property={shown()}
                      maxUsers={props.iconOnly ? 1 : 2}
                      avatarClass="size-4"
                    />
                  </Match>
                  <Match when={isProject() && hasValue(shown())}>
                    <Show when={showProjectIcon()}>
                      <ProjectIcon class="size-3.5 shrink-0" />
                    </Show>
                  </Match>
                  <Match
                    when={isDate() && (hasValue(shown()) || props.valueText)}
                  >
                    <CalendarIcon
                      class="size-3.5 shrink-0"
                      classList={{
                        'text-failure': props.dueDateUrgency === 'danger',
                        'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]':
                          props.dueDateUrgency === 'warning',
                      }}
                    />
                  </Match>
                  <Match
                    when={
                      shown().propertyDefinitionId ===
                        SYSTEM_PROPERTY_IDS.STATUS && hasSelectIcon()
                    }
                  >
                    <TaskDependencyHoverCard
                      taskId={props.taskId}
                      disabled={
                        !props.blocked || isClosedCategory(statusCategory())
                      }
                      class="size-3 shrink-0"
                    >
                      <TaskStatusIcon
                        statusId={getSelectValues(shown())[0]}
                        category={statusCategory()}
                        color={statusOption()?.color ?? undefined}
                        blocked={props.blocked}
                        size="fill"
                        badgeSize="sm"
                        decorative
                      />
                    </TaskDependencyHoverCard>
                  </Match>
                  <Match when={hasSelectIcon()}>
                    <Property.Icon
                      property={shown()}
                      class="min-h-3.5 min-w-3.5 shrink-0"
                    />
                  </Match>
                </Switch>
                <Show when={!props.iconOnly}>
                  <Show
                    when={props.valueText}
                    fallback={
                      <Property.Text
                        property={shown()}
                        resolveSingleEntity={isProject()}
                        class={`min-w-0 truncate ${isDate() && props.dueDateUrgency === 'danger' ? 'text-failure' : ''} ${isDate() && props.dueDateUrgency === 'warning' ? 'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]' : ''}`}
                        fallback={<span>{shown().displayName}</span>}
                      />
                    }
                  >
                    {(text) => (
                      <span
                        class={`min-w-0 truncate ${props.dueDateUrgency === 'danger' ? 'text-failure' : ''} ${props.dueDateUrgency === 'warning' ? 'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]' : ''}`}
                      >
                        {text()}
                      </span>
                    )}
                  </Show>
                </Show>
              </Property.Pill>
            </Property.Tooltip>
            <Dynamic
              component={props.editor ?? Property.PopoverEditor}
              entitySelfFilter={{ entityType: 'TASK', blockId: props.taskId }}
              taskId={props.taskId}
            />
          </>
        );
      }}
    </Property.Root>
  );
}
