import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import RemoveIcon from '@icon/system/regular/x.svg';
import { useEntityProperties } from '@property/hooks';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import {
  createTaskDependencyQuery,
  createTaskDependencyStatesSource,
} from '@queries/properties/graphql/task-dependency-source';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { TaskReference } from '../component/TaskReference';
import { statusOf } from '../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** Status-menu membership uses aggregate proof without revealing hidden completion facts. */
export function TaskStatusBlockers(props: {
  taskId: string;
  canEdit: boolean;
}) {
  const flow = useFlow();
  const query = createTaskDependencyQuery(() => props.taskId);
  const state = () => query.data?.taskDependencies;
  const blockers = () => {
    if (!state()?.isBlocked) return [];
    const value = state()?.properties.find(
      (property) =>
        property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON
    )?.value;
    if (value?.__typename !== 'GraphqlEntityReferencePropertyValue') return [];
    return value.references.filter(
      (reference) =>
        !state()?.visibleBlockerIds.includes(reference.entityId) ||
        state()?.openBlockerIds.includes(reference.entityId)
    );
  };
  const related = createTaskDependencyStatesSource(() =>
    blockers()
      .filter((reference) =>
        state()?.visibleBlockerIds.includes(reference.entityId)
      )
      .map((reference) => reference.entityId)
  );
  const { properties } = useEntityProperties(props.taskId, 'TASK', false);
  const save = useBulkSaveEntityPropertiesMutation();
  const [removing, setRemoving] = createSignal(false);
  const remove = async (id: string) => {
    if (removing() || !props.canEdit) return;
    const property = properties().find(
      (item) => item.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON
    );
    if (property?.valueType !== 'ENTITY') return;
    const refs =
      property.value?.filter((reference) => reference.entity_id !== id) ?? [];
    setRemoving(true);
    try {
      await flow.task('tasks.dependencies.remove', async (span) => {
        span.setAttr('task.id', props.taskId);
        span.setAttr('dependency.id', id);
        await save.mutateAsync({
          properties: [
            {
              entityId: props.taskId,
              entityType: 'TASK',
              property,
              apiValues: {
                valueType: 'ENTITY',
                refs: refs.length ? refs : null,
              },
            },
          ],
        });
      });
    } catch {
      // The mutation owns rejection feedback and optimistic rollback.
    } finally {
      setRemoving(false);
    }
  };
  return (
    <Show when={blockers().length > 0}>
      <section class="flex flex-col gap-1 border-b border-edge-muted p-1.5">
        <div class="px-2 py-1 text-xs text-ink-muted">
          {t('entityActions.taskDependsOn')}
        </div>
        <For each={blockers()}>
          {(reference) => (
            <div class="flex items-center gap-1 rounded-md hover:bg-hover">
              <div class="min-w-0 flex-1">
                <TaskReference
                  id={reference.entityId}
                  visible={
                    !!state()?.visibleBlockerIds.includes(reference.entityId)
                  }
                  statusId={statusOf(
                    related.states().get(reference.entityId)?.properties ?? []
                  )}
                  blocked={related.states().get(reference.entityId)?.isBlocked}
                  size={16}
                  link
                />
              </div>
              <Show when={props.canEdit}>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  aria-label={t('entityActions.taskRemoveBlocker')}
                  tooltip={t('entityActions.taskRemoveBlocker')}
                  disabled={removing()}
                  onClick={(event) => {
                    event.stopPropagation();
                    fireAndForget(
                      remove(reference.entityId),
                      'tasks.dependencies.remove'
                    );
                  }}
                >
                  <RemoveIcon class="size-4" />
                </Button>
              </Show>
            </div>
          )}
        </For>
      </section>
    </Show>
  );
}
