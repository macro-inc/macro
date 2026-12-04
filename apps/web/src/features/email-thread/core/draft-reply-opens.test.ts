import { describe, expect, it } from 'vitest';
import { type DraftOpensInput, draftOpensItself } from './draft-reply-opens';

const SEEN_AT = 1_000;

const read: DraftOpensInput = {
  flagLoading: false,
  available: true,
  origins: {
    isError: false,
    isPending: false,
    isFetching: false,
    dataUpdatedAt: SEEN_AT + 200,
  },
  origin: undefined,
  seenAt: SEEN_AT,
};

describe('a draft opening by itself on phones', () => {
  it('keeps an unopened draft written ahead of time closed', () => {
    expect(
      draftOpensItself({
        ...read,
        origin: { trigger: 'ahead', opened: false },
      })
    ).toBe(false);
  });

  it('opens a draft written ahead of time once the person has opened it', () => {
    expect(
      draftOpensItself({ ...read, origin: { trigger: 'ahead', opened: true } })
    ).toBe(true);
  });

  it('asks for another read when origins were read before the draft appeared', () => {
    expect(
      draftOpensItself({
        ...read,
        origins: { ...read.origins, dataUpdatedAt: SEEN_AT - 60_000 },
      })
    ).toBe('stale');
  });

  it('waits while origins are read again', () => {
    expect(
      draftOpensItself({
        ...read,
        origins: {
          ...read.origins,
          isFetching: true,
          dataUpdatedAt: SEEN_AT - 60_000,
        },
      })
    ).toBeUndefined();
  });

  it('opens the person’s own draft once origins read after it confirm Macro did not write it', () => {
    expect(draftOpensItself(read)).toBe(true);
  });

  it('opens every draft where Draft reply is unavailable or its origins failed', () => {
    expect(draftOpensItself({ ...read, available: false })).toBe(true);
    expect(
      draftOpensItself({
        ...read,
        origins: { ...read.origins, isError: true },
      })
    ).toBe(true);
  });
});
