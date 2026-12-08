import { useCrmRecordRows } from '@app/features/crm/crm-record-properties';
import { t } from '@app/lib/i18n';
import { ProgressChip } from '@core/component/LexicalMarkdown/component/status/Progress';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  buildStartDateDefaultProperty,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import { AddPropertyButton } from '@property/component/AddPropertyButton';
import { Modals } from '@property/component/modal';
import {
  getDefaultPinnedProperties,
  SYSTEM_PROPERTY_IDS,
} from '@property/constants';
import {
  PropertiesProvider,
  type PropertySaveHandler,
} from '@property/context/PropertiesContext';
import {
  resolvePinnedPropertyIds,
  withStartDatePinned,
} from '@property/core/pinned-property-ids';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { useEntityProperties } from '@property/hooks';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import {
  createTaskDependencyQuery,
  TaskDependencyQueryContext,
} from '@property/queries/task-dependencies';
import { InlineFetchedEntityTagsPill } from '@property/tags';
import type {
  DateProperty,
  Property,
  PropertyApiValues,
} from '@property/types';
import { isDateProperty } from '@property/utils';
import { type DateField, dateFieldOf } from '@property/utils/start-due';
import { TaskDependencyPills } from '@property/views/task-dependency-pills';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { isTemporaryGraphqlProperty } from '@queries/properties/graphql-optimistic';
import { useTagsQuery } from '@queries/properties/tags';
import { Key } from '@solid-primitives/keyed';
import { Skeleton } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  Show,
  Suspense,
  untrack,
} from 'solid-js';
import { useMarkdownDocument } from '../context/markdown-document-context';
import { createPinnedProperties } from '../primitives/create-pinned-properties';
import { InlinePropertyValue } from './InlinePropertyValue';
import { useMarkdownName } from './MarkdownNameProvider';

/**
 * Inline document metadata and the task's status, priority, and assignees.
 */
