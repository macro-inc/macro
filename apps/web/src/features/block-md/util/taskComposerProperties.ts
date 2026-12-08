import { DEFAULT_TASK_COMPOSER_PROPERTY_IDS } from '@app/features/task-composer/property-defaults';
import { analytics } from '@app/lib/analytics';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { filterMap } from '@core/util/list';
import { withAtMostOneAgent } from '@property/agent-assignee/agent-assignee';
import {
  propertyApiValuesToNormalized,
  propertyValueToApi,
} from '@property/api/converters';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { PropertySaveHandler } from '@property/context/PropertiesContext';
import { useLocalDocTags } from '@property/tags';
import type {
  Property,
  PropertyApiValues,
  PropertyOption,
} from '@property/types';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { invalidateUserQuota } from '@queries/auth';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import { toGraphqlSetPropertyValue } from '@queries/properties/graphql/entity';
import { useTagsQuery } from '@queries/properties/tags';
import {
  createTask,
  type NewTaskProperty,
  type TaskPropertyDefinition,
  taskCreateId,
  withDefaultStatus,
} from '@queries/task-create';
import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';
import type { PropertyDefinitionDetailResponse } from '@service-properties/generated/schemas/propertyDefinitionDetailResponse';
import type { PropertyDefinitionWithOptions } from '@service-properties/generated/schemas/propertyDefinitionWithOptions';
import type { SoupItemFieldsFragment } from '@service-storage/graphql/generated/graphql';
import type { Accessor } from 'solid-js';
import { createSignal } from 'solid-js';
import { createStore, reconcile, type Store, unwrap } from 'solid-js/store';

export { DEFAULT_TASK_COMPOSER_PROPERTY_IDS } from '@app/features/task-composer/property-defaults';

const COMPOSER_PROPERTY_SET = new Set<string>(
  DEFAULT_TASK_COMPOSER_PROPERTY_IDS
);

/** Exclude definitions that cannot be edited on a task or belong to Tags. */
export function taskComposerWritableDefinitions(
  definitions: PropertyDefinition[],
  tagSetIds: ReadonlySet<string> = new Set()
): PropertyDefinition[] {
  return definitions.filter(
    (definition) =>
      !definition.is_metadata &&
      definition.data_type !== 'TAG' &&
      definition.owner.scope !== 'database' &&
      !tagSetIds.has(definition.id)
  );
}

/** Keep the default order unless a host supplies its own visible property list. */
export function taskComposerVisiblePropertyIds(
  requested: readonly string[] | undefined,
  available: readonly PropertyDefinition[]
): string[] {
  const ids = new Set(available.map((definition) => definition.id));
  return [...new Set(requested ?? DEFAULT_TASK_COMPOSER_PROPERTY_IDS)].filter(
    (id) => ids.has(id)
  );
}

/** Only Tags owns tag-set values; clearing tags must leave custom selects alone. */
export function withoutTaskComposerTags(
  values: Record<string, PropertyApiValues>,
  tagSetIds: ReadonlySet<string>
): Record<string, PropertyApiValues> {
  const next = structuredClone(values);
  for (const id of tagSetIds) delete next[id];
  return next;
}

/** The Project value naming `projectId`. */
export function taskComposerProjectValue(projectId: string): PropertyApiValues {
  return {
    valueType: 'ENTITY',
    refs: [{ entity_id: projectId, entity_type: 'INITIATIVE' }],
  };
}

/**
 * The default property values a fresh task composer starts from. A task holds
 * at most one agent, so only the first agent among the assignees stays.
 */
export function defaultTaskPropertyValues(
  assigneeIds: string[]
): Record<string, PropertyApiValues> {
  return {
    [SYSTEM_PROPERTY_IDS.ASSIGNEES]: {
      valueType: 'ENTITY' as const,
      refs: withAtMostOneAgent([...new Set(assigneeIds)]).map((entity_id) => ({
        entity_id,
        entity_type: 'USER' as const,
      })),
    },
    [SYSTEM_PROPERTY_IDS.STATUS]: {
      valueType: 'SELECT_STRING' as const,
      values: [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED],
    },
  };
}

