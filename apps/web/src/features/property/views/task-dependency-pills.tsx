import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import BlockedByIcon from '@icon/system/regular/task-blocked-by.svg';
import BlockingIcon from '@icon/system/regular/task-blocking.svg';
import { cn } from '@ui/utils/classname';
import { type Accessor, For, Match, Show, Suspense, Switch } from 'solid-js';
import { TaskReference } from '../component/TaskReference';
import {
  blockerMembers,
  type DependencyMember,
  dependencyExcludedIds,
} from '../core/task-dependencies';
import { PropertyTooltip } from '../extractors/PropertyTooltip';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { Property } from '../property';
import { createTaskDependencyModel } from '../queries/task-dependencies';
import type { PropertyApiValues, Property as PropertyValue } from '../types';
import { withApiValues } from '../utils/transforms';
import { TaskDependencyErrorPill } from './task-dependency-error-pill';
import { TaskDependencyEditorView } from './task-property-editor-view';

export {
  blockerMembers,
  isOpenStatus,
  openDependentMembers,
  statusOf,
} from '../core/task-dependencies';

type DependencyPillProps = {
  taskId: string;
  property: PropertyValue;
  properties: Accessor<PropertyValue[]>;
  members: readonly DependencyMember[];
  model: ReturnType<typeof createTaskDependencyModel>;
  direction: 'blockers' | 'dependents';
  canEdit: boolean;
  onSave: (
    property: PropertyValue,
    value: PropertyApiValues
  ) => Promise<unknown>;
};

function DependencyPill(props: DependencyPillProps) {
  const flow = useFlow();
  const label = () =>
    t(
      props.direction === 'blockers'
        ? 'entityActions.taskBlockedBy'
        : 'entityActions.taskBlocking'
    );
  const active = () =>
    props.direction === 'blockers' && props.model.state()?.isBlocked;
  const glyph = (className = 'size-3 shrink-0 touch:size-4') => (
    <Switch>
      <Match when={props.direction === 'blockers'}>
        <BlockedByIcon
          class={cn(className, active() ? 'text-red' : 'text-ink-muted')}
        />
      </Match>
      <Match when={true}>
        <BlockingIcon class={cn(className, 'text-ink-muted')} />
      </Match>
    </Switch>
  );
  return (
    <Property.Root
      property={props.property}
      class="min-w-0 max-w-[min(16rem,100%)]"
      canEdit={props.canEdit}
      onSave={async (property, value) => {
        await flow.task('tasks.dependencies.pick', async (span) => {
          span.setAttr('task.id', props.taskId);
          await props.onSave(property, value);
        });
      }}
    >
      <PropertyTooltip
        property={withApiValues(props.property, {
          valueType: 'ENTITY',
          refs: props.members.map((member) => ({
            entity_id: member.id,
            entity_type: 'TASK',
          })),
        })}
        icon={glyph('size-3.5 shrink-0')}
        taskMembers={props.members}
        disabled={props.members.length === 0}
      >
        <Property.Pill
          variant="secondary"
          size="xs"
          aria-label={label()}
          class="min-w-0 max-w-full gap-1.5 touch:min-h-9"
        >
          {glyph()}
          <Switch>
            <Match when={props.members.length === 0}>
              {t('entityActions.taskAddDependency')}
            </Match>
            <Match when={props.members.length === 1}>
              <TaskReference
                {...props.members[0]}
                size={isTouchDevice() ? 16 : 12}
                iconOnly={!props.members[0].visible}
              />
              <Show when={!props.members[0].visible}>
                {t('entityActions.taskDependencyCount', { count: 1 })}
              </Show>
            </Match>
            <Match when={props.members.length <= 3}>
              <span class="inline-grid grid-flow-col auto-cols-[8px] items-center pe-1 touch:auto-cols-[12px]">
                <For each={props.members}>
                  {(member) => (
                    <TaskReference
                      {...member}
                      size={isTouchDevice() ? 16 : 12}
                      iconOnly
                    />
                  )}
                </For>
              </span>
              {t('entityActions.taskDependencyCount', {
                count: props.members.length,
              })}
            </Match>
            <Match when={true}>
              {t('entityActions.taskDependencyCount', {
                count: props.members.length,
              })}
            </Match>
          </Switch>
          <Property.Caret />
        </Property.Pill>
      </PropertyTooltip>
      <TaskDependencyEditorView
        taskId={props.taskId}
        excludedIds={() =>
          dependencyExcludedIds(
            props.model.state() ? props.model.properties() : undefined,
            props.properties(),
            props.taskId,
            props.direction
          )
        }
      />
    </Property.Root>
  );
}

/** Title and panel hosts share canonical facts; pins never control relationship visibility. */
export function TaskDependencyPills(props: {
  taskId: string;
  properties: Accessor<PropertyValue[]>;
  canEdit: boolean;
  onSave: (
    property: PropertyValue,
    value: PropertyApiValues
  ) => Promise<unknown>;
  direction?: 'blockers' | 'dependents';
  showEmpty?: boolean;
  showDoneBlockers?: boolean;
}) {
  // Not a view phase: the pills fill in from the task's properties read
  // without holding the view open.
  const model = createTaskDependencyModel(() => props.taskId, props.direction);
  const blockers = () =>
    blockerMembers(
      model.blockers(),
      !!model.state()?.isBlocked,
      !!props.showDoneBlockers
    );
  const property = (id: string) =>
    props.properties().find((item) => item.propertyDefinitionId === id);
  return (
    <Suspense fallback={null}>
      <Show
        when={
          props.direction !== 'dependents' &&
          (model.error() || blockers().length > 0 || props.showEmpty)
        }
      >
        <Show
          when={!model.error()}
          fallback={
            <TaskDependencyErrorPill
              direction="blockers"
              taskId={props.taskId}
              retrying={model.retrying()}
              refresh={model.refresh}
              announce
            />
          }
        >
          <Show when={property(SYSTEM_PROPERTY_IDS.DEPENDS_ON)}>
            {(value) => (
              <DependencyPill
                taskId={props.taskId}
                property={value()}
                properties={props.properties}
                model={model}
                direction="blockers"
                members={blockers()}
                canEdit={props.canEdit}
                onSave={props.onSave}
              />
            )}
          </Show>
        </Show>
      </Show>
      <Show
        when={
          props.direction !== 'blockers' &&
          (model.error() || model.blocking().length > 0 || props.showEmpty)
        }
      >
        <Show
          when={!model.error()}
          fallback={
            <TaskDependencyErrorPill
              direction="dependents"
              taskId={props.taskId}
              retrying={model.retrying()}
              refresh={model.refresh}
              announce={props.direction === 'dependents'}
            />
          }
        >
          <Show when={property(SYSTEM_PROPERTY_IDS.BLOCKING)}>
            {(value) => (
              <DependencyPill
                taskId={props.taskId}
                property={value()}
                properties={props.properties}
                model={model}
                direction="dependents"
                members={model.blocking()}
                canEdit={props.canEdit}
                onSave={props.onSave}
              />
            )}
          </Show>
        </Show>
      </Show>
    </Suspense>
  );
}