export function InlineTaskProperties() {
  const { documentId, kind, permissions, state } = useMarkdownDocument();
  const canEdit = permissions.canEdit;
  const blockId = documentId();
  const documentKind = kind();
  const { displayName: documentName } = useMarkdownName();
  const entityType = documentKind === 'task' ? 'TASK' : 'DOCUMENT';

  const { properties, isLoading, refetch, addProperty, removeProperty } =
    useEntityProperties(blockId, entityType, false);
  // With start dates, a task's Start Date pill sits right before its Due Date
  // pill, and the two pin together through the due date's pin.
  const startDateEnabled = useStartDateEnabled();
  const pairsDates = () => documentKind === 'task' && startDateEnabled();
  const defaultDefinitionIds = () =>
    documentKind === 'task'
      ? [...getDefaultPinnedProperties('task'), SYSTEM_PROPERTY_IDS.PROJECT]
      : [];
  const pins = createPinnedProperties(
    () => state.editor.md.editor,
    defaultDefinitionIds,
    pairsDates
  );
  const crmRecordRows = useCrmRecordRows();
  const titleProperties = () => {
    // Someone who can't use CRM sees no Companies or Contacts pill either.
    const hidden = crmRecordRows.hiddenDefinitionIds();
    const fetched = properties().filter(
      (property) => !hidden.includes(property.propertyDefinitionId)
    );
    if (documentKind !== 'task') return fetched;
    const has = (definitionId: string) =>
      fetched.some(
        (property) => property.propertyDefinitionId === definitionId
      );
    return [
      ...fetched,
      ...(has(SYSTEM_PROPERTY_IDS.PROJECT)
        ? []
        : [buildTaskProjectDefaultProperty()]),
      ...(pairsDates() && !has(SYSTEM_PROPERTY_IDS.START_DATE)
        ? [buildStartDateDefaultProperty()]
        : []),
    ];
  };
  const titlePinnedIds = () => {
    const ids = resolvePinnedPropertyIds(
      titleProperties(),
      pins.ids(),
      defaultDefinitionIds()
    );
    return pairsDates() ? withStartDatePinned(ids, titleProperties()) : ids;
  };
  const tagSets = useTagsQuery();
  const tagDefinitionIds = () =>
    new Set(
      tagSets.isSuccess ? tagSets.data.map((set) => set.definition?.id) : []
    );
  const [pendingPins, setPendingPins] = createSignal(new Set<string>());
  const propertyAdded = (definitionIds?: string[]) => {
    if (definitionIds?.length) {
      setPendingPins((pending) => new Set([...pending, ...definitionIds]));
    }
    fireAndForget(refetch(), 'inline-task-property-added-refresh');
  };
  const clearPendingPin = (definitionId: string) => {
    setPendingPins((pending) => {
      const next = new Set(pending);
      next.delete(definitionId);
      return next;
    });
  };
  // Property assignment IDs arrive from the server; persist each requested pin
  // to the editor once its assignment exists and the editor is ready.
  createEffect(() => {
    if (pendingPins().size === 0 || !state.editor.md.editor) return;
    for (const property of properties()) {
      if (!pendingPins().has(property.propertyDefinitionId)) continue;
      // A value saved straight after the add shows with a temporary id first.
      if (isTemporaryGraphqlProperty(property.propertyId)) continue;
      pins.pin(property.propertyId, titleProperties());
      clearPendingPin(property.propertyDefinitionId);
    }
  });

  const inlineProperties = createMemo(() => {
    const selected = titlePinnedIds();
    const visible = titleProperties().filter(
      (property) =>
        selected.includes(property.propertyId) &&
        !property.isMetadata &&
        property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.TIME_LOGGED &&
        !tagDefinitionIds().has(property.propertyDefinitionId)
    );
    if (documentKind !== 'task') return visible;
    const order: readonly string[] = [
      SYSTEM_PROPERTY_IDS.STATUS,
      SYSTEM_PROPERTY_IDS.PRIORITY,
      ...(pairsDates() ? [SYSTEM_PROPERTY_IDS.START_DATE] : []),
      SYSTEM_PROPERTY_IDS.DUE_DATE,
      SYSTEM_PROPERTY_IDS.PROJECT,
      SYSTEM_PROPERTY_IDS.ASSIGNEES,
    ];
    return [...visible].sort((left, right) => {
      const leftIndex = order.indexOf(left.propertyDefinitionId);
      const rightIndex = order.indexOf(right.propertyDefinitionId);
      return (
        (leftIndex < 0 ? order.length : leftIndex) -
        (rightIndex < 0 ? order.length : rightIndex)
      );
    });
  });
  const shouldShowRow = createMemo(
    () =>
      documentKind === 'task' ||
      documentKind === 'document' ||
      inlineProperties().length > 0
  );

  const saveMutation = useBulkSaveEntityPropertiesMutation();

  const saveOne = (property: Property, apiValues: PropertyApiValues) =>
    saveMutation.mutateAsync({
      properties: [{ entityId: blockId, entityType, property, apiValues }],
    });

  const saveHandler: PropertySaveHandler = {
    saveProperty: (property, value) => saveOne(property, value),
    saveDate: (property, date) =>
      saveOne(property, { valueType: 'DATE', value: date }),
  };

  const dateEnd = (field: DateField): DateProperty | undefined => {
    const definitionId =
      field === 'start'
        ? SYSTEM_PROPERTY_IDS.START_DATE
        : SYSTEM_PROPERTY_IDS.DUE_DATE;
    const property =
      titleProperties().find(
        (candidate) => candidate.propertyDefinitionId === definitionId
      ) ?? (field === 'start' ? buildStartDateDefaultProperty() : undefined);
    return property && isDateProperty(property) ? property : undefined;
  };
  // Each date pill opens its own date's picker, which also saves the other
  // date when a rule between them moves it.
  const datesEditor = (definitionId: string) => {
    const field = dateFieldOf(definitionId);
    if (documentKind !== 'task' || !field) return undefined;
    return startDueEditorFor({
      field,
      enabled: startDateEnabled,
      other: () => dateEnd(field === 'due' ? 'start' : 'due'),
      saveOther: (property, value) => saveOne(property, value),
    });
  };
  // Start and Due tell the two date pills apart, in place of their names.
  const datePrefix = (property: Property) => {
    if (!pairsDates()) return undefined;
    const field = dateFieldOf(property.propertyDefinitionId);
    if (!field) return undefined;
    return field === 'start' ? t('taskDates.start') : t('taskDates.due');
  };

  // Read the task's dependencies with its properties from the start, so the
  // pills and Status beside them share this read when they mount.
  const dependencies =
    documentKind === 'task'
      ? { taskId: blockId, query: createTaskDependencyQuery(() => blockId) }
      : undefined;
  return (
    <TaskDependencyQueryContext.Provider value={dependencies}>
      <Suspense
        fallback={
          <Show when={documentKind === 'task' || documentKind === 'document'}>
            <Skeleton.Root
              label={t('documentLoading.properties')}
              class="flex flex-wrap items-center gap-1.5"
            >
              <Skeleton.Box radius="full" class="h-6 w-20" />
              <Skeleton.Box radius="full" class="h-6 w-24" />
              <Skeleton.Box radius="full" class="h-6 w-16" />
            </Skeleton.Root>
          </Show>
        }
      >
        <Show when={shouldShowRow()}>
          <PropertiesProvider
            entityId={blockId}
            entityType={entityType}
            canEdit={canEdit()}
            documentName={documentName()}
            properties={properties}
            addProperty={addProperty}
            removeProperty={removeProperty}
            pinnedPropertyIds={titlePinnedIds}
            onPropertyPinned={(id) => pins.pin(id, titleProperties())}
            onPropertyUnpinned={(id, definitionId) =>
              pins.unpin(id, titleProperties(), definitionId)
            }
            onRefresh={refetch}
            onPropertyAdded={propertyAdded}
            onPropertyAddFailed={clearPendingPin}
            onPropertyDeleted={refetch}
            saveHandler={saveHandler}
            selectorHiddenDefinitionIds={() => [
              ...crmRecordRows.hiddenDefinitionIds(),
            ]}
          >
            <InlineFetchedEntityTagsPill
              entityId={blockId}
              entityType={entityType}
              variant="secondary"
              size="xs"
              class={documentKind === 'task' ? 'touch:min-h-9' : undefined}
              showAddButton={documentKind === 'document' && canEdit()}
            />
            {/* Wait for the properties so the pills mount once: beside an inline
              Status, or here when Status is not inline. */}
            <Show
              when={
                documentKind === 'task' &&
                !isLoading() &&
                !inlineProperties().some(
                  (property) =>
                    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
                )
              }
            >
              <TaskDependencyPills
                taskId={blockId}
                properties={properties}
                canEdit={canEdit()}
                onSave={saveOne}
              />
            </Show>
            {/* A placeholder keeps its chip, and a pick in it, when saving assigns its ID. */}
            <Key each={inlineProperties()} by="propertyDefinitionId">
              {(property) => {
                // Keyed by definition, so one editor serves the pill throughout.
                const editor = datesEditor(
                  untrack(() => property().propertyDefinitionId)
                );
                return (
                  <>
                    <InlinePropertyValue
                      property={property()}
                      entityId={blockId}
                      showLabel={
                        (documentKind === 'task' &&
                          property().propertyDefinitionId ===
                            SYSTEM_PROPERTY_IDS.DUE_DATE) ||
                        datePrefix(property())
                          ? false
                          : undefined
                      }
                      canManage={
                        !property().propertyId.startsWith('pending:') ||
                        defaultDefinitionIds().includes(
                          property().propertyDefinitionId
                        ) ||
                        !!datePrefix(property())
                      }
                      editor={editor}
                      prefix={datePrefix(property())}
                      agentHost={documentKind === 'task' ? 'TASK' : undefined}
                    />
                    <Show
                      when={
                        documentKind === 'task' &&
                        property().propertyDefinitionId ===
                          SYSTEM_PROPERTY_IDS.STATUS
                      }
                    >
                      <TaskDependencyPills
                        taskId={blockId}
                        properties={properties}
                        canEdit={canEdit()}
                        onSave={saveOne}
                      />
                    </Show>
                  </>
                );
              }}
            </Key>
            <Show when={documentKind === 'document' && canEdit()}>
              <AddPropertyButton
                variant="secondary"
                size="xs"
                class="gap-1.5"
              />
            </Show>
            <Show
              when={documentKind === 'task' && state.editor.md.progressStats}
            >
              {(progressStats) => (
                <Show when={progressStats().total > 0}>
                  <ProgressChip stats={progressStats()} />
                </Show>
              )}
            </Show>
            <Modals />
          </PropertiesProvider>
        </Show>
      </Suspense>
    </TaskDependencyQueryContext.Provider>
  );
}
