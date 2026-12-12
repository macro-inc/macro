// @vitest-environment node
import type { ColumnDetail } from '@service-storage/generated/schemas/columnDetail';
import { describe, expect, it } from 'vitest';
import { toViewColumn } from './column-detail';

function entityPropertyDetail(
  status: ColumnDetail['entity_property_status']
): ColumnDetail {
  return {
    column: {
      id: 'col-role',
      table_id: 'table-1',
      property_definition_id: 'placeholder-def',
      position: 'b',
      display_name: 'Spec Role',
      infer_type: false,
      config: {
        kind: 'entity_property',
        source_column_id: 'col-spec',
        target: { kind: 'property', propertyId: 'role-def' },
      },
    },
    definition: {
      definition: {
        id: 'placeholder-def',
        owner: { scope: 'database', database_id: 'db-1' },
        display_name: 'Spec Role',
        data_type: status === 'available' ? 'SELECT_STRING' : 'STRING',
        is_multi_select: false,
        specific_entity_type: null,
        is_system: false,
        is_metadata: false,
        created_at: '2026-01-01T00:00:00Z',
        updated_at: '2026-01-01T00:00:00Z',
      },
      property_options:
        status === 'available'
          ? [
              {
                id: 'opt-1',
                property_definition_id: 'role-def',
                display_order: 0,
                value: { type: 'string', value: 'Reviewer' },
                color: '#3b82f6',
                created_at: '2026-01-01T00:00:00Z',
                updated_at: '2026-01-01T00:00:00Z',
              },
            ]
          : [],
    },
    entity_property_status: status,
    ...(status === 'available' ? { entity_property_target_name: 'Role' } : {}),
    shared_outside_database: false,
    sql_name: '"Spec Role"',
    writable: false,
  };
}

describe('toViewColumn', () => {
  it('maps available entity-property columns as read-only with live options and link metadata', () => {
    const view = toViewColumn(entityPropertyDetail('available'));
    expect(view.writable).toBe(false);
    expect(view.name).toBe('Spec Role');
    expect(view.dataType).toBe('SELECT_STRING');
    expect(view.options).toEqual([
      { id: 'opt-1', label: 'Reviewer', color: '#3b82f6' },
    ]);
    expect(view.entityProperty).toEqual({
      sourceColumnId: 'col-spec',
      targetPropertyId: 'role-def',
      targetStatus: 'available',
      targetPropertyName: 'Role',
    });
  });

  it('omits targetPropertyName and preserves restricted/deleted status when degraded', () => {
    const restricted = toViewColumn(entityPropertyDetail('restricted'));
    expect(restricted.writable).toBe(false);
    expect(restricted.options).toEqual([]);
    expect(restricted.entityProperty).toEqual({
      sourceColumnId: 'col-spec',
      targetPropertyId: 'role-def',
      targetStatus: 'restricted',
    });

    const deleted = toViewColumn(entityPropertyDetail('deleted'));
    expect(deleted.entityProperty).toEqual({
      sourceColumnId: 'col-spec',
      targetPropertyId: 'role-def',
      targetStatus: 'deleted',
    });
  });
});
