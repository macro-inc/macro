import { emailClient } from '@service-email/client';
import type { DraftReplySettings } from '@service-email/generated/schemas';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { saveDraftReplySettingsOptions } from './draft-reply';
import { emailKeys } from './keys';

vi.mock('@service-email/client', () => ({
  emailClient: { putDraftReplySettings: vi.fn() },
}));

const put = vi.mocked(emailClient.putDraftReplySettings);
const USER = 'macro|owner@example.com';
const KEY = emailKeys.draftReplySettings(USER).queryKey;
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
const FAILURE = err([{ code: 'SERVER_ERROR' as const, message: 'failed' }]);

type PutResult = Awaited<ReturnType<typeof emailClient.putDraftReplySettings>>;

/** A put that answers only when the test says so. */
function heldPut() {
  const held = Promise.withResolvers<PutResult>();
  put.mockImplementationOnce(() => held.promise);
  return held;
}

/** One view's queued saves over `client`, as the settings rows make them. */
function settingsSaves(client: QueryClient) {
  const options = saveDraftReplySettingsOptions(client, USER, {
    confirmed: undefined,
  });
  return (settings: DraftReplySettings) =>
    client.getMutationCache().build(client, options).execute(settings);
}

afterEach(() => {
  put.mockReset();
});

describe('saving Draft reply settings', () => {
  it('keeps a later choice on screen while an earlier save settles', async () => {
    const client = new QueryClient();
    client.setQueryData(KEY, OFF);
    const first = heldPut();
    const second = heldPut();
    const save = settingsSaves(client);

    const firstSave = save(MODEL);
    await vi.waitFor(() => expect(client.getQueryData(KEY)).toEqual(MODEL));
    const secondSave = save(MODEL_AND_AHEAD);
    await vi.waitFor(() =>
      expect(client.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD)
    );

    first.resolve(ok(MODEL));
    await firstSave;
    expect(client.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);
    expect(client.getQueryState(KEY)?.isInvalidated).toBe(false);

    second.resolve(ok(MODEL_AND_AHEAD));
    await secondSave;
    expect(put).toHaveBeenLastCalledWith(MODEL_AND_AHEAD);
    expect(client.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);
    expect(client.getQueryState(KEY)?.isInvalidated).toBe(true);
  });

  it('goes back to the stored settings when every queued save fails', async () => {
    const client = new QueryClient();
    client.setQueryData(KEY, OFF);
    const first = heldPut();
    put.mockResolvedValueOnce(FAILURE);
    const save = settingsSaves(client);

    const firstSave = save(MODEL);
    await vi.waitFor(() => expect(client.getQueryData(KEY)).toEqual(MODEL));
    const secondSave = save(MODEL_AND_AHEAD);
    await vi.waitFor(() =>
      expect(client.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD)
    );

    first.resolve(FAILURE);
    await expect(firstSave).rejects.toThrow();
    expect(client.getQueryData(KEY)).toEqual(MODEL_AND_AHEAD);

    await expect(secondSave).rejects.toThrow();
    expect(put).toHaveBeenCalledTimes(2);
    expect(client.getQueryData(KEY)).toEqual(OFF);
  });
});
