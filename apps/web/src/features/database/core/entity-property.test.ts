// @vitest-environment node
import { describe, expect, it } from 'vitest';
import type { DatabaseViewColumn } from './database-view';
import {
  defaultEntityPropertyColumnName,
  type EntityPropertyDefinitionChoice,
  entityPropertyLinkLabel,
  entityPropertySourceColumns,
  entityPropertyStatusMessage,
  groupEntityPropertyDefinitions,
  isPersonalPropertyDefinition,
} from './entity-property';

function column(
  overrides: Partial<DatabaseViewColumn> &
    Pick<DatabaseViewColumn, 'id' | 'name'>
): DatabaseViewColumn {
  return {
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
    ...overrides,
  };
}

describe('entityPropertySourceColumns', () => {
  it('returns only single-valued stored entity columns of supported entity kinds', () => {
    const columns: DatabaseViewColumn[] = [
      column({ id: 'title', name: 'Title', dataType: 'STRING' }),
      column({
        id: 'spec',
        name: 'Spec Doc',
        dataType: 'ENTITY',
        specificEntityType: 'DOCUMENT',
      }),
      column({
        id: 'task',
        name: 'Task',
        dataType: 'ENTITY',
        specificEntityType: 'TASK',
      }),
      column({
        id: 'project',
        name: 'Project',
        dataType: 'ENTITY',
        specificEntityType: 'INITIATIVE',
      }),
      column({
        id: 'company',
        name: 'Company',
        dataType: 'ENTITY',
        specificEntityType: 'COMPANY',
      }),
      column({
        id: 'contact',
        name: 'Contact',
        dataType: 'ENTITY',
        specificEntityType: 'CONTACT',
      }),
      column({
        id: 'owner',
        name: 'Owner',
        dataType: 'ENTITY',
        specificEntityType: 'USER',
      }),
      column({
        id: 'multi-docs',
        name: 'Related Docs',
        dataType: 'ENTITY',
        specificEntityType: 'DOCUMENT',
        isMultiSelect: true,
      }),
      column({
        id: 'relation',
        name: 'Linked Table',
        dataType: 'ENTITY',
        relation: { databaseId: 'db-1', tableId: 't-2' },
      }),
      column({
        id: 'chained',
        name: 'Doc Project',
        dataType: 'ENTITY',
        specificEntityType: 'INITIATIVE',
        writable: false,
        entityProperty: {
          sourceColumnId: 'spec',
          targetPropertyId: 'prop-proj',
          targetStatus: 'available',
        },
      }),
    ];

    expect(
      entityPropertySourceColumns(columns).map((entry) => entry.id)
    ).toEqual(['spec', 'task', 'project', 'company', 'contact']);
    expect(
      entityPropertySourceColumns(columns, 'spec').map((entry) => entry.id)
    ).toEqual(['task', 'project', 'company', 'contact']);
  });
});

describe('defaultEntityPropertyColumnName', () => {
  it('uses the property name when available, then disambiguates with source column and counter', () => {
    expect(
      defaultEntityPropertyColumnName('Spec Doc', 'Role', ['Spec Doc', 'Notes'])
    ).toBe('Role');

    expect(
      defaultEntityPropertyColumnName('Review Doc', 'Role', [
        'Spec Doc',
        'Review Doc',
        'role',
      ])
    ).toBe('Review Doc · Role');

    expect(
      defaultEntityPropertyColumnName('Review Doc', 'Role', [
        'Role',
        'Review Doc · Role',
      ])
    ).toBe('Review Doc · Role 2');
  });
});

describe('groupEntityPropertyDefinitions', () => {
  const definitions: EntityPropertyDefinitionChoice[] = [
    {
      id: 'role',
      displayName: 'Role',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystem: false,
      isMetadata: false,
      owner: { scope: 'team', team_id: 'team-1' },
    },
    {
      id: 'personal-note',
      displayName: 'My Note',
      valueType: 'STRING',
      isMultiSelect: false,
      isSystem: false,
      isMetadata: false,
      owner: { scope: 'user', user_id: 'user-1' },
    },
    {
      id: 'status',
      displayName: 'Status',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystem: true,
      isMetadata: false,
      owner: { scope: 'system' },
    },
    {
      id: 'db-owned',
      displayName: 'Local Col',
      valueType: 'STRING',
      isMultiSelect: false,
      isSystem: false,
      isMetadata: false,
      owner: { scope: 'database', database_id: 'db-1' },
    },
    {
      id: 'meta',
      displayName: 'Created',
      valueType: 'DATE',
      isMultiSelect: false,
      isSystem: true,
      isMetadata: true,
      owner: { scope: 'system' },
    },
    {
      id: '00000001-0000-0000-0000-000000000010',
      displayName: 'Stage',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystem: true,
      isMetadata: false,
      owner: { scope: 'system' },
    },
    {
      id: 'deal-stage',
      displayName: 'Deal Stage',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystem: false,
      isMetadata: false,
      owner: { scope: 'team', team_id: 'team-1' },
    },
  ];

  it('excludes database-owned and metadata definitions and splits custom vs system', () => {
    const grouped = groupEntityPropertyDefinitions('DOCUMENT', definitions);
    expect(grouped.custom.map((entry) => entry.id)).toEqual([
      'role',
      'personal-note',
      'deal-stage',
    ]);
    expect(grouped.system.map((entry) => entry.id)).toEqual([
      'status',
      '00000001-0000-0000-0000-000000000010',
    ]);
  });

  it('excludes frozen company deal definitions for COMPANY sources and filters by search', () => {
    const grouped = groupEntityPropertyDefinitions('COMPANY', definitions);
    expect(grouped.custom.map((entry) => entry.id)).toEqual([
      'role',
      'personal-note',
    ]);
    expect(grouped.system.map((entry) => entry.id)).toEqual(['status']);

    const searched = groupEntityPropertyDefinitions(
      'COMPANY',
      definitions,
      'stat'
    );
    expect(searched.custom).toEqual([]);
    expect(searched.system.map((entry) => entry.id)).toEqual(['status']);
  });

  it('identifies personal definitions and formats header link labels and status warnings', () => {
    expect(isPersonalPropertyDefinition(definitions[1])).toBe(true);
    expect(isPersonalPropertyDefinition(definitions[0])).toBe(false);

    const spec = column({
      id: 'spec',
      name: 'Spec Doc',
      dataType: 'ENTITY',
      specificEntityType: 'DOCUMENT',
    });
    const projected = column({
      id: 'spec-role',
      name: 'Spec Role',
      dataType: 'SELECT_STRING',
      writable: false,
      entityProperty: {
        sourceColumnId: 'spec',
        targetPropertyId: 'role',
        targetStatus: 'available',
      },
    });
    expect(entityPropertyLinkLabel(projected, [spec, projected], 'Role')).toBe(
      'Spec Doc → Role'
    );
    expect(entityPropertyLinkLabel(projected, [spec, projected])).toBe(
      'From Spec Doc'
    );
    expect(entityPropertyLinkLabel(projected, [], 'Spec Role')).toBeUndefined();
    expect(entityPropertyLinkLabel(projected, [], 'Role')).toBe('Role');
    expect(entityPropertyStatusMessage('available')).toBeUndefined();
    expect(entityPropertyStatusMessage('deleted')).toBeTruthy();
    expect(entityPropertyStatusMessage('restricted')).toBeTruthy();
  });
});