/** A task the composer created, keyed by the id it was created under. */
export type CreatedTask = {
  documentId: string;
  /**
   * The task as the server made it, with the properties that took; missing
   * when the create queued and the cache could not give it back as made.
   */
  task: SoupItemFieldsFragment | undefined;
};

type TaskDefinition = PropertyDefinition | PropertyDefinitionDetailResponse;

/** What the optimistic task shows about a property's definition. */
function taskPropertyDefinition(
  definition: TaskDefinition | undefined
): TaskPropertyDefinition | undefined {
  if (!definition) return undefined;
  if ('display_name' in definition)
    return {
      displayName: definition.display_name,
      dataType: definition.data_type,
      isMultiSelect: definition.is_multi_select,
      specificEntityType: definition.specific_entity_type ?? null,
      isSystem: definition.is_system,
      isMetadata: definition.is_metadata,
    };
  return {
    displayName: definition.displayName,
    dataType: definition.dataType,
    isMultiSelect: definition.isMultiSelect,
    specificEntityType: definition.specificEntityType ?? null,
    isSystem: definition.isSystem,
    isMetadata: definition.isMetadata,
  };
}

/**
 * What a create sends for these values, as a string: two sends that would send
 * the same create give the same string, whatever empty values the draft held,
 * whether Not started was chosen or defaulted, and in whatever order.
 */
export function taskCreatePayload(
  title: string,
  content: string,
  properties: Array<[string, PropertyApiValues]>,
  definitions: Map<string, TaskDefinition>
): string {
  const sent = withDefaultStatus(newTaskProperties(properties, definitions))
    .map(({ definitionId, input }) => [definitionId, input] as const)
    .sort(([a], [b]) => (a < b ? -1 : 1));
  return JSON.stringify([title, content, sent]);
}

/** The composer's values as the create sends them, leaving out empty ones. */
function newTaskProperties(
  properties: Array<[string, PropertyApiValues]>,
  definitions: Map<string, TaskDefinition>
): NewTaskProperty[] {
  return properties.flatMap(([id, value]) => {
    const definition = definitions.get(id);
    const isMultiSelect = definition
      ? 'is_multi_select' in definition
        ? definition.is_multi_select
        : definition.isMultiSelect
      : value.valueType === 'SELECT_STRING' && !COMPOSER_PROPERTY_SET.has(id);
    const input = toGraphqlSetPropertyValue(
      propertyValueToApi(value, isMultiSelect)
    );
    if (input === null) return [];
    return [
      {
        definitionId: id,
        value,
        input,
        definition: taskPropertyDefinition(definition),
      },
    ];
  });
}

/**
 * Create a task with the composer's title, body and properties. It shows in
 * the mounted lists at once under `options.id` (a UUIDv7; a new one when
 * omitted), and sending the same id again returns the same task, so a
 * recovered draft can be sent again without making a second task.
 *
 * Resolves with the task once the server has made it (after the offline
 * queue sends it, when it queued), or null when the create failed and the
 * lists dropped it again.
 */
