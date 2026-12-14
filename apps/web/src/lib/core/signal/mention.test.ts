import { onlineManager, QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const storage = vi.hoisted(() => ({
  createEntityMention: vi.fn(),
  deleteEntityMention: vi.fn(),
}));
vi.mock('@service-storage/client', () => ({ storageServiceClient: storage }));

import { recordMention, untrackMention } from './mention';

type Written = { id: string };

/** A create whose response the test releases. */
function heldCreate() {
  let respond!: (id: string) => void;
  storage.createEntityMention.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        respond = (id) => resolve(ok<Written>({ id }));
      })
  );
  return (id: string) => respond(id);
}

describe('recording a mention', () => {
  let client: QueryClient;

  beforeEach(() => {
    client = new QueryClient();
    storage.createEntityMention.mockReset();
    storage.deleteEntityMention.mockReset();
    storage.deleteEntityMention.mockResolvedValue(ok({}));
  });

  afterEach(() => {
    onlineManager.setOnline(true);
    vi.useRealTimers();
  });

  it('returns the mention id before the write completes, and writes under it', async () => {
    const respond = heldCreate();
    const id = recordMention('doc-1', 'document', 'doc-2', client);
    expect(id).toEqual(expect.any(String));
    await vi.waitFor(() =>
      expect(storage.createEntityMention).toHaveBeenCalledExactlyOnceWith({
        id,
        source_entity_type: 'document',
        source_entity_id: 'doc-1',
        entity_type: 'document',
        entity_id: 'doc-2',
      })
    );
    respond(id ?? '');
  });

  it('holds the write while offline and sends it when the device reconnects', async () => {
    onlineManager.setOnline(false);
    storage.createEntityMention.mockImplementation(async (body: Written) =>
      ok({ id: body.id })
    );
    const id = recordMention('doc-1', 'document', 'doc-2', client);
    expect(id).toEqual(expect.any(String));
    await Promise.resolve();
    expect(storage.createEntityMention).not.toHaveBeenCalled();

    onlineManager.setOnline(true);
    await vi.waitFor(() =>
      expect(storage.createEntityMention).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({ id })
      )
    );
  });

  it('retries a network failure with the same id', async () => {
    vi.useFakeTimers();
    storage.createEntityMention
      .mockResolvedValueOnce(
        err([{ code: 'NETWORK_ERROR', message: 'Network error occurred' }])
      )
      .mockImplementation(async (body: Written) => ok({ id: body.id }));
    const id = recordMention('doc-1', 'document', 'doc-2', client);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(storage.createEntityMention).toHaveBeenCalledTimes(2);
    expect(
      storage.createEntityMention.mock.calls.map(([body]) => body.id)
    ).toEqual([id, id]);
  });

  it('does not retry a refused write', async () => {
    vi.useFakeTimers();
    storage.createEntityMention.mockResolvedValue(
      err([{ code: 'FORBIDDEN', message: 'Forbidden' }])
    );
    recordMention('doc-1', 'document', 'doc-2', client);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(storage.createEntityMention).toHaveBeenCalledTimes(1);
  });

  it('removes a mention still being written once the write lands', async () => {
    const respond = heldCreate();
    const id = recordMention('doc-1', 'document', 'doc-2', client) ?? '';
    const removing = untrackMention(id, 'document');
    await vi.waitFor(() =>
      expect(storage.createEntityMention).toHaveBeenCalled()
    );
    expect(storage.deleteEntityMention).not.toHaveBeenCalled();

    respond(id);
    await removing;
    expect(storage.deleteEntityMention).toHaveBeenCalledExactlyOnceWith({
      mention_id: id,
    });
  });

  it('removes the id the server stored when it chose its own', async () => {
    const respond = heldCreate();
    const id = recordMention('doc-1', 'document', 'doc-2', client) ?? '';
    await vi.waitFor(() =>
      expect(storage.createEntityMention).toHaveBeenCalled()
    );
    respond('server-chosen');
    await untrackMention(id, 'document');
    expect(storage.deleteEntityMention).toHaveBeenCalledExactlyOnceWith({
      mention_id: 'server-chosen',
    });
  });
});
