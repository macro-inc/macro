// @vitest-environment jsdom
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { Property } from '@property/types';
import { formatPropertyValue } from '@property/utils/formatting';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { describe, expect, it } from 'vitest';
import {
  buildTaskProjectDefaultProperty,
  soupPropertyToProperty,
  withTaskProject,
} from './property-helpers';

const EPOCH_ZERO = new Date(0).toISOString();

const stageSoupProperty = (optionId: string): SoupProperty => ({
  id: SYSTEM_PROPERTY_IDS.STAGE,
  definition: {
    id: SYSTEM_PROPERTY_IDS.STAGE,
    display_name: 'Stage',
    data_type: 'SELECT_STRING',
    is_metadata: false,
    is_multi_select: false,
    is_system: true,
    owner: { scope: 'system' },
    specific_entity_type: null,
    created_at: EPOCH_ZERO,
    updated_at: EPOCH_ZERO,
  },
  value: { type: 'SelectOption', value: [optionId] },
});

describe('soupPropertyToProperty stage labels', () => {
  it.each([
    ['Lead', PROPERTY_OPTION_IDS.STAGE.LEAD],
    ['Demo', PROPERTY_OPTION_IDS.STAGE.DEMO],
    ['Customer', PROPERTY_OPTION_IDS.STAGE.CUSTOMER],
    ['Churned', PROPERTY_OPTION_IDS.STAGE.CHURNED],
    ['Qualified', PROPERTY_OPTION_IDS.STAGE.QUALIFIED],
    ['Trial', PROPERTY_OPTION_IDS.STAGE.TRIAL],
    ['Negotiation', PROPERTY_OPTION_IDS.STAGE.NEGOTIATION],
  ] as const)('formats %s from its option id', (label, optionId) => {
    const property = soupPropertyToProperty(stageSoupProperty(optionId));
    expect(formatPropertyValue(property, optionId)).toBe(label);
  });
});

describe('soupPropertyToProperty tags', () => {
  const tags = (dataType: 'TAG' | 'SELECT_STRING'): SoupProperty => {
    const base = stageSoupProperty('launch');
    return {
      ...base,
      definition: {
        ...base.definition,
        id: 'labels',
        data_type: dataType,
        is_system: false,
      },
    };
  };

  it('reads a tag set as a select marked as tags', () => {
    expect(soupPropertyToProperty(tags('TAG'))).toMatchObject({
      valueType: 'SELECT_STRING',
      isTag: true,
      value: ['launch'],
    });
  });

  it('leaves other selects unmarked', () => {
    expect(soupPropertyToProperty(tags('SELECT_STRING'))).not.toHaveProperty(
      'isTag'
    );
  });
});

describe('withTaskProject', () => {
  const status = {
    propertyId: 'status-row',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
    displayName: 'Status',
    valueType: 'SELECT_STRING',
    value: null,
    isMultiSelect: false,
    owner: { scope: 'system' },
    createdAt: '1970-01-01',
    updatedAt: '1970-01-01',
  } as Property;
  const project = {
    propertyId: 'project-row',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
    displayName: 'Project',
    valueType: 'ENTITY',
    value: [{ entity_id: 'launch', entity_type: 'INITIATIVE' }],
    isMultiSelect: false,
    owner: { scope: 'system' },
    createdAt: '1970-01-01',
    updatedAt: '1970-01-01',
  } as Property;

  it("appends the task's Project after its key properties", () => {
    expect(withTaskProject([status], [status, project])).toEqual([
      status,
      project,
    ]);
  });

  it('appends the standard Project placeholder when the task has none', () => {
    const [, placeholder] = withTaskProject([status], [status]);
    expect(placeholder).toMatchObject({
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
      displayName: 'Project',
      valueType: 'ENTITY',
      specificEntityType: 'INITIATIVE',
    });
    expect(placeholder).toEqual(buildTaskProjectDefaultProperty());
  });
});

describe('soupPropertyToProperty dates', () => {
  const dueSoupProperty = (value: SoupProperty['value']): SoupProperty => ({
    id: SYSTEM_PROPERTY_IDS.DUE_DATE,
    definition: {
      id: SYSTEM_PROPERTY_IDS.DUE_DATE,
      display_name: 'Due Date',
      data_type: 'DATE',
      is_metadata: false,
      is_multi_select: false,
      is_system: true,
      owner: { scope: 'system' },
      specific_entity_type: null,
      created_at: EPOCH_ZERO,
      updated_at: EPOCH_ZERO,
    },
    value,
  });

  it('keeps whether a date has its time of day', () => {
    expect(
      soupPropertyToProperty(
        dueSoupProperty({
          type: 'Date',
          value: '2026-11-27T09:00:00Z',
          has_time: true,
        })
      )
    ).toMatchObject({
      valueType: 'DATE',
      value: new Date('2026-11-27T09:00:00Z'),
      hasTime: true,
    });
    const day = soupPropertyToProperty(
      dueSoupProperty({ type: 'Date', value: '2026-11-27T05:00:00Z' })
    );
    expect('hasTime' in day).toBe(false);
  });
});

it('translates dependency labels without renaming the supplied wire definition', () => {
  const source = stageSoupProperty('launch');
  source.definition.id = SYSTEM_PROPERTY_IDS.DEPENDS_ON;
  source.definition.display_name = 'Depends On';
  expect(soupPropertyToProperty(source).displayName).toBe('Blocked by');
  expect(source.definition.display_name).toBe('Depends On');
});
