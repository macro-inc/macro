import {
  optionRecord,
  tagSetRecord,
} from '@queries/properties/catalog/fixture-routes';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';

export const VIEWER_ID = 'macro|fixture@example.com';
export const DOCUMENT_ID = '01990000-0000-7000-8000-00000000d001';
const DEFINITION_ID = '01990000-0000-7000-8000-00000000d101';
export const URGENT = '01990000-0000-7000-8000-00000000d201';
export const FOLLOW_UP = '01990000-0000-7000-8000-00000000d202';
export const BLOCKED = '01990000-0000-7000-8000-00000000d203';

const option = (id: string, label: string, displayOrder: number) => ({
  id,
  propertyDefinitionId: DEFINITION_ID,
  displayOrder,
  value: { type: 'string' as const, value: label },
});

const TAG_SET: TagSetResponse = {
  scope: 'user',
  definition: {
    id: DEFINITION_ID,
    displayName: 'Tags',
    dataType: 'SELECT_STRING',
    isMultiSelect: true,
    isSystem: false,
    isMetadata: false,
    specificEntityType: null,
    scope: 'user',
    user_id: VIEWER_ID,
  },
  options: [option(URGENT, 'Urgent', 0), option(FOLLOW_UP, 'Follow up', 1)],
};

/** The viewer's tag sets, as the catalog query answers them. */
export function tagSetsData() {
  return { user: { id: VIEWER_ID, tagSets: [tagSetRecord(TAG_SET)] } };
}

/** The viewer's own tag set, as EnsureTagSet answers it. */
export function ensureTagSetData() {
  return { ensureTagSet: tagSetRecord(TAG_SET) };
}

/** The Blocked tag, as AddPropertyOption answers it. */
export function addedOptionData() {
  return { addPropertyOption: optionRecord(option(BLOCKED, 'Blocked', 2)) };
}

/** The document's tag property with `optionIds` applied. */
export function tagPropertiesData(optionIds: string[]) {
  if (!optionIds.length) return [];
  return [
    {
      __typename: 'GraphqlProperty',
      id: '01990000-0000-7000-8000-00000000d301',
      propertyDefinitionId: DEFINITION_ID,
      displayName: 'Tags',
      dataType: 'SELECT_STRING',
      isMultiSelect: true,
      specificEntityType: null,
      isSystem: false,
      isMetadata: false,
      value: {
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds,
      },
    },
  ];
}

/** The document's properties, as EntityProperties answers them. */
export function entityPropertiesData(optionIds: string[]) {
  return {
    user: {
      id: VIEWER_ID,
      soupEntity: {
        __typename: 'GraphqlSoupDocument',
        id: DOCUMENT_ID,
        properties: tagPropertiesData(optionIds),
      },
    },
  };
}

/**
 * The viewer's property definitions in `scope`, as the catalog's definition
 * reads answer them: the tag definition, with its options when asked.
 */
export function definitionsData(scope: unknown, withOptions: boolean) {
  const set = tagSetRecord(TAG_SET);
  const definition = set.definition;
  const own = definition && (scope === 'ALL' || scope === 'USER');
  return {
    user: {
      id: VIEWER_ID,
      propertyDefinitions: own
        ? [withOptions ? { ...definition, options: set.options } : definition]
        : [],
    },
  };
}

/** A definition's options, as PropertyCatalogOptions answers them. */
export function optionsData(propertyDefinitionId: unknown) {
  const set = tagSetRecord(TAG_SET);
  return {
    user: {
      id: VIEWER_ID,
      propertyOptions:
        propertyDefinitionId === DEFINITION_ID ? set.options : [],
    },
  };
}
