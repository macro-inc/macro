import { NOOP_SPAN } from '@macro-inc/observability';
import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ItemAccessChange } from '../core/bulk-access';
import { applyItemAccessChange } from './item-access';

const { updateEntitySharePolicy, grants, setGrant } = vi.hoisted(() => ({
  updateEntitySharePolicy: vi.fn(),
  grants: vi.fn(),
  setGrant: vi.fn(),
}));

vi.mock('@queries/storage/entity-mutations', () => ({
  updateEntitySharePolicy,
}));

vi.mock('@queries/access-requests/requests', () => ({
  accessRequestsClient: { grants, setGrant },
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
    grants.mockReset().mockResolvedValue(ok([]));
    setGrant.mockReset().mockResolvedValue(ok(undefined));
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

  it('stops at the first refused request and says the item changed in part', async () => {
    updateEntitySharePolicy
      .mockResolvedValueOnce(ok(undefined))
      .mockResolvedValueOnce(err([{ code: 'UNAUTHORIZED', message: 'no' }]));

    const result = await applyItemAccessChange(
      documentChange({ channels: CHANNELS }),
      NOOP_SPAN
    );

    // The first request went through, so the item changed in part.
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'not-allowed',
      partly: true,
    });
    expect(sentChannelCounts()).toEqual([100, 100]);
  });

  it('leaves a document alone when someone was added since its link-off was planned', async () => {
    updateEntitySharePolicy.mockResolvedValue(ok(undefined));
    grants.mockResolvedValue(
      ok([
        { userId: 'macro|guest@example.com', accessLevel: 'view' },
        { userId: 'macro|added@example.com', accessLevel: 'edit' },
      ])
    );

    const result = await applyItemAccessChange(
      documentChange({ people: ['macro|guest@example.com'], linkOff: true }),
      NOOP_SPAN
    );

    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'changed' });
    expect(updateEntitySharePolicy).not.toHaveBeenCalled();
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
