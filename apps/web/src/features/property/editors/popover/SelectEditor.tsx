import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { usePropertyEditor } from '@property/hooks/usePropertyEditor';
import { createTaskDependencyQuery } from '@property/queries/task-dependencies';
import {
  selectablePropertyOptions,
  withoutCopiedStatuses,
} from '@property/utils/select-options';
import { isCompletedStatus } from '@property/utils/task-status';
import {
  useAddPropertyOptionMutation,
  usePropertyOptionsQuery,
} from '@queries/properties/options';
import { usablePropertyOptions } from '@queries/properties/options-data';
import { onMount, Show } from 'solid-js';
import { SYSTEM_PROPERTY_IDS } from '../../constants';
import { useProperty } from '../../core/context';
import { PropertyEmptyIcon } from '../../extractors/PropertyEmpty';
import type { PropertyApiValues, SelectProperty } from '../../types';
import { formatOptionValue, isSelectProperty } from '../../utils';
import { propertyNameInSentence } from '../../utils/system-labels';
import { TaskStatusBlockers } from '../../views/task-status-blockers';
import {
  PropertyOptionRowsSkeleton,
  PropertyOptionSelector,
} from '../selectors/PropertyOptionSelector';
import { EditorPopover } from './EditorPopover';

/**
 * Popover dropdown for SELECT_STRING / SELECT_NUMBER. Loads options via
 * usePropertyOptionsQuery, tracks local selection, saves accumulated state
 * on close (matches existing modal UX — single-select closes-on-pick,
 * multi-select stays open until Done/click-out/ESC).
 */
export function SelectEditor(props: { taskId?: string }) {
  const ctx = useProperty();
  return (
    <Show when={ctx.editorOpen() && isSelectProperty(ctx.property())}>
      <SelectEditorBody taskId={props.taskId} />
    </Show>
  );
}

function SelectEditorBody(props: { taskId?: string }) {
  const ctx = useProperty();
  const property = ctx.property() as SelectProperty;
  const flow = useFlow();
  const isTaskStatus = () =>
    !!props.taskId &&
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS;
  const facts = isTaskStatus() ? useTaskStatusFacts(props.taskId!) : undefined;
  const completionDisabled = () => facts?.preventCompletion() ?? false;

  const optionsQuery = usePropertyOptionsQuery(
    () => property.propertyDefinitionId
  );
  const addOptionMutation = useAddPropertyOptionMutation({});

  const options = () => {
    const listed = selectablePropertyOptions(
      property,
      usablePropertyOptions(optionsQuery, property.options)
    );
    return property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
      ? withoutCopiedStatuses(
          listed,
          Array.isArray(property.value) ? property.value.map(String) : []
        )
      : listed;
  };

  const isLoading = () => optionsQuery.isLoading || addOptionMutation.isPending;

  const editor = usePropertyEditor(
    property,
    options,
    addOptionMutation.mutateAsync
  );

  onMount(() => {
    editor.initializeSelectedOptions();
  });

  const closeAndSave = async () => {
    // Snapshot the selection before closing unmounts this editor. Dismissal
    // must not wait for the network or close a newer editor after a slow save.
    const hasChanges = editor.hasChanges();
    const arr = Array.from(editor.selectedOptions());
    ctx.closeEditor();
    if (!hasChanges) return;

    const apiValues: PropertyApiValues = {
      valueType: property.valueType,
      values: arr.length > 0 ? arr : null,
    };
    try {
      if (isTaskStatus()) {
        await flow.task('tasks.status.pick', async (span) => {
          span.setAttr('task.id', props.taskId!);
          await ctx.onSave?.(property, apiValues);
        });
      } else {
        await ctx.onSave?.(property, apiValues);
      }
    } catch {
      // mutation onError owns toast
    }
  };

  const canAddOption = (query: string) => {
    if (property.isSystemProperty) return false;
    if (property.valueType === 'SELECT_STRING') return true;
    if (property.valueType === 'SELECT_NUMBER') {
      const n = parseFloat(query);
      return !Number.isNaN(n) && Number.isFinite(n);
    }
    return false;
  };

  return (
    <EditorPopover onClose={closeAndSave}>
      <Show when={!isLoading()} fallback={<PropertyOptionRowsSkeleton />}>
        <PropertyOptionSelector
          config={{
            isMultiSelect: property.isMultiSelect,
            placeholder: property.isMultiSelect
              ? t('taskProperties.addValuePlaceholder', {
                  property: propertyNameInSentence(property),
                })
              : t('taskProperties.changeValuePlaceholder', {
                  property: propertyNameInSentence(property),
                }),
            inputType:
              property.valueType === 'SELECT_NUMBER' ? 'number' : 'text',
            canAddOption: property.isSystemProperty ? undefined : canAddOption,
          }}
          header={
            isTaskStatus() && props.taskId ? (
              <TaskStatusBlockers
                taskId={props.taskId}
                canEdit={ctx.canEdit()}
              />
            ) : undefined
          }
          options={options().map((opt) => ({
            id: opt.id,
            label: formatOptionValue(opt),
            status:
              property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
                ? opt
                : undefined,
            disabled: isCompletedStatus(opt) && completionDisabled(),
            disabledReason:
              isCompletedStatus(opt) && completionDisabled()
                ? t('entityActions.taskBlockedCompletion')
                : undefined,
          }))}
          optionIconClass={
            property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS ||
            property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PRIORITY
              ? 'size-4'
              : undefined
          }
          isLoading={false}
          error={null}
          selectedOptions={editor.selectedOptions}
          onToggleOption={(id) => {
            const option = options().find((candidate) => candidate.id === id);
            if (isCompletedStatus(option ?? id) && completionDisabled()) return;
            editor.toggleOption(id);
          }}
          onAddOption={property.isSystemProperty ? undefined : editor.addOption}
          clearOption={
            !property.isMultiSelect && !property.isRequired
              ? {
                  label: t('taskProperties.noNamedValue', {
                    property: propertyNameInSentence(property),
                  }),
                  icon: (
                    <PropertyEmptyIcon
                      propertyDefinitionId={property.propertyDefinitionId}
                      class="size-4 text-ink-extra-muted"
                    />
                  ),
                  onClear: editor.clearOptions,
                }
              : undefined
          }
          onClose={closeAndSave}
        />
      </Show>
    </EditorPopover>
  );
}

function useTaskStatusFacts(taskId: string) {
  const dependency = createTaskDependencyQuery(() => taskId);
  return {
    // Unknown policy remains subject to authoritative server admission.
    preventCompletion: () =>
      dependency.data?.taskDependencies?.isBlocked === true &&
      dependency.data.taskDependencies.completionPolicyEnabled === true,
  };
}
