import { NOOP_SPAN } from '@macro-inc/observability';
import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ItemAccessChange } from '../core/bulk-access';
import { applyItemAccessChange } from './item-access';

const { updateEntitySharePolicy } = vi.hoisted(() => ({
  updateEntitySharePolicy: vi.fn(),
}));

vi.mock('@queries/storage/entity-mutations', () => ({
  updateEntitySharePolicy,
}));

const CHANNELS = Array.from({ length: 250 }, (_, i) => `channel-${i}`);

function documentChange(change: Partial<ItemAccessChange>): ItemAccessChange {
  return {
    item: { kind: 'document', id: 'doc' },
    name: 'Doc',
    channels: [],
    people: [],
    linkOff: false,
    teamOff: false,
    ...change,
  };
}

function sentChannelCounts() {
  return updateEntitySharePolicy.mock.calls.map(
    ([, , request]) => request.channelSharePermissions?.length ?? 0
  );
}

describe('applyItemAccessChange', () => {
  beforeEach(() => {
    updateEntitySharePolicy.mockReset();
    vi.spyOn(console, 'error').mockImplementation(() => {});
  });

  it('removes channels 100 per request, turning the link off in the first', async () => {
    updateEntitySharePolicy.mockResolvedValue(ok(undefined));

    const result = await applyItemAccessChange(
      documentChange({ channels: CHANNELS, linkOff: true }),
      NOOP_SPAN
    );

    expect(result.isOk()).toBe(true);
    expect(sentChannelCounts()).toEqual([100, 100, 50]);
    const [first, ...rest] = updateEntitySharePolicy.mock.calls.map(
      ([, , request]) => request
    );
    expect(first).toMatchObject({
      linkShare: null,
      linkShareAccessLevel: null,
    });
    for (const request of rest) expect(request).not.toHaveProperty('linkShare');
    expect(
      updateEntitySharePolicy.mock.calls.flatMap(([, , request]) =>
        request.channelSharePermissions.map(
          ({ channelId }: { channelId: string }) => channelId
        )
      )
    ).toEqual(CHANNELS);
  });

  it('stops at the first refused request and reports the item as not allowed', async () => {
    updateEntitySharePolicy
      .mockResolvedValueOnce(ok(undefined))
      .mockResolvedValueOnce(err([{ code: 'UNAUTHORIZED', message: 'no' }]));

    const result = await applyItemAccessChange(
      documentChange({ channels: CHANNELS }),
      NOOP_SPAN
    );

    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'not-allowed' });
    expect(sentChannelCounts()).toEqual([100, 100]);
  });

  it('fails an item it has no writer for without sending anything', async () => {
    const result = await applyItemAccessChange(
      documentChange({ item: { kind: 'foreign', id: 'x' }, people: ['u'] }),
      NOOP_SPAN
    );

    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'failed' });
    expect(updateEntitySharePolicy).not.toHaveBeenCalled();
  });
});
