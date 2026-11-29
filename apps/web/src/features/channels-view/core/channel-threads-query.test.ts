import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it } from 'vitest';
import { channelThreadsSoupInput } from './channel-threads-query';

const USER = 'macro|user@example.com';
const CHANNEL = '00000000-0000-4000-8000-0000000000c1';
const NIL = { literal: { id: '00000000-0000-0000-0000-000000000000' } };

// Threads the user takes part in, minus their roots nobody has replied to.
const INVOLVED = {
  and: {
    left: { literal: { participant: USER } },
    right: {
      not: {
        and: {
          left: { literal: { rootSender: USER } },
          right: { literal: { hasReplies: false } },
        },
      },
    },
  },
};

describe('channelThreadsSoupInput', () => {
  it('sends the first pages it sent before', () => {
    expect(firstPageRecord(channelThreadsSoupInput(USER, CHANNEL))).toEqual(
      recordedFirstPage('channels.threads.channel')
    );
    expect(firstPageRecord(channelThreadsSoupInput(USER, undefined))).toEqual(
      recordedFirstPage('channels.threads.all')
    );
    expect(
      firstPageRecord(channelThreadsSoupInput(USER, undefined, 100))
    ).toEqual(recordedFirstPage('channels.thread-channels'));
  });

  it('scopes threads to the selected conversation and the user', () => {
    const input = channelThreadsSoupInput(USER, CHANNEL);
    expect(input.sortMethod).toBe('UPDATED_AT');
    expect(input.limit).toBe(20);
    // The backend takes one UUID per channelId literal, not a list.
    expect(input.filters?.channelThreadFilter).toEqual({
      and: { left: { literal: { channelId: CHANNEL } }, right: INVOLVED },
    });
  });

  it('drops only unanswered roots from the user’s threads when unfiltered', () => {
    const { filters } = channelThreadsSoupInput(USER, undefined);
    expect(filters?.channelThreadFilter).toEqual(INVOLVED);
    // Every other entity type is excluded.
    expect(filters?.documentFilter).toEqual(NIL);
    expect(filters?.channelFilter).toEqual({
      literal: { channelId: '00000000-0000-0000-0000-000000000000' },
    });
  });
});
