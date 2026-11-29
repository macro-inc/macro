import { NIL_UUID } from '@app/features/soup/filters';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it } from 'vitest';
import {
  buildChannelCallsSearchRequest,
  channelCallsSoupInput,
} from './channel-calls-query';

const CHANNEL_ID = 'channel-1';

describe('channelCallsSoupInput', () => {
  it('sends the first page it sent before', () => {
    expect(
      firstPageRecord(
        channelCallsSoupInput('00000000-0000-4000-8000-0000000000c1')
      )
    ).toEqual(recordedFirstPage('channels.calls'));
  });

  it('lists calls newest first', () => {
    const { limit, sortMethod, sortDirection } =
      channelCallsSoupInput(CHANNEL_ID);
    expect({ limit, sortMethod, sortDirection }).toEqual({
      limit: 100,
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
    });
  });

  it('scopes calls to the channel and confines every other entity target', () => {
    const { filters } = channelCallsSoupInput(CHANNEL_ID);
    const nil = (field: string) => ({ literal: { [field]: NIL_UUID } });

    expect(filters?.callFilter).toEqual({
      literal: { channelId: CHANNEL_ID },
    });
    expect(filters?.documentFilter).toEqual(nil('id'));
    expect(filters?.emailFilter).toEqual({ tree: nil('threadId') });
    expect(filters?.channelFilter).toEqual(nil('channelId'));
    expect(filters?.channelThreadFilter).toEqual(nil('channelId'));
    expect(filters?.chatFilter).toEqual(nil('chatId'));
    expect(filters?.projectFilter).toEqual(nil('projectId'));
    expect(filters?.calendarEventFilter).toEqual(nil('id'));
    expect(filters?.foreignEntityFilter).toEqual(nil('id'));
    expect(filters?.crmCompanyFilter).toEqual(nil('id'));
    expect(filters?.agentSessionFilter).toEqual(nil('id'));
  });
});

describe('buildChannelCallsSearchRequest', () => {
  it('searches call names and transcripts in this channel only', () => {
    const { body } = buildChannelCallsSearchRequest(CHANNEL_ID, {
      query: 'standup',
      matchType: 'partial',
    });

    expect(body.query).toBe('standup');
    expect(body.match_type).toBe('partial');
    expect(body.search_on).toBe('name_content');
    expect(body.filters?.call_filters).toEqual({ channel_ids: [CHANNEL_ID] });
    expect(body.filters?.document_filters).toEqual({
      document_ids: [NIL_UUID],
    });
    expect(body.filters?.email_filters).toEqual({
      email_thread_ids: [NIL_UUID],
    });
    expect(body.filters?.channel_filters).toEqual({
      channel_ids: [NIL_UUID],
    });
  });
});
