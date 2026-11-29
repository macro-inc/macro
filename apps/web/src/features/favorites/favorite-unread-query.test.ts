import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type { FavoriteEntityType } from '@service-storage/generated/schemas/favoriteEntityType';
import { describe, expect, it } from 'vitest';
import {
  favoriteEntityFields,
  favoriteUnreadArgs,
  favoriteUnreadSoupInput,
} from './favorite-unread-query';

const ENTITY_ID = '00000000-0000-4000-8000-0000000000e1';

// Every favorite type: the indicator builds its input for each, and is only
// enabled for those `favoriteEntityFields` selects.
const TYPES = [
  'user',
  'chat',
  'channel',
  'channel_message',
  'document',
  'project',
  'email_thread',
  'calendar_event',
  'team',
  'call',
  'foreign_entity',
  'static_file',
  'crm_company',
  'crm_contact',
  'crm_pipeline',
  'reminder',
  'harness',
  'skill',
  'agent_session',
  'scheduled_action',
  'initiative',
  'database',
  'database_row',
  'form',
  'external_chat',
] as const satisfies readonly FavoriteEntityType[];
const _everyType: [
  Exclude<FavoriteEntityType, (typeof TYPES)[number]>,
] extends [never]
  ? true
  : never = true;

describe('favorite unread reads', () => {
  it.each(TYPES)('a %s favorite equals the REST translation', (entityType) => {
    const favorite = { entityId: ENTITY_ID, entityType };
    expect(JSON.stringify(favoriteUnreadSoupInput(favorite))).toBe(
      JSON.stringify(makeGraphqlSoupInput(favoriteUnreadArgs(favorite)))
    );
  });

  it('reads a project favorite as the folder itself', () => {
    const favorite = { entityId: ENTITY_ID, entityType: 'project' as const };
    expect(
      favoriteUnreadSoupInput(favorite).initial.filters?.projectFilter
    ).toEqual({ literal: { projectIdSelf: ENTITY_ID } });
  });

  it('selects no entity for other favorite types', () => {
    expect(
      favoriteEntityFields({ entityId: ENTITY_ID, entityType: 'chat' })
    ).toBeUndefined();
  });
});
