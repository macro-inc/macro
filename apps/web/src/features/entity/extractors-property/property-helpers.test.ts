// @vitest-environment jsdom
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { Property } from '@property/types';
import { getSelectedTaskStatus } from '@property/utils/typeGuards';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { describe, expect, it } from 'vitest';
import type { SoupPropertyWithOptions } from '../types/entity';
import {
  buildTaskProjectDefaultProperty,
  soupPropertyToProperty,
  withTaskProject,
} from './property-helpers';

const EPOCH_ZERO = new Date(0).toISOString();

const selectSoupProperty = (optionId: string): SoupProperty => ({
  id: 'labels',
  definition: {
    id: 'labels',
    display_name: 'Labels',
    data_type: 'SELECT_STRING',
    is_metadata: false,
    is_multi_select: false,
    is_system: false,
    owner: { scope: 'system' },
    specific_entity_type: null,
    created_at: EPOCH_ZERO,
    updated_at: EPOCH_ZERO,
  },
  value: { type: 'SelectOption', value: [optionId] },
});

describe('soupPropertyToProperty tags', () => {
  const tags = (dataType: 'TAG' | 'SELECT_STRING'): SoupProperty => {
    const base = selectSoupProperty('launch');
    return { ...base, definition: { ...base.definition, data_type: dataType } };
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

describe('soupPropertyToProperty statuses', () => {
  it("keeps a selected catalog status's color", () => {
    const status: SoupPropertyWithOptions = {
      ...selectSoupProperty('team-doing'),
      definition: {
        ...selectSoupProperty('team-doing').definition,
        id: SYSTEM_PROPERTY_IDS.STATUS,
        is_system: true,
      },
      selected_options: [
        {
          id: 'team-doing',
          group: 'started',
          source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
          display_order: 1,
          color: '#E5484D',
        },
      ],
    };

    expect(getSelectedTaskStatus(soupPropertyToProperty(status))).toMatchObject(
      { id: 'team-doing', color: '#E5484D' }
    );
  });
});
