import { describe, expect, it } from 'vitest';
import { harnessListing } from './harness-listing';

const OPENED_AT = 1_000;

describe('harnessListing', () => {
  it('knows nothing while the list loads, so the view shows no deleted state yet', () => {
    expect(
      harnessListing(
        {
          isPending: true,
          data: undefined,
          dataUpdatedAt: 0,
          errorUpdatedAt: 0,
        },
        'harness-1',
        OPENED_AT
      )
    ).toBe('unknown');
  });

  it('calls a computer deleted only when a list fetched since the view opened lacks it', () => {
    const others = [{ id: 'harness-2' }, { id: 'harness-3' }];
    // Cached before the view opened: it may predate a new computer.
    expect(
      harnessListing(
        {
          isPending: false,
          data: others,
          dataUpdatedAt: 900,
          errorUpdatedAt: 0,
        },
        'harness-1',
        OPENED_AT
      )
    ).toBe('unknown');
    expect(
      harnessListing(
        {
          isPending: false,
          data: others,
          dataUpdatedAt: 1_200,
          errorUpdatedAt: 0,
        },
        'harness-1',
        OPENED_AT
      )
    ).toBe('deleted');
    expect(
      harnessListing(
        {
          isPending: false,
          data: [{ id: 'harness-1' }, ...others],
          dataUpdatedAt: 900,
          errorUpdatedAt: 0,
        },
        'harness-1',
        OPENED_AT
      )
    ).toBe('listed');
  });

  it('leaves it to the ticket when asking the list again failed', () => {
    expect(
      harnessListing(
        {
          isPending: false,
          data: [{ id: 'harness-2' }],
          dataUpdatedAt: 900,
          errorUpdatedAt: 1_200,
        },
        'harness-1',
        OPENED_AT
      )
    ).toBe('unavailable');
  });
});
