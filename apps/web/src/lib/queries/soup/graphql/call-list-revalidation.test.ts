import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  inputCanIncludeCalls,
  revalidateCallListsForSoupUpdates,
} from './call-list-revalidation';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

/** A mounted list's registered input. */
const list = (filters: object) => ({ initial: { filters } });
const callId = (id: string) => ({ literal: { callId: id } });
const missed = { literal: { status: 'MISSED' } };

function updated(typename: string, id = crypto.randomUUID()): SoupPatch {
  return {
    __typename: 'SoupUpdated',
    item: { __typename: typename, id },
  } as unknown as SoupPatch;
}

function registerList(
  input: unknown,
  maintained = false,
  shown: readonly string[] = []
) {
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => input,
      cacheMaintained: () => maintained,
      holds: (key) => shown.includes(key),
    })
  );
  return refresh;
}

describe('inputCanIncludeCalls', () => {
  it('includes lists that leave calls unfiltered or filter them by status', () => {
    expect(
      inputCanIncludeCalls(
        list({ documentFilter: { literal: { id: NIL_UUID } } })
      )
    ).toBe(true);
    expect(inputCanIncludeCalls(list({ callFilter: missed }))).toBe(true);
  });

  it('excludes lists whose call filter provably selects nothing', () => {
    expect(inputCanIncludeCalls(list({ callFilter: callId(NIL_UUID) }))).toBe(
      false
    );
    expect(
      inputCanIncludeCalls(
        list({ callFilter: { and: { left: missed, right: callId(NIL_UUID) } } })
      )
    ).toBe(false);
  });

  it('keeps negated or OR-ed exclusions refreshable', () => {
    expect(
      inputCanIncludeCalls(list({ callFilter: { not: callId(NIL_UUID) } }))
    ).toBe(true);
    expect(
      inputCanIncludeCalls(
        list({ callFilter: { or: { left: callId(NIL_UUID), right: missed } } })
      )
    ).toBe(true);
  });

  it('skips readers without a list input', () => {
    expect(inputCanIncludeCalls(undefined)).toBe(false);
  });
});

describe('revalidateCallListsForSoupUpdates', () => {
  it('refreshes only mounted lists that can contain a newly updated call', async () => {
    const callsList = registerList(
      list({ documentFilter: { literal: { id: NIL_UUID } } })
    );
    const documentsList = registerList(list({ callFilter: callId(NIL_UUID) }));
    const maintainedCalls = registerList(list({}), true);

    await revalidateCallListsForSoupUpdates([updated('GraphqlSoupCall')]);

    expect(callsList).toHaveBeenCalledTimes(1);
    expect(documentsList).not.toHaveBeenCalled();
    expect(maintainedCalls).not.toHaveBeenCalled();
  });

  it('ignores patches that carry no call update', async () => {
    const callsList = registerList(list({}));
    await revalidateCallListsForSoupUpdates([
      updated('GraphqlSoupDocument'),
      {
        __typename: 'GraphqlCacheDeletion',
        graphqlTypeName: 'GraphqlSoupDocument',
        entityId: crypto.randomUUID(),
      },
    ]);

    expect(callsList).not.toHaveBeenCalled();
  });

  it('reconciles call removals in unmaintained lists', async () => {
    const callsList = registerList(list({}));

    await revalidateCallListsForSoupUpdates([
      {
        __typename: 'GraphqlCacheDeletion',
        graphqlTypeName: 'GraphqlSoupCall',
        entityId: crypto.randomUUID(),
      },
    ]);

    expect(callsList).toHaveBeenCalledOnce();
  });
});

describe('revalidateCallListsForSoupUpdates once the cache took the patch', () => {
  const CALL = '00000000-0000-7000-8000-0000000000c1';
  const shown = [`GraphqlSoupCall:${CALL}`];

  it('reads nothing for an update to a call every list already shows', async () => {
    const mixedList = registerList(list({}), false, shown);
    await revalidateCallListsForSoupUpdates(
      [updated('GraphqlSoupCall', CALL), updated('GraphqlSoupCall', CALL)],
      true
    );
    expect(mixedList).not.toHaveBeenCalled();
  });

  it('reads a list again for a call it does not show yet', async () => {
    const mixedList = registerList(list({}), false, shown);
    await revalidateCallListsForSoupUpdates(
      [updated('GraphqlSoupCall', CALL), updated('GraphqlSoupCall')],
      true
    );
    expect(mixedList).toHaveBeenCalledOnce();
  });

  it('reads a list that filters calls by their fields again for any update', async () => {
    const missedCalls = registerList(
      list({ callFilter: missed }),
      false,
      shown
    );
    await revalidateCallListsForSoupUpdates(
      [updated('GraphqlSoupCall', CALL)],
      true
    );
    expect(missedCalls).toHaveBeenCalledOnce();
  });

  it('reads a list again for a removed call it shows', async () => {
    const mixedList = registerList(list({}), false, shown);
    await revalidateCallListsForSoupUpdates(
      [
        {
          __typename: 'GraphqlCacheDeletion',
          graphqlTypeName: 'GraphqlSoupCall',
          entityId: CALL,
        },
      ],
      true
    );
    expect(mixedList).toHaveBeenCalledOnce();
  });

  it('reads a list showing the call again when the cache did not take the patch', async () => {
    const mixedList = registerList(list({}), false, shown);
    await revalidateCallListsForSoupUpdates([updated('GraphqlSoupCall', CALL)]);
    expect(mixedList).toHaveBeenCalledOnce();
  });
});
