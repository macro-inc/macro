import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const servedSharedRead = vi.fn();
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { artifacts: { servedSharedRead } },
}));

const { fetchPreviewSharedRead } = await import('./runtime');

describe('fetchPreviewSharedRead', () => {
  beforeEach(() => servedSharedRead.mockReset());

  it('answers the stored answer as the page would get it', async () => {
    const answer = { result: { rows: [] }, frozen: true };
    servedSharedRead.mockResolvedValue(ok(answer));
    const response = await fetchPreviewSharedRead('doc', 'quotas');
    expect(servedSharedRead).toHaveBeenCalledWith('doc', 'quotas');
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual(answer);
  });

  it('passes on a refusal with its status and code', async () => {
    servedSharedRead.mockResolvedValue(
      err([
        {
          code: 'CONFLICT',
          message: 'Resource conflict',
          status: 409,
          refusal: 'waiting_for_approval',
        },
      ])
    );
    const response = await fetchPreviewSharedRead('doc', 'quotas');
    expect(response.status).toBe(409);
    expect(await response.json()).toEqual({ code: 'waiting_for_approval' });
  });

  it('answers an unreachable service as unavailable', async () => {
    servedSharedRead.mockResolvedValue(
      err([{ code: 'NETWORK_ERROR', message: 'offline' }])
    );
    const response = await fetchPreviewSharedRead('doc', 'quotas');
    expect(response.status).toBe(503);
  });
});
