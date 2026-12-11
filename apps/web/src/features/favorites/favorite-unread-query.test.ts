import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import type { Favorite } from '@service-storage/generated/schemas/favorite';

type FavoriteEntityType = Favorite['entityType'];

import { describe, expect, it } from 'vitest';
import {
  favoriteEntityFields,
  favoriteUnreadSoupInput,
} from './favorite-unread-query';

const [ENTITY_ID] = recordedIds('13', 1);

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
  it.each(TYPES)(
    'a %s favorite sends the first page and input key it sent before',
    (entityType) => {
      expect(
        firstPageRecord(
          favoriteUnreadSoupInput({ entityId: ENTITY_ID, entityType })
        )
      ).toEqual(recordedFirstPage(`favorite.${entityType}`));
    }
  );

  it('reads a project favorite as the folder itself', () => {
    const favorite = { entityId: ENTITY_ID, entityType: 'project' as const };
    expect(favoriteUnreadSoupInput(favorite).filters?.projectFilter).toEqual({
      literal: { projectIdSelf: ENTITY_ID },
    });
  });

  it('selects no entity for other favorite types', () => {
    expect(
      favoriteEntityFields({ entityId: ENTITY_ID, entityType: 'chat' })
    ).toBeUndefined();
  });
});
