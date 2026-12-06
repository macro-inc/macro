import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';

export const VIEWER_EMAIL = 'viewer@example.com';
export const VIEWER_ID = `macro|${VIEWER_EMAIL}`;
export const TEAM_ID = '01990000-0000-7000-8000-00000000d001';
export const TIMESTAMP = new Date(0).toISOString();

export function definition(
  id: string,
  displayName: string,
  dataType: PropertyDefinition['data_type'],
  owner: PropertyDefinition['owner'] = { scope: 'user', user_id: VIEWER_ID }
): PropertyDefinition {
  return {
    id,
    display_name: displayName,
    data_type: dataType,
    owner,
    is_multi_select: false,
    is_metadata: false,
    is_system: false,
    specific_entity_type: null,
    created_at: TIMESTAMP,
    updated_at: TIMESTAMP,
  };
}

export const EXISTING = definition('subtitle', 'Subtitle', 'STRING');
export const CATALOG = [
  EXISTING,
  definition('review-count', 'Review count', 'NUMBER'),
  definition('review-summary', 'Review summary', 'STRING'),
  definition('archived', 'Archived', 'BOOLEAN'),
];
