import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it } from 'vitest';
import { UNJOINED_TEAM_CHANNELS_INPUT } from './components/rail/next/channel-discovery-source';
import { UNREAD_CHANNELS_INPUT } from './components/rail/next/collapsed-unread-channels';
import { channelsSoupInput } from './queries';

const SCOPES = [
  'recents',
  'team_channels',
  'channels',
  'direct_messages',
  'search',
] as const;
const SORTS = [undefined, 'viewed_at', 'updated_at', 'created_at'] as const;

describe('channel list inputs', () => {
  it('send the first page and input key each list sent before', () => {
    for (const scope of SCOPES)
      for (const sort of SORTS)
        expect(
          firstPageRecord(channelsSoupInput(scope, sort), 'channel-list'),
          `${scope} ${sort}`
        ).toEqual(
          recordedFirstPage(`channels.list.${scope}.${sort ?? 'default'}`)
        );
    expect(firstPageRecord(UNREAD_CHANNELS_INPUT, 'channel-list')).toEqual(
      recordedFirstPage('channels.collapsed-unread')
    );
    expect(firstPageRecord(UNJOINED_TEAM_CHANNELS_INPUT)).toEqual(
      recordedFirstPage('channels.discovery')
    );
  });

  it('read a built-in list A to Z when sorted by name', () => {
    for (const scope of SCOPES) {
      const input = channelsSoupInput(scope, 'name');
      expect(input.sortMethod, scope).toBe('NAME');
      expect(input.sortDirection, scope).toBe('ASC');
      expect(input.filters, scope).toEqual(
        channelsSoupInput(scope, 'updated_at').filters
      );
    }
  });
});
