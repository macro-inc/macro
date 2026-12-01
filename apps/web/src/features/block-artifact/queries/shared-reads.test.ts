import { ThrownResultError } from '@core/util/result';
import { SHARED_READ_TOO_LARGE } from '@service-storage/artifacts';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { describe, expect, it } from 'vitest';
import {
  isSharedReadTooLarge,
  readsHeldOnPublicLink,
  sharesData,
  waitingCount,
} from './shared-reads';

function read(
  name: string,
  status: SharedReadResponse['status'],
  grantedQueryId: string | null
): SharedReadResponse {
  return {
    name,
    status,
    declaredQueryId: 'query-1',
    grantedQueryId,
    frozen: null,
    currentOnPublicLink: null,
    approvedAt: null,
    databaseName: null,
    rowCount: null,
    refreshedAt: null,
  };
}

function overview(
  callerIsOwner: boolean,
  reads: SharedReadResponse[]
): SharedReadsResponse {
  return {
    owner: { userId: 'macro|ava@example.com', name: 'Ava' },
    callerIsOwner,
    audience: 3,
    reads,
  };
}

const reads = [
  read('quotas', 'waiting', null),
  read('deals', 'changed', 'query-0'),
  read('targets', 'approved', 'query-2'),
];

describe('shared reads', () => {
  it('counts reads waiting for the owner, and only for the owner', () => {
    expect(waitingCount(overview(true, reads))).toBe(2);
    expect(waitingCount(overview(false, reads))).toBe(0);
    expect(waitingCount(undefined)).toBe(0);
  });

  it('shares data once any read is approved', () => {
    expect(sharesData(overview(false, reads))).toBe(true);
    expect(sharesData(overview(false, [read('quotas', 'waiting', null)]))).toBe(
      false
    );
  });
});

describe('isSharedReadTooLarge', () => {
  it('tells a too-large answer from any other refusal', () => {
    expect(
      isSharedReadTooLarge(
        new ThrownResultError([
          { code: 'HTTP_ERROR', message: SHARED_READ_TOO_LARGE },
        ])
      )
    ).toBe(true);
    expect(
      isSharedReadTooLarge(
        new ThrownResultError([{ code: 'FORBIDDEN', message: 'Forbidden' }])
      )
    ).toBe(false);
    expect(isSharedReadTooLarge(new Error(SHARED_READ_TOO_LARGE))).toBe(false);
  });
});

describe('readsHeldOnPublicLink', () => {
  it('holds only approved reads kept up to date and not kept current there', () => {
    const frozen = { ...read('frozen', 'approved', 'query-2'), frozen: true };
    const current = {
      ...read('current', 'approved', 'query-4'),
      currentOnPublicLink: true,
    };
    expect(
      readsHeldOnPublicLink([
        read('live', 'approved', 'query-1'),
        frozen,
        current,
        read('changed', 'changed', 'query-3'),
        read('waiting', 'waiting', null),
      ])
    ).toEqual([{ name: 'live', savedQueryId: 'query-1' }]);
  });
});