export async function createTaskWithProperties(
  taskTitle: string,
  taskContent: string,
  properties: Array<[string, PropertyApiValues]>,
  definitions: Map<string, TaskDefinition>,
  upsertToHistory: (params: { itemId: string; itemType: 'document' }) => void,
  options?: {
    /** The task's UUIDv7, chosen by the caller so a resend reuses it. */
    id?: string;
    pinnedPropertyDefinitionIds?: string[];
    shareWithTeam?: boolean;
    /** Disable when the caller provides its own recovery notification. */
    showFailureToast?: boolean;
    onMutate?: () => void;
    /** The server made the task, before history and project follow-up work. */
    onCreated?: (task: CreatedTask) => void;
    /**
     * The server refused the id (`CONFLICT`): it names no live task of this
     * person's, and a resend under it would be refused again, so a resend
     * needs a new id.
     */
    onIdSpent?: () => void;
  }
): Promise<CreatedTask | null> {
  options?.onMutate?.();
  const id = taskCreateId(options?.id);
  const sent = newTaskProperties(properties, definitions);
  const result = await createTask({
    id,
    title: taskTitle,
    content: taskContent,
    properties: sent,
    pinnedPropertyDefinitionIds: options?.pinnedPropertyDefinitionIds,
    shareWithTeam: options?.shareWithTeam,
  });
  fireAndForget(invalidateUserQuota(), 'create-entity');

  if (result.isErr()) {
    if (result.error.kind === 'refused' && result.error.code === 'CONFLICT')
      options?.onIdSpent?.();
    if (options?.showFailureToast !== false)
      toast.failure('Failed to create Task');
    return null;
  }

  const { task } = result.value;
  const created = { documentId: id, task };
  options?.onCreated?.(created);
  trackTaskCreated(created.documentId, properties, sent);
  upsertToHistory({ itemId: created.documentId, itemType: 'document' });

  // Creation keeps the task when a property is rejected, so confirm a chosen
  // project took and say when it didn't.
  const projectId = chosenProjectId(properties);
  if (projectId && task && !taskIsInProject(task, projectId)) {
    toast.failure(
      'Task created, but could not be added to the project. Use Add to project from the task menu to try again.'
    );
  }

  return created;
}

function trackTaskCreated(
  documentId: string,
  properties: Array<[string, PropertyApiValues]>,
  sent: readonly NewTaskProperty[]
) {
  // Only values the create sent: an emptied pill sends nothing.
  const has = (id: string) =>
    sent.some((property) => property.definitionId === id);
  analytics.track('create_entity', {
    entityType: 'task',
    entityId: documentId,
    projectId: chosenProjectId(properties),
    hasAssignee: has(SYSTEM_PROPERTY_IDS.ASSIGNEES),
    hasDueDate: has(SYSTEM_PROPERTY_IDS.DUE_DATE),
    hasPriority: has(SYSTEM_PROPERTY_IDS.PRIORITY),
    isSubtask: has(SYSTEM_PROPERTY_IDS.PARENT_TASK),
  });
}

/** The project the composer's Project value names, if any. */
function chosenProjectId(
  properties: Array<[string, PropertyApiValues]>
): string | undefined {
  const project = properties.find(
    ([id]) => id === SYSTEM_PROPERTY_IDS.PROJECT
  )?.[1];
  if (project?.valueType !== 'ENTITY') return undefined;
  return project.refs?.find(
    (reference) => reference.entity_type === 'INITIATIVE'
  )?.entity_id;
}

/** Whether `definitionId` on the task the server made references `entityId`. */
export function createdTaskReferences(
  task: SoupItemFieldsFragment,
  definitionId: string,
  entityId: string
): boolean {
  if (!('properties' in task)) return false;
  const value = task.properties.find(
    (property) => property.propertyDefinitionId === definitionId
  )?.value;
  // Entity ids are UUIDs, which the server may spell in another case.
  const wanted = entityId.toLowerCase();
  return (
    value?.__typename === 'GraphqlEntityReferencePropertyValue' &&
    value.references.some(
      (reference) => reference.entityId.toLowerCase() === wanted
    )
  );
}

/** Whether the server put the task it made in `projectId`. */
function taskIsInProject(task: SoupItemFieldsFragment, projectId: string) {
  return createdTaskReferences(task, SYSTEM_PROPERTY_IDS.PROJECT, projectId);
}

/**
 * Helper to get display value of local property
 * @param definition The prop definition
 * @param savedValues The map of saved vals by propDef id
 * @param options The map of the options for the prop from the server
 * @returns
 */
function extractPropertyValue(
  definition: PropertyDefinition,
  savedValues: Store<Record<string, PropertyApiValues>>,
  options: Map<string, PropertyOption[]>
) {
  const { type, value } = propertyApiValuesToNormalized(
    savedValues[definition.id]
  );
  if (type === 'EMPTY') return null;
  if (
    definition.data_type === 'SELECT_NUMBER' ||
    definition.data_type === 'SELECT_STRING'
  ) {
    const opts = options.get(definition.id);
    if (!opts) return null;
    if (Array.isArray(value)) {
      return filterMap(value as string[], (id) => {
        const opt = opts.find((opt) => opt.id === id);
        return opt ? opt.id : undefined;
      });
    }
  } else {
    return value;
  }
}

