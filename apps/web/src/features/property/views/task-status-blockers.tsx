import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import RemoveIcon from '@icon/system/regular/x.svg';
import { useEntityProperties } from '@property/hooks';
import {
  createTaskDependencyQuery,
  createTaskDependencyStatesSource,
} from '@property/queries/task-dependencies';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { Button, RowActionFade } from '@ui';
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
          {t('entityActions.taskBlockedBy')}
        </div>
        <For each={blockers()}>
          {(reference) => (
            <div class="group/blocker relative flex items-center rounded-md bg-(--blocker-row-overlay) [--blocker-row-overlay:transparent] hover:[--blocker-row-overlay:var(--color-hover)] focus-within:[--blocker-row-overlay:var(--color-hover)] active:[--blocker-row-overlay:var(--color-active)]">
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
                  appearance="bare"
                />
              </div>
              <Show when={props.canEdit}>
                <span class="pointer-events-none absolute inset-y-0 right-0 z-10 isolate flex items-center rounded-r-md pl-6 opacity-0 transition-opacity duration-120 ease-out group-hover/blocker:opacity-100 group-focus-within/blocker:opacity-100 touch:opacity-100 motion-reduce:transition-none">
                  <RowActionFade
                    surface="var(--color-menu)"
                    overlay="var(--blocker-row-overlay)"
                    class="rounded-r-md"
                  />
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={t('entityActions.taskRemoveBlocker')}
                    tooltip={t('entityActions.taskRemoveBlocker')}
                    disabled={removing()}
                    class="pointer-events-auto"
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
                </span>
              </Show>
            </div>
          )}
        </For>
      </section>
    </Show>
  );
}
