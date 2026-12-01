/**
 * @vitest-environment jsdom
 */
import { emailClient } from '@service-email/client';
import type { DraftReplySettings } from '@service-email/generated/schemas';
import { QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { render } from 'solid-js/web';
import { describe, expect, it, vi } from 'vitest';
import { queryClient } from '../client';
import {
  useDraftReplySettingsQuery,
  useSaveDraftReplySettingsMutation,
} from './draft-reply';
import { emailKeys } from './keys';

vi.mock('../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@service-email/client', () => ({
  emailClient: {
    getDraftReplySettings: vi.fn(),
    putDraftReplySettings: vi.fn(),
  },
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|owner@example.com',
}));

const client = vi.mocked(emailClient);
const KEY = emailKeys.draftReplySettings('macro|owner@example.com').queryKey;
const OFF: DraftReplySettings = {
  click_model: null,
  ahead_enabled: false,
  ahead_model: null,
};
const MODEL: DraftReplySettings = {
  ...OFF,
  click_model: 'anthropic/claude-sonnet-5-5',
};
const MODEL_AND_AHEAD: DraftReplySettings = { ...MODEL, ahead_enabled: true };

async function settle() {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
}

describe('saving Draft reply settings', () => {
  it('keeps a later choice on screen while an earlier save settles', async () => {
    let server = OFF;
    client.getDraftReplySettings.mockImplementation(async () => ok(server));
    let finishFirst = () => {};
    client.putDraftReplySettings
      .mockImplementationOnce(
        (settings) =>
          new Promise((resolve) => {
            finishFirst = () => {
              server = settings;
              resolve(ok(settings));
            };
          })
      )
      .mockImplementationOnce(async (settings) => {
        server = settings;
        return ok(settings);
      });
    let save!: ReturnType<typeof useSaveDraftReplySettingsMutation>;
    const Probe = () => {
      useDraftReplySettingsQuery(() => true);
      save = useSaveDraftReplySettingsMutation();
      return null;
    };
    const dispose = render(
      () => (
        <QueryClientProvider client={queryClient}>
          <Probe />
        </QueryClientProvider>
      ),
      document.createElement('div')
    );
    await vi.waitFor(() => expect(queryClient.getQueryData(KEY)).toEqual(OFF));

    save.mutate(MODEL);
    await settle();
    save.mutate(MODEL_AND_AHEAD);
    await settle();
    expect(queryClient.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);

    finishFirst();
    await settle();
    expect(queryClient.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);
    expect(client.putDraftReplySettings).toHaveBeenLastCalledWith(
      MODEL_AND_AHEAD
    );
    await vi.waitFor(() =>
      expect(client.getDraftReplySettings).toHaveBeenCalledTimes(2)
    );
    expect(queryClient.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);
    dispose();
  });

  it('goes back to the stored settings when every queued save fails', async () => {
    queryClient.clear();
    client.getDraftReplySettings.mockReset();
    client.putDraftReplySettings.mockReset();
    client.getDraftReplySettings.mockResolvedValueOnce(ok(OFF));
    const failure = err([{ code: 'SERVER_ERROR' as const, message: 'failed' }]);
    let failFirst = () => {};
    client.putDraftReplySettings
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            failFirst = () => resolve(failure);
          })
      )
      .mockResolvedValueOnce(failure);
    // The read after the last save fails too: only the rollback is left.
    client.getDraftReplySettings.mockResolvedValue(failure);
    let save!: ReturnType<typeof useSaveDraftReplySettingsMutation>;
    const Probe = () => {
      useDraftReplySettingsQuery(() => true);
      save = useSaveDraftReplySettingsMutation();
      return null;
    };
    const dispose = render(
      () => (
        <QueryClientProvider client={queryClient}>
          <Probe />
        </QueryClientProvider>
      ),
      document.createElement('div')
    );
    await vi.waitFor(() => expect(queryClient.getQueryData(KEY)).toEqual(OFF));

    save.mutate(MODEL);
    await settle();
    save.mutate(MODEL_AND_AHEAD);
    await settle();
    failFirst();
    await settle();
    await vi.waitFor(() =>
      expect(client.putDraftReplySettings).toHaveBeenCalledTimes(2)
    );
    await settle();

    expect(queryClient.getQueryData(KEY)).toEqual(OFF);
    dispose();
  });
});