/**
 * Local (not-yet-persisted) property state for a task composer: the system
 * property pills (status/priority/assignees/due date), tag state, and the
 * save handler that writes edits back into the local store. Shared between
 * the task compose dialog and the channel input's task mode.
 */
export function createTaskComposerProperties(args: {
  initialValues: Record<string, PropertyApiValues>;
  values?: Accessor<Record<string, PropertyApiValues>>;
  additionalPropertyIds?: Accessor<string[]>;
  initialVisiblePropertyIds?: string[];
  /** Properties a host edits with its own control: no pill, not addable. */
  hiddenPropertyIds?: readonly string[];
  allDefinitions?: boolean;
}) {
  const [propertyValues, setPropertyValues] = createStore<
    Record<string, PropertyApiValues>
  >(args.initialValues);

  const [visiblePropertyIds, setVisiblePropertyIds] = createSignal(
    args.initialVisiblePropertyIds ?? DEFAULT_TASK_COMPOSER_PROPERTY_IDS
  );
  const systemPropertiesQuery = useListPropertiesQuery(() => ({
    scope: args.allDefinitions ? 'all' : 'system',
    includeOptions: true,
    forEntityType: args.allDefinitions ? 'TASK' : undefined,
  }));
  const tagsQuery = useTagsQuery();
  const [createdProperties, setCreatedProperties] = createSignal<
    PropertyDefinitionWithOptions[]
  >([]);
  const propertyDefinitions = () => {
    const fetched = systemPropertiesQuery.isSuccess
      ? (systemPropertiesQuery.data ?? [])
      : [];
    return [
      ...fetched,
      ...createdProperties().filter(
        (created) =>
          !fetched.some(
            (item) =>
              ('definition' in item ? item.definition.id : item.id) ===
              created.definition.id
          )
      ),
    ];
  };

  const availableDefinitions = () => {
    const tagSetIds = new Set(
      (tagsQuery.isSuccess ? tagsQuery.data : []).flatMap((tagSet) =>
        tagSet.definition ? [tagSet.definition.id] : []
      )
    );
    return taskComposerWritableDefinitions(
      propertyDefinitions().map((item) =>
        'definition' in item ? item.definition : item
      ),
      tagSetIds
    );
  };
  const definitions = () =>
    new Map(
      availableDefinitions().map((definition) => [definition.id, definition])
    );

  const createDefinitions = () => {
    const map = new Map<
      PropertyDefinition['id'],
      PropertyDefinition | PropertyDefinitionDetailResponse
    >(definitions());
    for (const tagSet of tagsQuery.isSuccess ? tagsQuery.data : []) {
      if (tagSet.definition) {
        map.set(tagSet.definition.id, tagSet.definition);
      }
    }
    return map;
  };

  const options = () => {
    const data = propertyDefinitions();
    return new Map(
      data.map((p) => {
        const definition = 'definition' in p ? p.definition : p;
        const options = 'property_options' in p ? p.property_options : [];
        return [definition.id, options];
      })
    );
  };

  // Host-controlled fields still belong to the draft even without separate pills.
  const selectedPropertyIds = () => {
    const values = args.values?.() ?? propertyValues;
    return [
      ...new Set([
        ...visiblePropertyIds(),
        ...(args.hiddenPropertyIds ?? []).filter((id) => id in values),
      ]),
    ];
  };
  const visibleIds = () =>
    taskComposerVisiblePropertyIds(
      [
        ...new Set([
          ...visiblePropertyIds(),
          ...(args.additionalPropertyIds?.() ?? []),
        ]),
      ],
      availableDefinitions()
    ).filter((id) => !args.hiddenPropertyIds?.includes(id));
  const addableDefinitions = () =>
    availableDefinitions().filter(
      (definition) =>
        !visibleIds().includes(definition.id) &&
        !args.hiddenPropertyIds?.includes(definition.id)
    );
  const addProperty = async (
    id: string,
    created?: PropertyDefinitionWithOptions
  ) => {
    if (created) {
      setCreatedProperties((current) => [
        ...current.filter((property) => property.definition.id !== id),
        created,
      ]);
    }
    if (!addableDefinitions().some((definition) => definition.id === id))
      return;
    setVisiblePropertyIds((current) => [...current, id]);
  };
  // Start Date's pill comes with the Due Date pill, never added on its own.
  const writableProperties = () =>
    availableDefinitions()
      .filter((definition) => definition.id !== SYSTEM_PROPERTY_IDS.START_DATE)
      .map((definition) =>
        toPropertyDefinitionDomain(definition, options().get(definition.id))
      );
  const availableProperties = () =>
    writableProperties().filter(
      (definition) => !args.hiddenPropertyIds?.includes(definition.id)
    );

  const draftProperty = (id: string): Property | undefined => {
    const definition = definitions().get(id);
    if (!definition) return;
    return {
      propertyId: `compose-${definition.display_name}`,
      propertyDefinitionId: definition.id,
      displayName: definition.display_name,
      isMultiSelect: definition.is_multi_select,
      owner: definition.owner,
      specificEntityType: definition.specific_entity_type ?? null,
      updatedAt: new Date(0),
      createdAt: new Date(0),
      valueType: definition.data_type,
      value: extractPropertyValue(
        definition,
        args.values?.() ?? propertyValues,
        options()
      ),
      ...(timedDraft(definition.id) ? { hasTime: true } : {}),
      options: options().get(definition.id),
    } as Property;
  };
  function timedDraft(definitionId: string) {
    const value = (args.values?.() ?? propertyValues)[definitionId];
    return value?.valueType === 'DATE' && value.hasTime === true;
  }
  const properties = (): Property[] => filterMap(visibleIds(), draftProperty);
  /**
   * The pills plus the properties the host edits with its own control. An
   * editor opened on one of those replaces its whole value, so it has to start
   * from what the draft holds.
   */
  const draftProperties = (): Property[] =>
    filterMap(
      [...visibleIds(), ...(args.hiddenPropertyIds ?? [])],
      draftProperty
    );

  // A set by path would merge the new value into the old one and keep the
  // fields it leaves out, such as a date's time once the time is removed.
  const setPropertyValue = (id: string, value: PropertyApiValues) =>
    setPropertyValues({ [id]: value });

  const saveHandler: PropertySaveHandler = {
    saveProperty: async (property: Property, value: PropertyApiValues) => {
      setPropertyValue(property.propertyDefinitionId, value);
    },
    saveDate: async (property: Property, date: Date) => {
      setPropertyValue(property.propertyDefinitionId, {
        valueType: 'DATE',
        value: date,
      });
    },
  };

  const composerTags = useLocalDocTags(
    (definitionId) => {
      const value = propertyValues[definitionId];
      return value?.valueType === 'SELECT_STRING' && value.values
        ? value.values
        : [];
    },
    (definition, optionIds) => {
      setPropertyValues(definition.id, {
        valueType: 'SELECT_STRING',
        values: optionIds,
      });
    }
  );

  /** Drops applied tags without clearing other select properties. */
  const clearComposerTags = () => {
    const tagSetIds = new Set(
      (tagsQuery.isSuccess ? tagsQuery.data : []).flatMap((tagSet) =>
        tagSet.definition ? [tagSet.definition.id] : []
      )
    );
    setPropertyValues(
      reconcile(withoutTaskComposerTags(unwrap(propertyValues), tagSetIds))
    );
  };

  return {
    propertyValues,
    setPropertyValues,
    setPropertyValue,
    properties,
    draftProperty,
    draftProperties,
    visiblePropertyIds,
    setVisiblePropertyIds,
    selectedPropertyIds,
    writableProperties,
    availableProperties,
    definitionsReady: () => systemPropertiesQuery.isSuccess,
    addProperty,
    saveHandler,
    composerTags,
    clearComposerTags,
    createDefinitions,
  };
}
