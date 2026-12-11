import { ok } from 'neverthrow';
import { expect, it, vi } from 'vitest';

const getBatchChannelPreviews = vi.hoisted(() => vi.fn());

vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getBatchChannelPreviews },
  dssFetch: vi.fn(),
}));

import { shareChannelNamesQueryOptions } from './share-permissions';

it('asks for channel names in batches the preview route accepts', async () => {
  const channelIds = Array.from(
    { length: 250 },
    (_, index) => `channel-${index}`
  );
  getBatchChannelPreviews.mockImplementation(
    async ({ channel_ids }: { channel_ids: string[] }) =>
      ok({
        previews: channel_ids.map((channel_id) => ({
          type: 'no_access',
          channel_id,
        })),
      })
  );

  const queryFn = shareChannelNamesQueryOptions(channelIds).queryFn;
  if (typeof queryFn !== 'function') throw new Error('expected a queryFn');
  const result = await queryFn({} as never);

  const sizes = getBatchChannelPreviews.mock.calls.map(
    ([request]) => request.channel_ids.length
  );
  expect(sizes).toEqual([100, 100, 50]);
  expect(result.previews.map((preview) => preview.channel_id)).toEqual(
    channelIds
  );
});
