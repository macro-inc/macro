import { defaultTaskPropertyValues } from '@app/features/block-md/util/taskComposerProperties';
import { useQuickAccess } from '@core/context/quickAccess';
import { normalizeNameText } from '@core/util/name-match-score';
import {
  getBuiltinPropertyIds,
  SYSTEM_PROPERTY_IDS,
} from '@property/constants';
import type { PropertyApiValues } from '@property/types';
import {
  propertyDisplayName,
  propertyNameMatches,
} from '@property/utils/transforms';
import { useContactReferences } from '@queries/contacts/use-references';
import {
  loadPropertyDefinitionsWithOptions,
  useListPropertiesQuery,
} from '@queries/properties/definitions';
import type { PropertyDefinitionResponse } from '@service-properties/generated/schemas/propertyDefinitionResponse';
import { type Accessor, createMemo } from 'solid-js';
import { CUSTOMER_CONTACT_PROPERTY_IDS } from '../../task-composer/customer-contact';
import type { InputFields } from '../core/input';
import {
  parseTaskDate,
  suggestedTaskProperties,
  type TaskFieldDefinition,
  type TaskReference,
  type TaskReferenceLookup,
  taskPeopleLabels,
} from './suggested-task-properties';
import { parseTaskProperties } from './task-properties';

export function createTaskFieldSource(
  userId: string,
  fields: Accessor<InputFields>,
  enabled: Accessor<boolean>
) {
  const query = useListPropertiesQuery(() => ({
    scope: 'system',
    includeOptions: true,
  }));
  // What extraction may suggest; Customer / Contact is only ever picked by hand.
  const allowed = new Set([
    ...getBuiltinPropertyIds('task'),
    SYSTEM_PROPERTY_IDS.PROJECT,
  ]);
  const creatable = new Set([...allowed, ...CUSTOMER_CONTACT_PROPERTY_IDS]);
  const items = useQuickAccess().useList('initiative', 'task', 'document');
  const fromRows = (
    rows: PropertyDefinitionResponse[],
    ids: ReadonlySet<string> = allowed
  ): TaskFieldDefinition[] =>
    rows.flatMap((property) => {
      const definition =
        'definition' in property ? property.definition : property;
      if (!ids.has(definition.id)) return [];
      return [
        {
          definition,
          options:
            'property_options' in property ? property.property_options : [],
        },
      ];
    });
  const definitions = createMemo(() =>
    query.isSuccess ? fromRows(query.data ?? []) : []
  );
  const inferredFields = createMemo(() => fields().properties);
  const manualFields = createMemo(() => fields().taskProperties);
  // A one-shot read of the same list, so a refresh of the live reader cannot
  // cancel it; concurrent loads share it.
  let loading: Promise<PropertyDefinitionResponse[]> | undefined;
  const loadOnce = async (): Promise<PropertyDefinitionResponse[]> => {
    try {
      return await loadPropertyDefinitionsWithOptions({ scope: 'system' });
    } finally {
      loading = undefined;
    }
  };
  const loadRows = (): Promise<PropertyDefinitionResponse[]> => {
    if (query.isSuccess && query.data) return Promise.resolve(query.data);
    loading ??= loadOnce();
    return loading;
  };
  const people = useContactReferences(
    () => ({
      labels: enabled()
        ? taskPeopleLabels(
            inferredFields(),
            definitions(),
            parseTaskProperties(manualFields())
          )
        : [],
      matching: 'anyName',
      excludeSecondaryInboxes: true,
    }),
    enabled
  );
  const references: TaskReferenceLookup = (text, type) => {
    const users = !type || type === 'USER' ? people.lookup(text) : [];
    // A matching document cannot prove uniqueness in an untyped field while
    // person evidence is unavailable. Never substitute the suggestion window.
    if (!users) return;
    const userReferences = users.map(
      (user): TaskReference => ({
        id: user.userId,
        type: 'USER',
        labels: [
          user.name ?? '',
          user.email,
          normalizeNameText(user.name ?? '').split(' ')[0],
        ].filter(Boolean),
      })
    );
    if (type === 'USER') return userReferences;
    return [
      ...userReferences,
      ...items.items().flatMap((item): TaskReference[] => {
        const entityType =
          item.bucket === 'initiative'
            ? 'INITIATIVE'
            : item.bucket === 'task'
              ? 'TASK'
              : 'DOCUMENT';
        if (type && type !== entityType) return [];
        if (
          item.id.trim().toLowerCase() !== text.trim().toLowerCase() &&
          item.data.name.trim().toLowerCase() !== text.trim().toLowerCase()
        )
          return [];
        return [{ id: item.id, type: entityType, labels: [item.data.name] }];
      }),
    ];
  };
  return {
    definitions: async () =>
      fromRows(await loadRows())
        .filter(
          ({ definition }) => definition.id !== SYSTEM_PROPERTY_IDS.DUE_DATE
        )
        .map(({ definition, options }) => ({
          name: propertyDisplayName(definition.id, definition.display_name),
          options: options.map((option) => String(option.value.value)),
        })),
    createDefinitions: async () =>
      new Map(
        fromRows(await loadRows(), creatable).map(({ definition }) => [
          definition.id,
          definition,
        ])
      ),
    values: (
      fields: InputFields
    ): {
      values: Record<string, PropertyApiValues>;
      unresolved: string[];
    } => {
      const inferred = suggestedTaskProperties(
        fields.properties,
        definitions(),
        references
      );
      const manual = parseTaskProperties(fields.taskProperties);
      const dueDate = fields.due_date
        ? parseTaskDate(fields.due_date)
        : undefined;
      return {
        values: {
          ...defaultTaskPropertyValues([userId]),
          ...inferred.values,
          ...(dueDate
            ? {
                [SYSTEM_PROPERTY_IDS.DUE_DATE]: {
                  valueType: 'DATE' as const,
                  value: dueDate,
                },
              }
            : {}),
          ...manual,
        },
        unresolved: [
          ...(fields.due_date &&
          !dueDate &&
          !manual[SYSTEM_PROPERTY_IDS.DUE_DATE]
            ? ['Due date']
            : []),
          ...inferred.unresolved.filter((name) => {
            const field = definitions().find((f) =>
              propertyNameMatches(
                f.definition.id,
                f.definition.display_name,
                name
              )
            );
            return !field || !manual[field.definition.id];
          }),
        ],
      };
    },
  };
}
