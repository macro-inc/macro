import type { OpenSplitResult } from '@components/app/split-layout/layoutManager';
import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  mutateAsync: vi.fn(),
  failure: vi.fn(),
  alert: vi.fn(),
}));
vi.mock('@queries/channel/get-or-create-dm', () => ({
  useGetOrCreateDirectMessageMutation: () => ({
    mutateAsync: state.mutateAsync,
    isPending: false,
  }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: state.failure, alert: state.alert },
}));

import { createOpenAgentDm } from './open-agent-dm';

function setup(currentId = 'agents') {
  // Anything but `reused` from another pane: the DM simply shows.
  const openWithSplit = vi.fn(
    (): OpenSplitResult => ({ status: 'unavailable' })
  );
  const dm = createRoot(() =>
    createOpenAgentDm({
      layout: { openWithSplit },
      currentId: () => currentId,
    })
  );
  return { dm, openWithSplit };
}

describe('createOpenAgentDm', () => {
  beforeEach(() => {
    state.mutateAsync.mockReset();
    state.failure.mockReset();
    state.alert.mockReset();
  });

  it('finds or creates the DM with the bot and opens it in the workspace', async () => {
    state.mutateAsync.mockResolvedValue({ channel_id: 'channel-1' });
    const { dm, openWithSplit } = setup();

    dm.open('scout');

    await vi.waitFor(() => expect(openWithSplit).toHaveBeenCalled());
    expect(state.mutateAsync).toHaveBeenCalledWith({
      recipient_id: 'bot|scout',
    });
    expect(openWithSplit).toHaveBeenCalledWith(
      { type: 'component', id: 'agents-session~agent-dms~channel-1' },
      { referredFrom: 'agents' }
    );
    expect(dm.focusRequest()).toBe(1);
  });

  it('asks for focus again without navigating when the DM is already shown', async () => {
    state.mutateAsync.mockResolvedValue({ channel_id: 'channel-1' });
    const { dm, openWithSplit } = setup('agents-session~agent-dms~channel-1');

    dm.open('scout');

    await vi.waitFor(() => expect(dm.focusRequest()).toBe(1));
    expect(openWithSplit).not.toHaveBeenCalled();
  });

  it('shows only the agent asked for last when answers arrive out of order', async () => {
    const first = Promise.withResolvers<{ channel_id: string }>();
    const second = Promise.withResolvers<{ channel_id: string }>();
    state.mutateAsync
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const { dm, openWithSplit } = setup();

    dm.open('scout');
    dm.open('writer');
    second.resolve({ channel_id: 'writer-channel' });
    first.resolve({ channel_id: 'scout-channel' });

    await vi.waitFor(() => expect(openWithSplit).toHaveBeenCalled());
    await first.promise;
    expect(openWithSplit).toHaveBeenCalledTimes(1);
    expect(openWithSplit.mock.calls[0]).toEqual([
      { type: 'component', id: 'agents-session~agent-dms~writer-channel' },
      { referredFrom: 'agents' },
    ]);
  });

  it('says so and opens nothing when the DM cannot be opened', async () => {
    state.mutateAsync.mockRejectedValue(new Error('nope'));
    const { dm, openWithSplit } = setup();

    dm.open('scout');

    await vi.waitFor(() =>
      expect(state.failure).toHaveBeenCalledWith(
        'Could not open this conversation. Please try again.'
      )
    );
    expect(openWithSplit).not.toHaveBeenCalled();
  });
});
