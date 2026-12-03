import { describe, expect, it } from 'vitest';
import { fetchKeepaliveOrPlain } from './keepalive-fetch';

function browser(refuseKeepalive: boolean) {
  const sent: RequestInit[] = [];
  const send = async (init: RequestInit) => {
    sent.push(init);
    if (init.keepalive && refuseKeepalive)
      throw new TypeError('Failed to fetch');
    return new Response('{}');
  };
  return { sent, send };
}

describe('fetchKeepaliveOrPlain', () => {
  it('sends a keepalive request the browser refuses again as an ordinary one', async () => {
    const { sent, send } = browser(true);

    const response = await fetchKeepaliveOrPlain(send, {
      method: 'POST',
      body: 'write',
      keepalive: true,
    });

    expect(response.ok).toBe(true);
    expect(sent.map((init) => [init.keepalive, init.body])).toEqual([
      [true, 'write'],
      [false, 'write'],
    ]);
  });

  it('sends a keepalive request the browser accepts once', async () => {
    const { sent, send } = browser(false);

    await fetchKeepaliveOrPlain(send, { body: 'write', keepalive: true });

    expect(sent).toHaveLength(1);
  });

  it('leaves the failure of an ordinary request to its caller', async () => {
    const send = async (_init: RequestInit): Promise<Response> => {
      throw new TypeError('Failed to fetch');
    };

    await expect(fetchKeepaliveOrPlain(send, { body: 'read' })).rejects.toThrow(
      TypeError
    );
  });

  it('does not send an aborted keepalive request again', async () => {
    const controller = new AbortController();
    controller.abort();
    let sends = 0;
    const send = async (_init: RequestInit): Promise<Response> => {
      sends += 1;
      throw new TypeError('Failed to fetch');
    };

    await expect(
      fetchKeepaliveOrPlain(send, {
        keepalive: true,
        signal: controller.signal,
      })
    ).rejects.toThrow(TypeError);
    expect(sends).toBe(1);
  });
});
