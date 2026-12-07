import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import RetryIcon from '@icon/system/regular/arrow-clockwise.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import RemoveIcon from '@icon/system/regular/x.svg';
import { useEntityProperties } from '@property/hooks';
import {
  createRelatedTaskStates,
  createTaskDependencyQuery,
} from '@property/queries/task-dependencies';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { Button, RowActionFade, Spinner } from '@ui';
import { createEffect, createSignal, For, onCleanup, Show } from 'solid-js';
import { TaskReference } from '../component/TaskReference';
import { statusOf } from '../core/task-dependencies';
import { useOptionHeaderActionContext } from '../editors/selectors/option-header-action';
import { DropdownSelectableRow } from '../editors/selectors/PropertyOptionSelector';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** Status-menu membership uses aggregate proof without revealing hidden completion facts. */
export function TaskStatusBlockers(props: {
  taskId: string;
  canEdit: boolean;
}) {
  const flow = useFlow();
  const query = createTaskDependencyQuery(() => props.taskId);
  const state = () => (query.error ? undefined : query.data?.taskDependencies);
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
  const related = createRelatedTaskStates(
    () => props.taskId,
    query,
    () =>
      blockers()
        .filter((reference) =>
          state()?.visibleBlockerIds.includes(reference.entityId)
        )
        .map((reference) => reference.entityId)
  );
  const { properties } = useEntityProperties(props.taskId, 'TASK', false);
  const save = useBulkSaveEntityPropertiesMutation();
  const [removing, setRemoving] = createSignal(false);
  const [retrying, setRetrying] = createSignal(false);
  const failed = () => query.error || related.error() || retrying();
  const headerAction = useOptionHeaderActionContext();
  const selectRetry = () => fireAndForget(retry(), 'tasks.dependencies.retry');
  createEffect(() => {
    if (!failed()) return;
    const unregister = headerAction?.register({ select: selectRetry });
    if (unregister) onCleanup(unregister);
  });
  const retry = async () => {
    if (retrying()) return;
    const primaryFailed = !!query.error;
    const relatedFailed = !!related.error();
    const operation = startUiOperation('tasks.dependencies.retry', {
      attributes: {
        'task.id': props.taskId,
        'dependency.direction': 'blockers',
      },
    });
    setRetrying(true);
    try {
      if (primaryFailed) await operation.run(() => query.refetch());
      if (relatedFailed) await operation.run(() => related.refresh());
    } catch (error) {
      operation.finish('error');
      throw error;
    } finally {
      setRetrying(false);
      operation.afterPaint();
    }
  };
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
    <Show when={failed() || blockers().length > 0}>
      <section class="flex flex-col gap-1 border-b border-edge-muted p-1.5">
        <div class="px-2 py-1 text-xs text-ink-muted">
          {t('entityActions.taskBlockedBy')}
        </div>
        <Show when={failed()}>
          <DropdownSelectableRow
            isSelected={headerAction?.isSelected() ?? false}
            onMouseEnter={headerAction?.onMouseEnter}
            role="button"
            tabIndex={0}
            class="text-failure/80"
            rightContent={
              <span class="flex items-center gap-1">
                <Show when={retrying()} fallback={<RetryIcon class="size-4" />}>
                  <Spinner size="sm" decorative />
                </Show>
                {t('entityActions.taskDependencyRetry')}
              </span>
            }
            onClick={(event) => {
              event.stopPropagation();
              selectRetry();
            }}
            onKeyDown={(event) => {
              if (event.key !== 'Enter' && event.key !== ' ') return;
              event.preventDefault();
              event.stopPropagation();
              selectRetry();
            }}
          >
            <WarningIcon class="size-4" />
            <span role="alert">
              {t('entityActions.taskDependencyLoadFailed')}
            </span>
          </DropdownSelectableRow>
        </Show>
        <Show when={!failed()}>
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
                    blocked={
                      related.states().get(reference.entityId)?.isBlocked
                    }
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
        </Show>
      </section>
    </Show>
  );
}
